//! The CPU rasteriser's frame shaded on a GPU (region `graph::CPU_DRAWN`): a graph cut at the
//! shading's hits. The host side is the CPU executor's rasterisation
//! ([`mr_exec_cpu::RecordSource`]: every CPU pass up to the drawer, its last the frame's hit
//! records in the GPU's layout); they are uploaded to the hits edge of the shading's executor
//! on its GPU ([`crate::remote::Shade`], the second GPU's shading region: the common deferred
//! pass, its shadow and bounce rays walking storages kept on that GPU), whose image is the
//! frame's. A frame's records are made, uploaded and shaded in the frame.

use std::time::Instant;

use mr_components::graph::{self, Role};
use mr_components::shaders::Walks;
use mr_core::*;
use mr_gpu::voxels::{Shadows, shadows_param};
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
        features: Features::of(&[Feature::Lit]),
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
    anyhow::ensure!(g.find(Role::Meshes).is_none_or(|id| g.node(id).component == "none"), "meshes beside the CPU rasteriser: not yet");
    anyhow::ensure!(g.gates.is_empty(), "gates beside the CPU rasteriser shaded on a GPU: not yet");
    let slot = match g.devices[g.shading()] {
        graph::Device::Gpu(i) => i as usize,
        _ => anyhow::bail!("the shading is not on a GPU"),
    };
    let o: Options = p.options()?;
    let k: ShadingKnobs = g.knobs(g.shading()).map_err(anyhow::Error::msg)?;
    let source = mr_exec_cpu::record_source(p, g)?;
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
    Ok(Box::new(Drawn { source, far, nodes: vec![g.find(Role::Draw).unwrap_or_default().to_string(), g.shading().to_string()] }))
}

struct Drawn {
    source: Box<dyn mr_exec_cpu::RecordSource>,
    far: Far,
    /// The transfer's ends.
    nodes: Vec<String>,
}

impl Renderer for Drawn {
    fn update(&mut self, updates: Vec<WorldUpdate>) -> anyhow::Result<()> {
        self.far.update(updates.clone())?;
        self.source.update(updates)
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
        self.far.resize(width, height)
    }

    fn memory(&self) -> MemoryReport {
        let far = self.far.memory();
        MemoryReport { cpu_bytes: far.cpu_bytes + self.source.memory(), ..far }
    }
}
