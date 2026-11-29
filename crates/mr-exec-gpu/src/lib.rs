//! The GPU executor: every pipeline whose image is made on the GPU, one
//! node executor ([`exec`]) over one core, with a region per kind of visibility node:
//! - faces ([`faces`]): the shared face drawer over a set of block faces from meshing
//!   (`raster-gpu`) or discovery on the GPU or the CPU (`discover-gpu`, `discover-cpu`);
//! - ray casting ([`raycast`]): one primary ray per pixel, walked over storages
//!   (`raycast-gpu`) or cast as ray queries (`rayquery-gpu`);
//! - splatting ([`splat`]): one point per exposed block (`splat-gpu`);
//! - plane sweeping ([`slices`]): every integer plane of the loaded region rasterised, its
//!   fragments kept on block faces (`slices-gpu`);
//! - columns ([`columns`]): the Voxel Space heightmap march (`columns-gpu`).
//!
//! Which region runs is the graph's: faces when a drawer draws them, else by the visibility
//! node's component. The rest is shared ([`Core`]): the GPU device, the voxel world, the
//! storages the GPU's rays walk, the acceleration structures its ray queries trace
//! ([`accel`]), the shading state, the camera uniform, the resources of the edges between
//! passes ([`exec::Edges`]: the hit records) and group 0 (camera, output, shading state, the
//! hit records' edge, acceleration structures, then the region's), the output, the frame ring
//! and the timed stages' nodes.
//!
//! The executor is also compiled on demand for one graph (the host's
//! `pipelines` generates a crate naming a [`Spec`]): its worker's CPU work (the client, the
//! storages' encoding, meshing, discovery) is then built for this CPU, CPU discovery walks
//! the graph's storage alone, and the knobs it baked cannot change.

use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use glam::IVec3;
use mr_components::graph::{self, RegionId, Role};
use mr_components::shaders::Walks;
use mr_components::shading::state::ShadeState;
use mr_components::storage::gpu_data::{self, StorageSet};
use mr_core::*;
use mr_gpu::voxels::{Shadows, VoxelWorld, VoxelWorldConfig};
use mr_gpu::{FrameRing, Gpu, GpuNeeds, wgpu};

mod accel;
mod columns;
mod cross;
mod drawn;
mod exec;
mod faces;
mod raycast;
mod remote;
mod slices;
mod splat;
mod transfer;
mod view;

pub use mr_components::visibility::discover::grid::CpuWorld;

/// What a pipeline compiled for one graph bakes in: a generated crate
/// implements this with the graph's values. The GPU work stays the generic build's (the
/// driver specialises it, through the pipeline cache).
pub trait Spec: 'static {
    /// The knob values compiled in (name, value as JSON); another value needs another build.
    const KNOBS: mr_core::baked::Knobs = &[];
    /// Discovery on the CPU: its world, the graph's storage alone (`None`: by the knob).
    const CPU_WORLD: Option<fn() -> CpuWorld> = None;
    /// Compiled with `target-cpu=native`.
    const NATIVE: bool = false;
}

/// The executor compiled for one graph (`S`); the generated crate's worker serves only this.
pub fn compiled_entry<S: Spec>() -> RendererEntry {
    RendererEntry {
        name: "gpu",
        info: info_of,
        create: |p, d, w| {
            mr_core::baked::check(S::KNOBS, &p, &info_of(&p)?.params)?;
            let inner = create_with(p, d, w, S::CPU_WORLD)?;
            Ok(Box::new(Compiled { inner, baked: S::KNOBS, native: S::NATIVE }))
        },
    }
}

/// The GPU executor: the region its graph picks.
pub fn entry() -> RendererEntry {
    RendererEntry { name: "gpu", info: info_of, create: |p, d, w| create_with(p, d, w, None) }
}

/// What the pipeline of `p`'s graph supports: its region's, less what its components lack.
fn info_of(p: &InitParams) -> anyhow::Result<RendererInfo> {
    let g = graph::of_init("gpu", p)?;
    let mut info = info(g.region.expect("of_init: a region").id);
    g.narrow(&mut info.features, &p.devices);
    Ok(info)
}

