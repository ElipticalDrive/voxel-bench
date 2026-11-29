//! The CPU rasteriser's frame shaded on a GPU (region `graph::CPU_DRAWN`): a graph cut at the
//! shading's hits. The host side is the CPU executor's rasterisation
//! ([`mr_exec_cpu::RecordSource`]: every CPU pass up to the drawer, its last the frame's hit
//! records in the GPU's layout); they are uploaded to the hits edge of the shading's executor
//! on its GPU ([`crate::remote::Shade`], the second GPU's shading region: the common deferred
//! pass, its shadow and bounce rays walking storages kept on that GPU), whose image is the
//! frame's. A frame's records are made, uploaded and shaded in the frame.
//!
//! Meshes (`depth`, or its alias `composite`) are drawn on the shading's GPU into the CPU
//! drawer's depth: their hit records rasterised there for the records' camera
//! ([`mr_gpu::meshes::MeshRecords`]), then a pixel's record replaced by the mesh's where the
//! mesh is nearer (both carry `t` along the pixel's unit ray), before the deferred pass, which
//! shades mesh records through its own copy of the meshes (fed the same updates).

use std::time::Instant;

use mr_components::graph::{self, Role};
use mr_components::shaders::Walks;
use mr_core::*;
use mr_gpu::voxels::{Shadows, shadows_param};
use mr_gpu::wgpu;
use serde::Deserialize;

use crate::CoreSpec;
use crate::exec::{self, Form};
use crate::remote::Far;

pub(crate) const REGION: &graph::Builds = &graph::CPU_DRAWN;

pub(crate) fn info() -> RendererInfo {
    let mut params = mr_exec_cpu::raster_params();
    let gpu = [
        shadows_param(),
        ParamSpec::int("max_steps", "Shadow-ray DDA step limit (compiled into the kernels)", 32, 16384, 2048, false).baked(true),
        ParamSpec::int("pool_mb", "Voxel pool limit for shadow rays (MiB)", 64, 6144, 1536, false),
        ParamSpec::int("frames_in_flight", "GPU frames queued", 1, 8, 3, false),
    ];
    for k in gpu.into_iter().chain(mr_components::shading::state::params()) {
        if !params.iter().any(|q| q.name == k.name) {
            params.push(k);
        }
    }
    RendererInfo {
        name: "gpu".into(),
        description: "The CPU rasteriser's frame shaded on a GPU: the CPU draws the faces into hit records, uploaded each frame to the GPU, whose deferred pass shades them (its shadow and bounce rays walking storages kept there)".into(),
        tags: vec!["cpu".into(), "gpu".into(), "raster".into(), "hybrid".into(), "modular".into(), "wgpu".into()],
        features: Features::of(&[Feature::Lit, Feature::Meshes, Feature::MeshRays]),
        params: REGION.lighting_knobs(params),
    }
}

/// The GPU side's knobs.
#[derive(Deserialize)]
#[serde(default)]
struct Options {
    max_steps: u32,
    pool_mb: u32,
    frames_in_flight: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self { max_steps: 2048, pool_mb: 1536, frames_in_flight: 3 }
    }
}

#[derive(Deserialize)]
#[serde(default)]
struct ShadingKnobs {
    shadows: Shadows,
}

impl Default for ShadingKnobs {
    fn default() -> Self {
        Self { shadows: Shadows::All }
    }
}

/// The renderer of graph `g`: its CPU side and the shading's executor on its GPU.
pub(crate) fn create(p: &InitParams, devices: &Devices, waker: Waker, g: &graph::Checked) -> anyhow::Result<Box<dyn Renderer>> {
    anyhow::ensure!(g.gates.is_empty(), "gates beside the CPU rasteriser shaded on a GPU: not yet");
    let slot = match g.devices[g.shading()] {
        graph::Device::Gpu(i) => i as usize,
        _ => anyhow::bail!("the shading is not on a GPU"),
    };
    let o: Options = p.options()?;
    let k: ShadingKnobs = g.knobs(g.shading()).map_err(anyhow::Error::msg)?;
    // GPU discovery: its set read back each frame for the CPU drawer.
    let found = match graph::read_back_discovery(g).into_iter().find(|id| g.node(id).role == Role::Visibility) {
        Some(id) => Some(Box::new(crate::faces::gpu::ReadSet::new(p, devices, waker.clone(), g, &id)?) as Box<dyn mr_exec_cpu::FaceSource>),
        None => None,
    };
    let source = mr_exec_cpu::record_source(p, g, found)?;
    let shading = g.node(g.shading()).component.clone();
    let walks = Walks::of(g);
    let spec = CoreSpec {
        gpu: mr_gpu::GpuNeeds::default(),
        walks: &walks,
        accel: None,
        stages: mr_gpu::wgpu::ShaderStages::COMPUTE,
        max_lod: 0,
        voxels: false,
        hits: Some(Form::Records),
        shading: &shading,
        shadows: k.shadows,
        max_steps: o.max_steps,
        pool_mb: o.pool_mb,
        frames_in_flight: o.frames_in_flight,
    };
    let far = crate::remote::on(p, devices, waker, g, slot, &spec)?;
    tracing::info!("the CPU rasteriser's records shaded on gpu{slot} by `{shading}`");
    let meshes = g.find(Role::Meshes).filter(|id| g.node(id).component != "none").map(|id| MeshDepth::new(&far.core.gpu, p.width, p.height, id));
    Ok(Box::new(Drawn { source, far, meshes, nodes: vec![g.find(Role::Draw).unwrap_or_default().to_string(), g.shading().to_string()] }))
}

/// The meshes drawn into the CPU drawer's depth on the shading's GPU: their records
/// rasterised for the records' camera, merged into the uploaded records where nearer.
struct MeshDepth {
    records: mr_gpu::meshes::MeshRecords,
    layout: wgpu::BindGroupLayout,
    merge: wgpu::ComputePipeline,
    size: wgpu::Buffer,
    /// The merge's bind group (anew on a resize: new records, a new edge).
    bind: Option<wgpu::BindGroup>,
    node: Vec<String>,
}

/// A pixel's record replaced by the mesh's where the mesh is hit and nearer (or the pixel
/// shows the sky).
const MERGE_WGSL: &str = r#"
@group(0) @binding(0) var mesh_rec: texture_2d<u32>;
@group(0) @binding(1) var<storage, read_write> recs: array<vec2<u32>>;
@group(0) @binding(2) var<uniform> size: vec4<u32>;
@compute @workgroup_size(8, 8)
fn merge(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= size.x || id.y >= size.y) { return; }
    let m = textureLoad(mesh_rec, id.xy, 0).xy;
    if ((m.y & 1u) == 0u) { return; }
    let i = id.y * size.x + id.x;
    let r = recs[i];
    if ((r.y & 1u) == 0u || bitcast<f32>(m.x) < bitcast<f32>(r.x)) { recs[i] = m; }
}
"#;

impl MeshDepth {
    fn new(gpu: &mr_gpu::Gpu, width: u32, height: u32, id: &str) -> Self {
        let dev = &gpu.device;
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::COMPUTE, ty, count: None };
        let layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("mesh depth"),
            entries: &[
                entry(0, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Uint, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                entry(1, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: false }, has_dynamic_offset: false, min_binding_size: None }),
                entry(2, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }),
            ],
        });
        let module = dev.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("mesh depth"), source: wgpu::ShaderSource::Wgsl(MERGE_WGSL.into()) });
        let pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("mesh depth"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let merge = dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some("mesh depth"), layout: Some(&pl), module: &module, entry_point: Some("merge"), compilation_options: Default::default(), cache: None });
        let size = dev.create_buffer(&wgpu::BufferDescriptor { label: Some("mesh depth"), size: 16, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        Self { records: mr_gpu::meshes::MeshRecords::new(gpu, width, height), layout, merge, size, bind: None, node: vec![id.to_string()] }
    }

    /// Rasterises the meshes' records for `req` (its camera the records') and merges them
    /// into the edge's records; whether it drew.
    fn encode(&mut self, gpu: &mr_gpu::Gpu, edge: &wgpu::Buffer, width: u32, height: u32, req: &FrameRequest, enc: &mut wgpu::CommandEncoder) -> bool {
        let on = self.records.active(req.meshes);
        self.records.encode(gpu, enc, &req.camera, width as f32 / height as f32, req.mode, req.meshes, None);
        if !on {
            return false;
        }
        if self.bind.is_none() {
            gpu.queue.write_buffer(&self.size, 0, bytemuck::cast_slice(&[width, height, 0, 0]));
            let view = self.records.records().create_view(&Default::default());
            self.bind = Some(gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("mesh depth"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                    wgpu::BindGroupEntry { binding: 1, resource: edge.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 2, resource: self.size.as_entire_binding() },
                ],
            }));
        }
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("mesh depth"), timestamp_writes: None });
        pass.set_pipeline(&self.merge);
        pass.set_bind_group(0, self.bind.as_ref(), &[]);
        pass.dispatch_workgroups(width.div_ceil(8), height.div_ceil(8), 1);
        true
    }

    fn resize(&mut self, gpu: &mr_gpu::Gpu, width: u32, height: u32) {
        self.records.resize(gpu, width, height);
        self.bind = None;
    }
}