/// The knobs of every region.
pub fn infos() -> Vec<RendererInfo> {
    graph::REGIONS.iter().filter(|b| b.executor() == "gpu").map(|b| info(b.id)).collect()
}

/// The knobs of `region`.
pub fn info(region: RegionId) -> RendererInfo {
    match region {
        RegionId::GpuMeshing => faces::mesh::info(),
        RegionId::GpuSampler => faces::gpu::info(),
        RegionId::CpuSampler => faces::cpu::info(),
        RegionId::GpuWalk => raycast::walk::info(),
        RegionId::GpuRayQuery => raycast::rayquery::info(),
        RegionId::GpuSplat => splat::info(),
        RegionId::GpuSlices => slices::info(),
        RegionId::GpuColumns => columns::info(),
        RegionId::CpuDrawn => drawn::info(),
        other => panic!("{other:?} is not a region of the GPU executor"),
    }
}

/// A compiled pipeline's executor: it refuses another value of a knob it baked in, and marks
/// its frames (observations tell it from the generic build).
struct Compiled {
    inner: Box<dyn Renderer>,
    baked: mr_core::baked::Knobs,
    native: bool,
}

/// Adds `compiled_native` to every frame completed through it.
struct Native<'a>(&'a mut dyn FrameSink);

impl FrameSink for Native<'_> {
    fn complete(&mut self, mut frame: CompletedFrame<'_>) {
        frame.stats.counters.push(("compiled_native".into(), 1.0));
        self.0.complete(frame);
    }
}

impl Renderer for Compiled {
    fn update(&mut self, updates: Vec<WorldUpdate>) -> anyhow::Result<()> {
        self.inner.update(updates)
    }

    fn update_meshes(&mut self, update: MeshUpdate) -> anyhow::Result<()> {
        self.inner.update_meshes(update)
    }

    fn render(&mut self, req: &FrameRequest, sink: &mut dyn FrameSink) -> anyhow::Result<()> {
        if self.native { self.inner.render(req, &mut Native(sink)) } else { self.inner.render(req, sink) }
    }

    fn poll(&mut self, sink: &mut dyn FrameSink) -> anyhow::Result<()> {
        if self.native { self.inner.poll(&mut Native(sink)) } else { self.inner.poll(sink) }
    }

    fn set_param(&mut self, name: &str, value: &ParamValue) -> anyhow::Result<()> {
        mr_core::baked::refuse(self.baked, name, &value.to_json())?;
        self.inner.set_param(name, value)
    }

    fn edit(&mut self, edits: &str) -> anyhow::Result<()> {
        self.inner.edit(edits)
    }

    fn flush(&mut self, sink: &mut dyn FrameSink) -> anyhow::Result<()> {
        if self.native { self.inner.flush(&mut Native(sink)) } else { self.inner.flush(sink) }
    }

    fn resize(&mut self, width: u32, height: u32) -> anyhow::Result<()> {
        self.inner.resize(width, height)
    }

    fn memory(&self) -> MemoryReport {
        self.inner.memory()
    }
}

/// The executor for `p`'s graph: the faces' regions when a drawer draws them, else the region of
/// the visibility node's component; CPU discovery in `cpu_world`'s storage when a compiled
/// pipeline names one.
fn create_with(p: InitParams, devices: &Devices, waker: Waker, cpu_world: Option<fn() -> CpuWorld>) -> anyhow::Result<Box<dyn Renderer>> {
    let g = graph::of_init("gpu", &p)?;
    create_region(p, devices, waker, cpu_world, &g)
}