struct Drawn {
    source: Box<dyn mr_exec_cpu::RecordSource>,
    far: Far,
    /// The meshes in the drawer's depth, if any.
    meshes: Option<MeshDepth>,
    /// The transfer's ends.
    nodes: Vec<String>,
}

impl Renderer for Drawn {
    fn update(&mut self, updates: Vec<WorldUpdate>) -> anyhow::Result<()> {
        self.far.update(updates.clone())?;
        self.source.update(updates)
    }

    fn update_meshes(&mut self, update: MeshUpdate) -> anyhow::Result<()> {
        if let Some(m) = &mut self.meshes {
            m.records.meshes.apply(update.clone());
        }
        self.far.update_meshes(update)
    }

    fn render(&mut self, req: &FrameRequest, sink: &mut dyn FrameSink) -> anyhow::Result<()> {
        let (mut stats, camera, records) = self.source.records(req)?;
        let start = Instant::now();
        let core = &self.far.core;
        let edge = core.edges.records().expect("the shading's records edge").buffer();
        let bytes: Vec<u8> = records.iter().flat_map(|r| r.0.to_le_bytes()).collect();
        core.gpu.queue.write_buffer(edge, 0, &bytes);
        let upload_ms = start.elapsed().as_secs_f32() * 1e3;
        let req = FrameRequest { camera, ..req.clone() };
        // The meshes into the drawer's depth, ahead of the shading's submission.
        if let Some(m) = &mut self.meshes {
            let start = Instant::now();
            let mut enc = core.gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("mesh depth") });
            if m.encode(&core.gpu, edge, core.width, core.height, &req, &mut enc) {
                core.gpu.queue.submit([enc.finish()]);
                stats.stages.push(StageTime::cpu("meshes", &m.node, start.elapsed().as_secs_f32() * 1e3));
            }
        }
        let (enc, ticket, shaded) = self.far.encode(&req, sink)?;
        stats.stages.push(StageTime::cpu("transfer", &self.nodes, upload_ms));
        stats.counters.extend(shaded.counters);
        stats.stages.extend(shaded.stages);
        stats.gpu_ms = shaded.gpu_ms;
        stats.cpu_ms += shaded.cpu_ms + upload_ms;
        self.far.submit(enc, ticket, &req, stats, sink)
    }

    fn poll(&mut self, sink: &mut dyn FrameSink) -> anyhow::Result<()> {
        self.far.poll(sink)
    }

    fn set_param(&mut self, name: &str, value: &ParamValue) -> anyhow::Result<()> {
        // The GPU's (shadows, the shading state's), then the CPU's nodes and pool.
        let gpu = self.far.offer(name, value);
        if name == "shadows" {
            self.source.set_param(name, value)?;
        }
        match gpu {
            Some(r) => r,
            None => self.source.set_param(name, value),
        }
    }

    fn edit(&mut self, edits: &str) -> anyhow::Result<()> {
        let (g, switches) = graph::live(&self.far.core.graph, edits)?;
        exec::switched(&switches, |s| self.far.replace(s))?;
        self.source.edit(edits)?;
        self.far.core.graph = g.graph;
        Ok(())
    }

    fn flush(&mut self, sink: &mut dyn FrameSink) -> anyhow::Result<()> {
        self.far.flush(sink)
    }

    fn resize(&mut self, width: u32, height: u32) -> anyhow::Result<()> {
        self.source.resize(width, height)?;
        self.far.resize(width, height)?;
        if let Some(m) = &mut self.meshes {
            m.resize(&self.far.core.gpu, width, height);
        }
        Ok(())
    }

    fn memory(&self) -> MemoryReport {
        let far = self.far.memory();
        MemoryReport { cpu_bytes: far.cpu_bytes + self.source.memory(), ..far }
    }
}