/// The region's renderer for `g`.
fn create_region(p: InitParams, devices: &Devices, waker: Waker, cpu_world: Option<fn() -> CpuWorld>, g: &graph::Checked) -> anyhow::Result<Box<dyn Renderer>> {
    // The CPU rasteriser's frame shaded here.
    if g.region.is_some_and(|r| r.id == RegionId::CpuDrawn) {
        return drawn::create(&p, devices, waker, g);
    }
    if g.find(Role::Draw).is_some() {
        return faces::create(&p, devices, waker, g, cpu_world);
    }
    // Splats of GPU discovery's set are the GPU sampler's (no drawer).
    if g.region.is_some_and(|r| r.id == RegionId::GpuSampler) {
        return faces::gpu::create(&p, devices, waker, g);
    }
    // A ray caster over a heightmap's march is the columns region's.
    if g.region.is_some_and(|r| r.id == RegionId::GpuColumns) {
        return columns::create(&p, devices, waker, g);
    }
    // The strategy's visibility node (a culling or CPU discovery feeding it has no region of
    // its own).
    let vis = g.graph.nodes.values().filter(|n| n.role == Role::Visibility).find(|n| !["faces", "quadtree", "cluster"].contains(&n.component.as_str())).ok_or_else(|| anyhow::anyhow!("no visibility node"))?;
    match vis.component.as_str() {
        "splat" => splat::create(&p, devices, waker, g, cpu_world),
        "slices" => slices::create(&p, devices, waker, g),
        "columns" => columns::create(&p, devices, waker, g),
        _ => raycast::create(&p, devices, waker, g),
    }
}

/// The camera uniform every region's root reads (group 0, binding 0); `region` holds the
/// region's two words. The rasterising regions also read the view-projection and the anchor
/// (the faces': the CPU sampler's face records are relative to it), which the others' shaders
/// leave undeclared.
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct CameraUniform {
    forward: [f32; 3],
    tan_half_fov: f32,
    right: [f32; 3],
    aspect: f32,
    up: [f32; 3],
    mode: u32,
    origin: [f32; 3],
    sky: u32,
    width: u32,
    height: u32,
    region: [u32; 2],
    view_proj: [[f32; 4]; 4],
    anchor: [i32; 4],
}

/// Group 0: the camera (0), the output (1), the shading state (2-3), the hit records' edge (4,
/// `placement = deferred`: where the core's programs attach it), the acceleration structures (5-7, `accel::ACCEL_BINDING`), the
/// region's bindings from `REGION_BINDING`.
const STATE_BINDING: u32 = 2;
const RECORDS_BINDING: u32 = 4;
const REGION_BINDING: u32 = 8;

/// What a region needs of the core.
#[derive(Clone)]
struct CoreSpec<'a> {
    gpu: GpuNeeds,
    /// The walks of the GPU's rays: the storages whose data the core keeps (and the geometry
    /// node of its ray queries' acceleration structures, built as `accel` says).
    walks: &'a Walks,
    accel: Option<accel::AccelSpec>,
    /// The stages that read group 0, the world and the storages.
    stages: wgpu::ShaderStages,
    /// LOD levels streamed and walked.
    max_lod: u8,
    /// The region reads the voxel pool itself (beyond its storages' needs).
    voxels: bool,
    /// The form of the shading's hits when they cross between passes (ray casting and
    /// columns: `placement = deferred`; the deferred drawers; the splats), `None` when the
    /// shading is fused into the pass that finds them: the executor allocates their edge.
    hits: Option<exec::Form>,
    shading: &'a str,
    shadows: Shadows,
    /// The walks' step limit (the region sets it on its `Walks`; the second GPU's from here).
    max_steps: u32,
    pool_mb: u32,
    frames_in_flight: usize,
}

/// Everything but the region.
pub(crate) struct Core {
    /// The pipeline graph it runs (the host's, then with the edits taken while running).
    graph: graph::Graph,
    gpu: Arc<Gpu>,
    world: VoxelWorld,
    /// The geometry's own copy of the world's chunks (no GPU data), when it takes the world's
    /// changes at another time than `world` ([`graph::WorldTiming::geometry`]).
    geometry: Option<VoxelWorld>,
    /// When its copies of the world take the world's changes.
    timing: graph::WorldTiming,
    /// The storage instances the GPU's rays walk.
    storages: StorageSet,
    /// The acceleration structures the GPU's ray queries trace, and the
    /// geometry node they are built from (their timed stage).
    accel: Option<accel::Accel>,
    accel_nodes: Vec<String>,
    /// The gates on the geometry's edges into the ray queries.
    accel_gates: Vec<String>,
    /// Shading state (pathtrace's accumulation).
    accum: ShadeState,
    camera_buf: wgpu::Buffer,
    /// What `camera_buf` was last given (a gate on a viewed edge keeps it per frame sent and
    /// gives the passes after it the camera of what arrived).
    camera: std::cell::Cell<CameraUniform>,
    /// The gates on edges inside the pipeline (the world's side and the frame's are the
    /// worker's).
    gates: Vec<graph::EdgeGates>,
    /// The resources of the edges between passes (the shading's hits, unless fused).
    edges: exec::Edges,
    output: wgpu::Texture,
    stages: wgpu::ShaderStages,
    ring: FrameRing,
    frames_in_flight: usize,
    /// The nodes of the timed stages: visibility with shading, visibility,
    /// shading.
    stage_nodes: [Vec<String>; 3],
    width: u32,
    height: u32,
    waker: Waker,
    /// The post's tone mapper (the walks'): in the programs' `display`, and
    /// here for the sky.
    tone: mr_core::lighting::Tone,
    /// The post's diagnostic view, if one is chosen (`view`), and its scale's top
    /// (`view_max`, kept while none is).
    view: Option<view::Viewing>,
    view_max: u32,
}

/// The hit records' declaration where the core's programs attach their edge (group 0).
fn hits_wgsl() -> String {
    exec::Hits::wgsl(0, RECORDS_BINDING)
}

/// The GPU slot a pipeline's nodes run on (the device configuration's): its
/// drawer's, else its visibility node's (the shading may run on another: [`remote`]).
fn home_slot(g: &graph::Checked) -> usize {
    let at = |r| g.find(r).map(|id| g.devices[id]);
    match at(Role::Draw).or(at(Role::Visibility)) {
        Some(graph::Device::Gpu(i)) => i as usize,
        _ => 0,
    }
}

/// A storage buffer's layout entry.
fn storage_entry(binding: u32, read_only: bool, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry { binding, visibility, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only }, has_dynamic_offset: false, min_binding_size: None }, count: None }
}

impl Core {
    /// The world's chunks the geometry is built from (its own copy, if it has one).
    fn geometry_world(&self) -> &VoxelWorld {
        self.geometry.as_ref().unwrap_or(&self.world)
    }

    fn new(p: &InitParams, devices: &Devices, waker: Waker, g: &graph::Checked, s: CoreSpec) -> anyhow::Result<Self> {
        Self::on(home_slot(g), p, devices, waker, g, s)
    }

    /// The core on GPU slot `slot`.
    fn on(slot: usize, p: &InitParams, devices: &Devices, waker: Waker, g: &graph::Checked, s: CoreSpec) -> anyhow::Result<Self> {
        // The host hands the device in (the slot's adapter); the executor only states its
        // needs (ray queries' with acceleration structures).
        let mut needs = s.gpu;
        if s.accel.is_some() {
            needs.experimental = true;
            needs.required_features |= wgpu::Features::EXPERIMENTAL_RAY_QUERY;
        }
        let gpu = mr_gpu::gpu(devices, slot, &needs)?;
        mr_gpu::check_resolution(&gpu, p.width, p.height)?;
        // Every pipeline of this graph goes through one persistent cache.
        gpu.open_cache(&g.graph.key().map_err(anyhow::Error::msg)?);
        let accel = s.accel.as_ref().map(|a| accel::Accel::new(&gpu, a)).transpose()?;
        let world = VoxelWorld::new(
            &gpu,
            &p.blocks,
            p.environment,
            VoxelWorldConfig {
                max_lod: s.max_lod,
                // Region storages (tree64, ...) hold their own data instead of the voxel pool.
                upload_voxels: s.voxels || StorageSet::needs_pool(s.walks) || accel.as_ref().is_some_and(|a| a.reads_voxels()),
                pool_mb: s.pool_mb,
                view_radius: p.view_radius_chunks,
                shadows: s.shadows,
                visibility: s.stages,
                side_bytes: StorageSet::side_bytes(s.walks),
            },
        )?;
        // The geometry's own copy of the world's chunks, when it reads the changes at
        // another time than the storages (CPU side only).
        let timing = g.late_world().map_err(anyhow::Error::msg)?;
        let geometry = match timing.geometry {
            Some(_) => Some(VoxelWorld::new(
                &gpu,
                &p.blocks,
                p.environment,
                VoxelWorldConfig { max_lod: s.max_lod, upload_voxels: false, pool_mb: s.pool_mb, view_radius: p.view_radius_chunks, shadows: s.shadows, visibility: s.stages, side_bytes: vec![] },
            )?),
            None => None,
        };
        let storages = StorageSet::new(&gpu, s.walks, s.stages, gpu_data::Limits { mb: s.pool_mb, view_radius: p.view_radius_chunks, wide_ids: p.blocks.blocks.len() > 256, pool_slots: world.max_slots() });
        if storages.groups_end() > gpu.device.limits().max_bind_groups {
            anyhow::bail!("{} storages need {} bind groups; this device has {}", s.walks.storages.len(), storages.groups_end(), gpu.device.limits().max_bind_groups);
        }
        let fif = s.frames_in_flight.max(1);
        Ok(Self {
            graph: g.graph.clone(),
            accum: ShadeState::new(&gpu, p.width, p.height, s.shading, g.graph.nodes.values().find(|n| n.role == Role::Shading && n.component == s.shading).map(|n| &n.knobs)),
            camera_buf: gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("camera"), size: size_of::<CameraUniform>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }),
            camera: std::cell::Cell::new(CameraUniform::zeroed()),
            gates: g.gates.iter().filter(|e| !e.in_worker()).cloned().collect(),
            edges: exec::Edges::of(&gpu, g, p.width, p.height, s.hits)?,
            output: mr_gpu::output_texture(&gpu, p.width, p.height, s.walks.post.format()),
            stages: s.stages,
            ring: FrameRing::new(&gpu, p.width, p.height, s.walks.post.format(), fif, waker.clone()).with_stages(p.stage_times),
            frames_in_flight: fif,
            stage_nodes: [g.ids(&[Role::Visibility, Role::Shading]), g.ids(&[Role::Visibility]), g.ids(&[Role::Shading])],
            width: p.width,
            height: p.height,
            waker,
            tone: s.walks.post,
            view: None,
            view_max: 256,
            storages,
            accel_nodes: s.walks.geometry.iter().flat_map(|g| std::iter::once(g.node.clone()).chain(g.culled.clone())).collect(),
            accel_gates: s.accel.as_ref().map_or(vec![], |a| a.gate_nodes()),
            accel,
            world,
            geometry,
            timing,
            gpu,
        })
    }

    /// The output's texture format (the post's).
    fn output_format(&self) -> wgpu::TextureFormat {
        mr_gpu::output_format(self.tone.format())
    }

    /// The sky past 1: with `hdr`, its extended sRGB when a channel passes 1 (`None`: the sky
    /// is what RGBA8 holds, quantised to it, so every path writes `clamp`'s value).
    fn sky_hdr(&self) -> Option<glam::Vec3> {
        let c = self.tone.map(self.world.env.sky).map(mr_core::lighting::linear_to_srgb_extended);
        (self.tone == mr_core::lighting::Tone::Hdr && c.max_element() > 1.0).then_some(c)
    }

    /// The sky's output value (a linear colour through the post; a render pass's clear colour).
    fn sky(&self) -> [f64; 4] {
        match self.sky_hdr() {
            Some(c) => [c.x as f64, c.y as f64, c.z as f64, 1.0],
            None => self.tone.encode(self.world.env.sky).map(|v| v as f64 / 255.0),
        }
    }

    /// The sky as the camera uniform's word (`unpack_sky` in `common.wgsl`): RGBA8, or a sky
    /// past 1 in RGB9E5 with its exponent below 31 (values up to 32704).
    fn sky_word(&self) -> u32 {
        match self.sky_hdr() {
            Some(c) => mr_core::lighting::encode_rgb9e5(c.min(glam::Vec3::splat(32704.0))),
            None => u32::from_le_bytes(self.tone.encode(self.world.env.sky)),
        }
    }

    /// Binds `p` to this core's world and device before it is compiled: the voxel pool's pages
    /// (`VoxelWorld::pages`) and the ray queries' root code (the bindings and the trace;
    /// `flags`: the ray flags of rays that are not shadow rays, a WGSL expression), if the
    /// pipeline has them.
    fn bind_program(&self, p: &mut mr_gpu::program::Program, flags: &str) {
        p.pool(self.world.pages());
        for (group, pages) in self.storages.side_pages() {
            p.side(group, pages);
        }
        if let Some(a) = &self.accel {
            p.root(format!("enable wgpu_ray_query;\n{}", a.wgsl(flags)));
        }
    }

    /// This frame's acceleration structures, built into `enc` before the region's passes (its
    /// clock starts first, so the frame's GPU time holds the builds; a timed stage of the
    /// geometry node). Returns whether group 0's bindings changed.
    fn build_accel(&mut self, enc: &mut wgpu::CommandEncoder, ticket: mr_gpu::Ticket, req: &FrameRequest) -> bool {
        if self.accel.is_none() {
            return false;
        }
        self.ring.start_clock(&self.gpu, enc, ticket);
        self.build_accel_within(enc, ticket, req)
    }

    /// [`Self::build_accel`] within the frame, after the region's passes so far (their clock
    /// started already): a geometry made by them (GPU discovery's face set).
    fn build_accel_within(&mut self, enc: &mut wgpu::CommandEncoder, ticket: mr_gpu::Ticket, req: &FrameRequest) -> bool {
        let Some(a) = &mut self.accel else { return false };
        self.ring.stage(enc, ticket, "geometry", &self.accel_nodes);
        let (block, frac) = req.camera.split_position();
        let view = a.culled().then(|| (req.camera.projection(self.width as f32 / self.height as f32) * req.camera.view_rotation(), frac));
        a.build(self.geometry.as_ref().unwrap_or(&self.world), enc, block, view, req.time)
    }

    /// The acceleration structures' counters and CPU stage time.
    fn accel_stats(&self) -> (Vec<(String, f64)>, Vec<StageTime>) {
        self.accel.as_ref().map_or_else(Default::default, |a| {
            let gate = a.gate_ms().map(|ms| StageTime::cpu("gate", &self.accel_gates, ms));
            (a.counters(), std::iter::once(StageTime::cpu("geometry", &self.accel_nodes, a.build_ms as f32)).chain(gate).collect())
        })
    }

    /// Group 0's entries before the region's.
    fn layout_entries(&self) -> Vec<wgpu::BindGroupLayoutEntry> {
        self.layout_entries_with(true)
    }

    /// Group 0's entries before the region's; without the output where the region's output is
    /// a render attachment (the faces').
    fn layout_entries_with(&self, output: bool) -> Vec<wgpu::BindGroupLayoutEntry> {
        let mut e = vec![wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: self.stages,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        }];
        if output {
            e.push(wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: self.output_format(), view_dimension: wgpu::TextureViewDimension::D2 },
                count: None,
            });
        }
        // Writable buffers are not visible to vertex shaders (the faces').
        let writable = self.stages - wgpu::ShaderStages::VERTEX;
        e.extend(ShadeState::layout_entries(STATE_BINDING, writable));
        e.extend(self.edges.records().map(|h| h.layout_entry(RECORDS_BINDING, writable)));
        e.extend(self.accel.iter().flat_map(|a| a.layout_entries(self.stages)));
        e.extend(self.view.iter().map(|v| v.layout_entry(writable)));
        e
    }

    /// Their resources, the output's `view`.
    fn bind_entries<'a>(&'a self, view: &'a wgpu::TextureView) -> Vec<wgpu::BindGroupEntry<'a>> {
        self.bind_entries_with(Some(view))
    }

    fn bind_entries_with<'a>(&'a self, view: Option<&'a wgpu::TextureView>) -> Vec<wgpu::BindGroupEntry<'a>> {
        let mut e = vec![wgpu::BindGroupEntry { binding: 0, resource: self.camera_buf.as_entire_binding() }];
        e.extend(view.map(|v| wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(v) }));
        e.extend(self.accum.bind_entries(STATE_BINDING));
        e.extend(self.edges.records().map(|h| h.bind_entry(RECORDS_BINDING)));
        e.extend(self.accel.iter().flat_map(|a| a.bind_entries()));
        e.extend(self.view.iter().map(|v| v.bind_entry()));
        e
    }

    /// The view `name` (`image`: none) among the quantities `qs` the region writes. The
    /// region's program and group 0 follow at its next frame.
    fn set_view(&mut self, name: &str, qs: &[mr_core::Quantity]) -> anyhow::Result<()> {
        let q = mr_components::post::view_quantity(name, qs)?;
        if self.view.as_ref().map(|v| v.quantity) != q {
            self.view = q.map(|q| view::Viewing::new(&self.gpu, q, self.width, self.height));
        }
        Ok(())
    }

    /// Writes the camera uniform for `c` (`region`: the region's two words).
    fn write_camera(&self, c: &Camera, mode: RenderMode, region: [u32; 2]) {
        self.write_camera_at(c, mode, region, IVec3::ZERO);
    }

    /// The same with `anchor` (the faces' CPU records' origin).
    fn write_camera_at(&self, c: &Camera, mode: RenderMode, region: [u32; 2], anchor: IVec3) {
        let aspect = self.width as f32 / self.height as f32;
        let cam = CameraUniform {
            forward: c.forward().to_array(),
            tan_half_fov: (c.fov_y * 0.5).tan(),
            right: c.right().to_array(),
            aspect,
            up: c.up().to_array(),
            mode: (mode == RenderMode::Lit) as u32,
            origin: c.split_position().1.to_array(),
            sky: self.sky_word(),
            width: self.width,
            height: self.height,
            region,
            view_proj: (c.projection(aspect) * c.view_rotation()).to_cols_array_2d(),
            anchor: [anchor.x, anchor.y, anchor.z, 0],
        };
        self.gpu.queue.write_buffer(&self.camera_buf, 0, bytemuck::bytes_of(&cam));
        self.camera.set(cam);
    }

    /// The camera uniform `cam` (one written earlier) for the passes encoded from now on.
    fn rewrite_camera(&self, cam: CameraUniform) {
        self.gpu.queue.write_buffer(&self.camera_buf, 0, bytemuck::bytes_of(&cam));
    }

    /// The knobs every region shares; `None` if `name` is not one.
    fn set_param(&mut self, name: &str, value: &ParamValue) -> Option<anyhow::Result<()>> {
        Some(match name {
            "shadows" => self.world.cfg.shadows.set(value).map(|_| ()),
            _ => return self.accel.as_mut().and_then(|a| a.set_param(name, value)).or_else(|| self.accum.set_param(name, value).map(|_| Ok(()))),
        })
    }

    fn resize(&mut self, width: u32, height: u32) {
        self.width = width;
        self.height = height;
        self.output = mr_gpu::output_texture(&self.gpu, width, height, self.tone.format());
        self.accum.resize(&self.gpu, width, height);
        self.edges.resize(&self.gpu, width, height);
        if let Some(v) = &mut self.view {
            v.resize(&self.gpu, width, height);
        }
        self.ring = FrameRing::new(&self.gpu, width, height, self.tone.format(), self.frames_in_flight, self.waker.clone()).with_stages(self.ring.stages());
    }

    fn memory_bytes(&self) -> u64 {
        self.world.memory_bytes() + self.storages.memory_bytes() + self.accel.as_ref().map_or(0, |a| a.memory_bytes()) + self.accum.memory_bytes() + self.edges.memory_bytes() + self.view.as_ref().map_or(0, |v| v.memory_bytes()) + self.width as u64 * self.height as u64 * self.tone.format().bytes() as u64
    }
}
