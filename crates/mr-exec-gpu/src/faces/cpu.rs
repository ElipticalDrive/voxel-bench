//! The CPU sampler (`discover-cpu`): self-directed (non screen-space) visibility ray
//! casting on the CPU, drawn by the executor's face drawer on the GPU. The CPU **storage** discovery rays
//! walk (any CPU representation, refloor walk, monomorphised:
//! `mr_components::visibility::discover::grid`), the **visibility** component (`quadtree`,
//! or `cluster`, the user's face-cluster design);
//! the shading's shadow rays walk the GPU storage `shadow_storage`.
//!
//! Instead of one ray per pixel, an adaptive screen-space quadtree of CPU rays decides
//! where to look so that it casts as few rays as possible while still discovering every
//! block face visible from the camera (the discovery code is the components':
//! `mr_components::visibility::{discover, quadtree, cluster}`). The discovered face set S lives
//! in world space and persists across frames (faces not re-confirmed for `keep_frames`
//! discovery passes expire). S is rasterised on the GPU as one instanced unit quad per
//! face (8-byte face record, analytic UVs, lit mode with ray-traced shadows in the fragment
//! shader). If S is complete, the image equals rasterising the whole world.
//!
//! A face keeps its slot in the records while it stays exposed (the records' origin stays put
//! until a face leaves its range), so each pass writes only the records that changed.
//!
//! The upload of the records is the schedule's transfer of the faces from the CPU to the
//! GPU; its timing is the pipelining (the drawer's faces `prev`; the `pipelined` knob spells
//! it): discovery for frame N+1 runs on a rayon pool while the GPU renders frame N,
//! so frame N is drawn with the S discovered from camera N-1 (one frame of visibility
//! latency). `predict` discovers from the camera extrapolated one frame ahead instead, and
//! `margin` widens the discovery FOV, both to cut disocclusion errors. The very first frame
//! (and the first after a resize) discovers synchronously.
//!
//! A gate on the faces (the drawer's `faces` edge) carries the whole face set each frame
//! (anchor, records, the view's tags) serialized from discovery to the drawer; the drawer
//! draws the last set that arrived, and only the records that differ from what it holds are
//! uploaded. The faces are in world space: they are drawn from this frame's camera.
//!
//! Counters: `rays` / `rays_per_pixel` (discovery rays), `faces_s` (|S|), `faces_drawn`
//! (valid records on the GPU), `faces_uploaded` (records written this frame), `discovery_ms` (CPU job time), `wait_ms` (render thread
//! blocked on the job). `audit=true` also casts one CPU ray per pixel for the rendered
//! camera and counts pixels / distinct faces visible but missing from S.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Instant;

use glam::IVec3;
use mr_components::draw::drawer::{DrawFrame, DrawNodes};
use mr_components::graph::{Checked, Role};
use mr_components::shaders::Walks;
use mr_components::shading::state as shade_state;
use mr_components::storage::gpu_data::Bound;
use mr_components::visibility::discover::{Output, Records, Settings, State, grid};
use mr_core::gate::{GateChain, GateReport, Get, Put, Wire, WireError};
use mr_core::*;
use mr_gpu::voxels::{Shadows, shadows_param};
use mr_gpu::{DEVICE_BOUND, GrowableBuffer, wgpu};
use serde::Deserialize;

use super::category::CategoryRaster;
use super::{CoreOpts, Draw, SourceSpec};
use crate::exec::{self, Cx, Node, Region};
use crate::Core;

pub(crate) const REGION: &mr_components::graph::Builds = &mr_components::graph::CPU_SAMPLER;

pub(crate) fn info() -> RendererInfo {
    RendererInfo {
        name: "gpu".into(),
        description: "CPU discovery + GPU raster (the user's idea): CPU rays (adaptive quadtree, or face clusters) discover the visible face set (one frame ahead, pipelined), the GPU rasterises only it; lit mode adds ray-traced shadows. Storage: the CPU representation discovery rays walk".into(),
        tags: vec!["cpu".into(), "gpu".into(), "raster".into(), "raycast".into(), "hybrid".into(), "discovery".into(), "modular".into(), "wgpu".into()],
        features: Features::of(&[Feature::Lit, Feature::Volume]),
        params: REGION.lighting_knobs(params()),
    }
}

fn params() -> Vec<ParamSpec> {
    mr_components::visibility::discover::params().into_iter().chain(mr_components::visibility::discover::cover::params()).chain([
        view_knob(),
        ParamSpec::int("sky_tile", "All-miss tiles at most this size (px) are accepted as sky", 1, 256, 8, true),
        ParamSpec::int("keep_frames", "Discovery passes a face stays in S without being re-confirmed", 1, 1000, 8, true),
        ParamSpec::bool("predict", "Discover from the camera extrapolated one frame ahead", true, true),
        ParamSpec::float("margin", "Widen the discovery FOV by this fraction", 0.0, 0.5, false, 0.0, true),
        ParamSpec::bool("pipelined", "Discover frame N+1 while the GPU renders frame N (false = synchronous, zero latency)", true, true),
        ParamSpec::bool("audit", "Also cast one CPU ray per pixel and count visible faces missing from S", false, true),
        ParamSpec::int("threads", "Discovery threads (0 = all cores)", 0, 256, 0, false),
        ParamSpec::choice(
            "through",
            "Ray queries over the discovered face set: they hit the set's faces (set) or every exposed face of the set's blocks (exposed)",
            &["set", "exposed"],
            "set",
            false,
        )
        .of("traversal", &["rayquery"]),
        shadows_param(),
        ParamSpec::int("max_steps", "Shadow-ray DDA step limit (compiled into the kernels)", 32, 16384, 2048, false).baked(true),
        ParamSpec::bool("depth_prepass", "Lit mode, draw = raster: depth pre-pass so lighting runs once per pixel", true, true),
        ParamSpec::int("pool_mb", "Voxel pool limit for shadow rays (MiB)", 64, 6144, 1536, false),
        ParamSpec::int("frames_in_flight", "GPU frames queued", 1, 8, 3, false),
    ])
    .chain(shade_state::params())
    .collect()
}

/// What cluster discovery writes for the post's view (its tags, rasterised).
const QUANTITIES: &[Quantity] = &[
    Quantity::categorical("clusters", "clusters found this pass", "one colour per cluster found this pass, faces carried over from earlier passes dark grey (cluster discovery)", &[("one random colour per cluster found this pass", None), ("carried over from earlier passes (dark grey)", Some([64, 64, 64]))]),
    Quantity::categorical(
        "kinds",
        "how each face was found",
        "confirmed faces (all corners visible) green, faces with an occluded corner yellow, faces carried over from earlier passes dark grey (cluster discovery)",
        &[("confirmed: all corners visible", Some([51, 230, 77])), ("partial: an occluded corner", Some([255, 217, 26])), ("carried over from earlier passes (dark grey)", Some([64, 64, 64]))],
    ),
];

/// The quantities discovery `visibility` writes.
fn quantities(visibility: &str) -> &'static [Quantity] {
    if visibility == "cluster" { QUANTITIES } else { &[] }
}

/// The post's `view` over them (no ramps: no `view_max`), each needing cluster discovery.
fn view_knob() -> ParamSpec {
    let [view, _] = mr_components::post::view_knobs(QUANTITIES);
    QUANTITIES.iter().fold(view, |k, q| k.needs(q.name, "visibility", None, &["cluster"], "clusters"))
}

/// The region's own knobs (the nodes' are read from the graph).
#[derive(Deserialize)]
#[serde(default)]
struct Options {
    sky_tile: Option<u32>,
    keep_frames: u32,
    predict: bool,
    margin: f32,
    pipelined: bool,
    audit: bool,
    threads: usize,
    max_steps: u32,
    depth_prepass: bool,
    pool_mb: u32,
    frames_in_flight: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            sky_tile: None,
            keep_frames: 8,
            predict: true,
            margin: 0.0,
            pipelined: true,
            audit: false,
            threads: 0,
            max_steps: 2048,
            depth_prepass: true,
            pool_mb: 1536,
            frames_in_flight: 3,
        }
    }
}

/// The visibility node's knobs (quadtree's and cluster's).
use mr_components::visibility::discover::Knobs as VisibilityKnobs;
use mr_components::visibility::discover::cover::CoverKnobs;

/// The shading node's knobs.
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

const REC_BYTES: u64 = 8;

/// Bind groups of the GPU storage instances: the shadow rays' at 2, the bounces' after the
/// deferred drawers' images (group 3).
const STORAGE_GROUPS: &[u32] = &[2, 4];

pub(crate) struct CpuSampler {
    /// The CPU world discovery rays walk and its exposure tests read (the storages
    /// monomorphised); none for GPU discovery.
    cpu: Option<grid::CpuWorld>,
    /// Or GPU discovery on another GPU, its set read back each frame, and (pipelined) the set
    /// it found for the next frame's camera.
    read: Option<super::gpu::ReadSet>,
    ahead: Option<Vec<(IVec3, u32, u16)>>,
    /// GPU discovery's stages (its GPU's, a few frames late).
    read_stages: Vec<StageTime>,
    opts: Options,
    /// The visibility component (`quadtree` or `cluster`) and its node's knobs.
    visibility: String,
    vis: VisibilityKnobs,
    /// Hole detection's knobs (a `coverage` node at discovery's `where`), and whether the
    /// world changed since the last pass was launched.
    cover: Option<CoverKnobs>,
    world_changed: bool,
    pool: Arc<rayon::ThreadPool>,
    state: Option<State>,
    pending: Option<Receiver<Output>>,
    prev_cam: Option<Camera>,
    rec_buf: GrowableBuffer,
    /// What `rec_buf` holds once the queued writes land (the discovery state's records as of
    /// the last pass received), and the slots changed since the last upload.
    mirror: Vec<[u32; 2]>,
    dirty: Vec<u32>,
    /// Records written to the GPU this frame.
    uploaded: u32,
    /// Per-record tags for the post's views (cluster discovery; while one is viewed) and the
    /// view's raster.
    tag_buf: GrowableBuffer,
    tags_valid: bool,
    views: Option<CategoryRaster>,
    bind0: Option<wgpu::BindGroup>,
    /// The nodes of the timed stage: discovery on the CPU.
    vis_nodes: Vec<String>,
    drawing: Draw,
    /// The gates on the faces, if any.
    gate: Option<FacesGate>,
    /// Ray queries tracing the face set, if any.
    rt: Option<RtSet>,
    /// This frame's state: what its nodes did so far, its counters and its groups.
    frame: Frame,
}

/// The face set as it crosses gates: the frame it was discovered for, the anchor its records
/// are relative to, every record, the view's tags (empty when none is viewed).
struct Faces {
    frame_id: u64,
    anchor: IVec3,
    records: Vec<[u32; 2]>,
    tags: Vec<u32>,
}

impl Wire for Faces {
    fn encode(&self, out: &mut Vec<u8>) {
        out.reserve(28 + self.records.len() * 8 + self.tags.len() * 4);
        let mut p = Put(out);
        p.u64(self.frame_id);
        self.anchor.to_array().into_iter().for_each(|x| p.i32(x));
        p.u32(self.records.len() as u32);
        p.bytes(bytemuck::cast_slice(&self.records));
        p.u32(self.tags.len() as u32);
        p.bytes(bytemuck::cast_slice(&self.tags));
    }
    fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        let mut g = Get(bytes);
        let frame_id = g.u64()?;
        let anchor = IVec3::new(g.i32()?, g.i32()?, g.i32()?);
        let n = g.count(8)?;
        let records = g.take(n * 8)?.as_chunks::<8>().0.iter().map(|b| [u32::from_le_bytes([b[0], b[1], b[2], b[3]]), u32::from_le_bytes([b[4], b[5], b[6], b[7]])]).collect();
        let n = g.count(4)?;
        let tags = g.take(n * 4)?.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect();
        g.end()?;
        Ok(Faces { frame_id, anchor, records, tags })
    }
}

/// The gates on the faces: the chain, discovery's side of the records (what is sent), and
/// the drawer's: the anchor and tags of the set it draws (its records are the mirror).
struct FacesGate {
    chain: GateChain,
    sent: Vec<[u32; 2]>,
    anchor: IVec3,
    tags: Vec<u32>,
    /// This frame's serialization and crossing, in ms.
    ms: f32,
}

/// The face set as the ray queries trace it: the records as of the last pass applied, their
/// anchor, and whether they read it within the frame (`now`) or a frame late; a frame-late
/// read beside a drawer within the frame traces the set held from the frame before.
struct RtSet {
    mirror: Vec<[u32; 2]>,
    anchor: IVec3,
    now: bool,
    /// Every exposed face of the set's blocks rather than the set's faces.
    exposed: bool,
    /// The pending pass's records are applied already (discovered for the ray queries
    /// within the frame, then handed on to the drawer): each pass's records once.
    ahead: bool,
    held: Option<(Vec<[u32; 2]>, IVec3)>,
}

impl RtSet {
    fn apply(&mut self, r: &Records) {
        r.apply(&mut self.mirror);
        self.anchor = r.anchor;
    }

    /// The set the ray queries trace this frame into the acceleration structures (the
    /// records as of the last pass, or held from the frame before).
    fn trace(&mut self, core: &mut Core, late: bool) {
        let Some(a) = &mut core.accel else { return };
        let (records, anchor) = if late {
            let now = (self.mirror.clone(), self.anchor);
            self.held.replace(now).unwrap_or_default()
        } else {
            (self.mirror.clone(), self.anchor)
        };
        let faces = records.into_iter().map(|r| mr_components::visibility::discover::unpack_record(r, anchor));
        a.set_faces_through(faces, self.exposed, &core.world);
    }
}

/// What a frame's nodes share.
#[derive(Default)]
struct Frame {
    stored: bool,
    drawn: bool,
    /// Records drawn.
    n: u32,
    world: Option<wgpu::BindGroup>,
    bound: Option<Bound>,
    out: Option<wgpu::TextureView>,
    /// Discovery's counters; its own time (pipelined: overlapping the previous frame's
    /// drawing).
    counters: Vec<(String, f64)>,
    discovery_ms: f32,
}

/// Wraps an angle difference into (-pi, pi].
fn wrap(a: f32) -> f32 {
    let t = std::f32::consts::TAU;
    a - t * ((a + std::f32::consts::PI) / t).floor()
}

/// Constant-velocity extrapolation of the camera one frame ahead.
fn extrapolate(prev: &Camera, cur: &Camera) -> Camera {
    let mut c = *cur;
    let dp = cur.position - prev.position;
    // A big jump is a cut (e.g. mode switch), not motion.
    if dp.length() < 64.0 {
        c.position += dp;
        c.yaw += wrap(cur.yaw - prev.yaw);
        c.pitch = (c.pitch + (cur.pitch - prev.pitch)).clamp(-1.55, 1.55);
    }
    c
}

impl CpuSampler {
    /// `world`: the CPU world of a pipeline compiled for one storage (else the `storage` knob's).
    fn new(p: &InitParams, devices: &Devices, waker: Waker, g: &Checked, world: Option<fn() -> grid::CpuWorld>) -> anyhow::Result<(Core, Self, Option<crate::remote::Far>)> {
        let mut opts: Options = p.options()?;
        // GPU discovery on another GPU: its set read back (its knobs its own pipeline's).
        let gpu_discovery = mr_components::graph::read_back_discovery(g).into_iter().find(|id| g.node(id).role == Role::Visibility);
        let vis_id = gpu_discovery.as_deref().or_else(|| g.find(Role::Visibility)).ok_or_else(|| anyhow::anyhow!("no visibility node"))?;
        let visibility = g.node(vis_id).component.clone();
        let vis: VisibilityKnobs = if gpu_discovery.is_some() { VisibilityKnobs::default() } else { g.knobs(vis_id).map_err(anyhow::Error::msg)? };
        let cover = g.find(Role::Holes).map(|h| g.knobs::<CoverKnobs>(h)).transpose().map_err(anyhow::Error::msg)?;
        let draw = crate::faces::drawn_as(&g.graph, &g.node(g.find(Role::Draw).ok_or_else(|| anyhow::anyhow!("no draw node"))?).component).to_string();
        let shading = g.node(g.shading()).component.clone();
        let k: ShadingKnobs = g.knobs(g.shading()).map_err(anyhow::Error::msg)?;
        // The faces cross from the CPU to the GPU: the schedule's transfer, whose timing is
        // the pipelining (`prev`: drawn a frame after they were discovered).
        let schedule = g.schedule().map_err(|e| anyhow::anyhow!(e))?;
        let faces = schedule.transfers.iter().find(|e| e.port == "faces" && g.node(&e.to).role == Role::Draw).ok_or_else(|| anyhow::anyhow!("the faces do not cross from the CPU to the GPU"))?;
        opts.pipelined = faces.when == mr_components::graph::When::Prev;
        // The GPU sites' walks: shadow rays (the shadow stages), bounces their own or the same.
        let mut walks = Walks::of(g);
        // No shadow site: no shadow rays.
        let shadow = g.site(Role::Shading, "shadow").map_or(Walks::NO_RAYS, |s| walks.site(g, s, STORAGE_GROUPS, false));
        let bounce = g.site(Role::Shading, "bounce").map_or(shadow, |s| walks.site(g, s, STORAGE_GROUPS, false));
        walks.set_max_steps(opts.max_steps);
        let o = CoreOpts { shading: &shading, draw: &draw, shadows: k.shadows, max_steps: opts.max_steps, pool_mb: opts.pool_mb, frames_in_flight: opts.frames_in_flight };
        let read = gpu_discovery.as_deref().map(|id| super::gpu::ReadSet::new(p, devices, waker.clone(), g, id)).transpose()?;
        let cpu = match read {
            Some(_) => None,
            None => {
                let site = g.site(Role::Visibility, "rays").ok_or_else(|| anyhow::anyhow!("discovery rays are not bound"))?;
                let walk = grid::Walk::of(&g.node(site.kernel).component, &g.node(site.kernel).knobs)?;
                let world = match world {
                    Some(world) => world(),
                    None => {
                        let exposure = g.input(Role::Visibility, "exposure").ok_or_else(|| anyhow::anyhow!("exposure is not bound"))?;
                        grid::CpuWorld::paired(&g.node(site.storage).component, &g.node(exposure).component)?
                    }
                };
                Some(world.walking(walk))
            }
        };
        let (mut core, drawing, far) = super::new(p, devices, waker, g, &o, opts.depth_prepass, SourceSpec {
            wgsl: include_str!("records.wgsl").into(),
            walks,
            lead: None,
            lookup: None,
            sites: [shadow, bounce],
            varyings: true,
            strip: true,
            meshes: None,
            draw_meshes: false,
            features: wgpu::Features::empty(),
            depth_read: false,
            splat: false,
            nodes: DrawNodes { draw: g.ids(&[Role::Draw]), shade: g.ids(&[Role::Shading]), extra: Vec::new() },
        })?;
        // The post's view (the drawing's group 0 never binds its quantity buffer).
        let (view, view_max) = mr_components::post::view_chosen(g, "image", 256);
        core.set_view(&view, quantities(&visibility))?;
        core.view_max = view_max;
        let rec_buf = GrowableBuffer::new(&core.gpu, "visibility: face records", 1 << 22, u64::MAX, wgpu::BufferUsages::STORAGE);
        let tag_buf = GrowableBuffer::new(&core.gpu, "visibility: face tags", 1 << 21, u64::MAX, wgpu::BufferUsages::STORAGE);
        let draw_id = g.find(Role::Draw).expect("found above");
        let gate = g.gates_on(draw_id, "faces").map(|e| FacesGate { chain: GateChain::new(&e.edge(), &e.gates), sent: Vec::new(), anchor: IVec3::ZERO, tags: Vec::new(), ms: 0.0 });
        let pool = Arc::new(rayon::ThreadPoolBuilder::new().num_threads(p.devices.cpu_threads(opts.threads)).thread_name(|i| format!("discover-{i}")).build()?);
        // Ray queries over discovery's set: their geometry edge's timing.
        let rt = core.accel.as_ref().filter(|a| a.of_set()).map(|_| {
            let reader = g.graph.nodes.values().find(|n| n.inputs.get("geometry").map(String::as_str) == Some(vis_id));
            RtSet {
                mirror: Vec::new(),
                anchor: IVec3::ZERO,
                now: reader.is_none_or(|n| n.when("geometry") == mr_components::graph::When::Now),
                exposed: reader.and_then(|n| n.knobs.get("through")).and_then(|v| v.as_str()) == Some("exposed"),
                ahead: false,
                held: None,
            }
        });
        let s = Self {
            cpu,
            read,
            ahead: None,
            read_stages: Vec::new(),
            opts,
            visibility,
            vis,
            cover,
            world_changed: false,
            pool,
            state: Some(State::default()),
            pending: None,
            prev_cam: None,
            rec_buf,
            mirror: Vec::new(),
            dirty: Vec::new(),
            uploaded: 0,
            tag_buf,
            tags_valid: false,
            views: None,
            bind0: None,
            vis_nodes: vec![vis_id.to_string()],
            drawing,
            gate,
            rt,
            frame: Frame::default(),
        };
        Ok((core, s, far))
    }

    /// Takes back the state from an in-flight job (its records' changes kept for the next
    /// upload, as the state has them).
    fn cancel_pending(&mut self) {
        if let Some(rx) = self.pending.take()
            && let Ok(out) = rx.recv() {
            self.receive(&out.records);
            if let Some(rt) = &mut self.rt
                && !std::mem::take(&mut rt.ahead) {
                rt.apply(&out.records);
            }
            self.state = Some(out.state);
        }
        if self.state.is_none() {
            self.state = Some(State::default());
        }
    }

    /// A pass's records' changes into the mirror (uploaded by the next [`Self::upload`]); with
    /// gates on the faces, into what is sent through them.
    fn receive(&mut self, r: &Records) {
        if let Some(g) = &mut self.gate {
            r.apply(&mut g.sent);
            return;
        }
        r.apply(&mut self.mirror);
        self.dirty.extend(r.writes.iter().map(|&(s, _)| s));
    }

    /// The face set sent through the gates at the frame's time (anchor `anchor`, `tags`); the
    /// last set that arrived replaces the mirror, the records that differ marked for the
    /// upload. Returns the anchor and tags of the set the drawer draws (`None`: no gates).
    fn cross(&mut self, req: &FrameRequest, anchor: IVec3, tags: &[u32]) -> Option<(IVec3, Vec<u32>)> {
        let g = self.gate.as_mut()?;
        let start = Instant::now();
        let sent = Faces { frame_id: req.frame_id, anchor, records: g.sent.clone(), tags: tags.to_vec() };
        if let Some(f) = g.chain.gates.pass(req.time, Some(sent)).pop() {
            let mirror = &self.mirror;
            self.dirty.extend((0..f.records.len()).filter(|&i| mirror.get(i) != Some(&f.records[i])).map(|i| i as u32));
            self.mirror = f.records;
            (g.anchor, g.tags) = (f.anchor, f.tags);
        }
        g.ms = start.elapsed().as_secs_f32() * 1e3;
        Some((g.anchor, g.tags.clone()))
    }

    /// The transfer adapter of the faces (CPU to GPU): the records that changed into `rec_buf`
    /// (runs of slots closer than [`GAP`] merged into one write), the views' tags into
    /// `tag_buf`; returns how many records the GPU draws.
    fn upload(&mut self, core: &Core, tags: &[u32]) -> u32 {
        /// Unchanged slots between two changed ones written with them rather than splitting
        /// the write.
        const GAP: u32 = 64;
        let n = self.mirror.len() as u32;
        let bytes = n as u64 * REC_BYTES;
        self.uploaded = 0;
        if let Some(grew) = self.rec_buf.reserve(&core.gpu, bytes, DEVICE_BOUND) {
            if grew {
                self.bind0 = None;
            }
            let mut dirty = std::mem::take(&mut self.dirty);
            dirty.sort_unstable();
            dirty.dedup();
            let mut runs = dirty.into_iter().filter(|&s| s < n).peekable();
            while let Some(a) = runs.next() {
                let mut b = a;
                while let Some(&c) = runs.peek()
                    && c - b <= GAP {
                    b = c;
                    runs.next();
                }
                let recs = &self.mirror[a as usize..=b as usize];
                core.gpu.queue.write_buffer(self.rec_buf.buffer(), a as u64 * REC_BYTES, bytemuck::cast_slice(recs));
                self.uploaded += recs.len() as u32;
            }
        }
        // Tags for the post's view, when the algorithm provides them.
        self.tags_valid = false;
        if tags.len() == n as usize && !tags.is_empty()
            && let Some(grew) = self.tag_buf.reserve(&core.gpu, tags.len() as u64 * 4, DEVICE_BOUND) {
            if grew {
                self.bind0 = None;
            }
            core.gpu.queue.write_buffer(self.tag_buf.buffer(), 0, bytemuck::cast_slice(tags));
            self.tags_valid = true;
        }
        if bytes <= self.rec_buf.size() { n } else { 0 }
    }
}

impl CpuSampler {
    /// Discovery's settings (`tags`: for the post's view).
    fn settings(&self, tags: bool) -> Settings {
        let o = &self.opts;
        let mut s = self.vis.settings(&self.visibility, o.sky_tile.unwrap_or(8), o.keep_frames, o.margin, tags);
        s.cover = self.cover.clone().map(|k| CoverKnobs { world_changed: self.world_changed, ..k });
        s
    }

    /// Its own knobs; `None` if `name` is not one.
    fn set_knob(&mut self, name: &str, value: &ParamValue) -> Option<anyhow::Result<()>> {
        if self.vis.set(name, value).is_some() || self.cover.as_mut().and_then(|c| c.set(name, value)).is_some() {
            return Some(Ok(()));
        }
        let int = |d: i64| value.as_i64().unwrap_or(d) as u32;
        match name {
            "sky_tile" => self.opts.sky_tile = Some(int(8)),
            "keep_frames" => self.opts.keep_frames = int(8),
            "predict" => self.opts.predict = value.as_bool().unwrap_or(true),
            "margin" => self.opts.margin = value.as_f64().unwrap_or(0.0) as f32,
            "pipelined" => {
                self.opts.pipelined = value.as_bool().unwrap_or(true);
                if !self.opts.pipelined {
                    self.cancel_pending();
                }
            }
            "audit" => self.opts.audit = value.as_bool().unwrap_or(false),
            _ => return None,
        }
        Some(Ok(()))
    }

    /// The storages' groups for the shadow rays, after the acceleration structures.
    fn store(&mut self, core: &mut Core, enc: &mut wgpu::CommandEncoder, ticket: mr_gpu::Ticket, req: &FrameRequest) {
        if std::mem::replace(&mut self.frame.stored, true) {
            return;
        }
        self.frame.bound = Some(core.storages.prepare(&core.gpu, &core.world));
        if self.bind0.is_none() {
            self.bind0 = Some(self.drawing.bind(core, self.rec_buf.buffer(), self.tag_buf.buffer()));
        }
        if core.build_accel(enc, ticket, req) {
            self.bind0 = Some(self.drawing.bind(core, self.rec_buf.buffer(), self.tag_buf.buffer()));
        }
    }

    /// The drawer's passes over the frame's groups.
    fn encode(&self, core: &Core, ticket: mr_gpu::Ticket, req: &FrameRequest, pass: impl FnOnce(&DrawFrame)) {
        let f = &self.frame;
        let bound = f.bound.as_ref().expect("stored");
        let (storage_bg, more) = bound.split();
        let binds: Vec<&wgpu::BindGroup> = [self.bind0.as_ref(), f.world.as_ref(), storage_bg].into_iter().flatten().collect();
        let sky = core.sky();
        let frame = DrawFrame {
            out: f.out.as_ref().expect("set up"),
            depth: &self.drawing.depth,
            ids: self.drawing.ids(core),
            clear: wgpu::Color { r: sky[0], g: sky[1], b: sky[2], a: 1.0 },
            prepass: self.drawing.depth_prepass && req.mode == RenderMode::Lit,
            keep_depth: false,
            binds: &binds,
            more: &more,
            mesh_verts: None,
            ring: &core.ring,
            ticket,
            ts: (true, true),
            nodes: &self.drawing.draw_nodes,
        };
        pass(&frame);
    }

    /// The draw node: one instanced quad per uploaded record, shaded in the fragments when
    /// forward.
    fn draw(&mut self, core: &mut Core, enc: &mut wgpu::CommandEncoder, ticket: mr_gpu::Ticket, req: &FrameRequest) {
        self.store(core, enc, ticket, req);
        if std::mem::replace(&mut self.frame.drawn, true) {
            return;
        }
        let n = self.frame.n;
        let draw = |pass: &mut wgpu::RenderPass<'_>| {
            if n > 0 {
                pass.draw(0..4, 0..n);
            }
        };
        self.encode(core, ticket, req, |f| {
            self.drawing.drawer.encode_draw(enc, f, &draw, None, None);
            self.drawing.drawer.encode_decode(&core.gpu, enc, f);
        });
    }

    /// The shading node: the deferred drawers' pass over the ids or records.
    fn shade(&mut self, core: &mut Core, enc: &mut wgpu::CommandEncoder, ticket: mr_gpu::Ticket, req: &FrameRequest) {
        self.draw(core, enc, ticket, req);
        self.encode(core, ticket, req, |f| self.drawing.drawer.encode_shade(&core.gpu, enc, f, false, false));
    }
}

impl CpuSampler {
    /// The frame's camera and world for drawing the set (records relative to `anchor`, `n`
    /// drawn), and its counters.
    fn begin_frame(&mut self, core: &mut Core, req: &FrameRequest, anchor: IVec3, n: u32, counters: Vec<(String, f64)>, discovery_ms: f32) {
        let c = req.camera;
        self.drawing.write_frame(core, &c, req.mode, anchor);
        let world = core.world.prepare(&core.gpu, &c).clone();
        core.accum.begin(&core.gpu, &c, req.mode);
        self.frame = Frame { n, world: Some(world), out: Some(core.output.create_view(&Default::default())), counters, discovery_ms, ..Frame::default() };
    }

    /// GPU discovery's set for this frame (read back now for this camera, or pipelined: the
    /// one read back last frame for the camera predicted, none before the first frame, as a
    /// GPU edge a frame late; the next frame's read back now), its
    /// upload as CPU discovery's records (every record written: the set arrives whole), then
    /// the frame's camera and world.
    fn setup_read_back(&mut self, core: &mut Core, req: &FrameRequest) {
        let start = Instant::now();
        let c = req.camera;
        let next_cam = match (&self.prev_cam, self.opts.predict) {
            (Some(prev), true) => extrapolate(prev, &c),
            _ => c,
        };
        self.prev_cam = Some(c);
        let r = self.read.as_mut().expect("read back");
        let mut found = |camera: Camera| match r.discover(&FrameRequest { camera, ..req.clone() }) {
            Ok(f) => f.to_vec(),
            Err(e) => {
                tracing::warn!("GPU discovery: {e:#}");
                Vec::new()
            }
        };
        let faces = if self.opts.pipelined {
            let now = self.ahead.take().unwrap_or_default();
            self.ahead = Some(found(next_cam));
            now
        } else {
            found(c)
        };
        let ms = start.elapsed().as_secs_f32() * 1e3;
        let records = Records::of_faces(faces, c.split_position().0);
        if let Some(rt) = &mut self.rt {
            rt.apply(&records);
            rt.trace(core, !rt.now);
        }
        self.mirror.clear();
        self.receive(&records);
        let (anchor, n) = match self.cross(req, records.anchor, &[]) {
            Some((anchor, tags)) => (anchor, self.upload(core, &tags)),
            None => (records.anchor, self.upload(core, &[])),
        };
        let (mut counters, stages) = self.read.as_ref().expect("read back").report();
        counters.extend([("faces_drawn".into(), n as f64), ("faces_uploaded".into(), self.uploaded as f64), ("discovery_ms".into(), ms as f64)]);
        self.read_stages = stages;
        self.begin_frame(core, req, anchor, n, counters, ms);
    }
}

impl exec::State for CpuSampler {
    fn updating(&mut self, updates: &[WorldUpdate]) {
        if let Some(cpu) = &mut self.cpu {
            cpu.apply(updates);
        }
        self.world_changed |= !updates.is_empty();
        if let Some(r) = &mut self.read
            && let Err(e) = r.update(updates.to_vec()) {
            tracing::warn!("GPU discovery's world changes: {e:#}");
        }
    }

    fn updated(&mut self, _: &Core, _: &[IVec3]) -> anyhow::Result<()> {
        Ok(())
    }

    fn set_param(&mut self, core: &mut Core, name: &str, value: &ParamValue) -> Option<anyhow::Result<()>> {
        // GPU discovery's knobs are its own pipeline's (the frame's shared ones reach both).
        let read = self.read.as_mut().and_then(|r| r.offer(name, value));
        let own = self.set_knob(name, value).or_else(|| self.drawing.set_param(core, name, value));
        match (own, read) {
            (Some(Err(e)), _) => Some(Err(e)),
            (Some(Ok(())), _) => Some(Ok(())),
            (None, r) => r,
        }
    }

    /// The sampler's algorithm is read every frame; the drawer is the drawing's.
    fn switch(&mut self, core: &mut Core, s: &mr_components::graph::Switch) -> Option<anyhow::Result<()>> {
        match (s.role, &s.component) {
            (Role::Visibility, Some(c)) => {
                self.visibility = c.clone();
                Some(Ok(()))
            }
            _ => self.drawing.switch(core, s),
        }
    }

    fn resize(&mut self, core: &Core) {
        self.drawing.resize(core);
        self.cancel_pending();
        self.bind0 = None;
        self.ahead = None;
        if let Some(r) = &mut self.read
            && let Err(e) = r.resize(core.width, core.height) {
            tracing::warn!("GPU discovery's resize: {e:#}");
        }
    }

    fn memory(&self, core: &Core) -> (u64, u64) {
        // S (key + entry), the state's records and keys, the mirror.
        let s = self.state.as_ref().map_or(0, |s| s.s.len() as u64 * 16) + self.mirror.len() as u64 * 24 + self.gate.as_ref().map_or(0, |g| g.sent.len() as u64 * 8);
        let read = self.read.as_ref().map(|r| r.memory());
        let cpu = self.cpu.as_ref().map_or(0, |c| c.memory() + (core.width as u64 + 1) * (core.height as u64 + 1) * 36);
        (cpu + s + read.as_ref().map_or(0, |m| m.cpu_bytes), self.rec_buf.size() + self.drawing.memory_bytes(core) + read.map_or(0, |m| m.gpu_bytes))
    }
}

impl Region for CpuSampler {
    fn compile(&mut self, _: &mut Core, req: &FrameRequest) -> anyhow::Result<()> {
        self.drawing.check_state(req.mode, None)
    }

    /// Discovery on the CPU: this frame's face set (from the job launched last frame, or
    /// discovered now), its upload (the faces' transfer), the audit and the next frame's job;
    /// then the frame's camera and world.
    fn setup(&mut self, core: &mut Core, req: &FrameRequest) {
        if self.read.is_some() {
            return self.setup_read_back(core, req);
        }
        let start = Instant::now();
        let (w, h) = (core.width, core.height);
        let grid = self.cpu.as_mut().expect("CPU discovery's world").snapshot();
        let viewed = core.view.as_ref().is_some_and(|v| self.quantities().contains(&v.quantity));
        let settings = self.settings(viewed);
        self.world_changed = false;
        let c = req.camera;

        // 1. The face set for this frame: from the job launched last frame, or (first
        //    frame / not pipelined) discovered now for this exact camera.
        let out = match self.pending.take().map(|rx| rx.recv()) {
            Some(Ok(out)) => out,
            // The job's thread died: discover now.
            _ => {
                let st = self.state.take().unwrap_or_default();
                self.pool.install(|| grid.discover(st, &c, w, h, &settings))
            }
        };
        let wait_ms = start.elapsed().as_secs_f64() * 1e3;

        // 2. The faces to the GPU (through the gates on them, if any), and to the ray queries
        //    tracing them: the set discovered for this frame's camera (pipelined, they read it
        //    within the frame: discovered now, the drawer's next set) or the drawer's.
        if let Some(rt) = &mut self.rt {
            if !std::mem::take(&mut rt.ahead) {
                rt.apply(&out.records);
            }
            if !(rt.now && self.opts.pipelined) {
                rt.trace(core, !rt.now && !self.opts.pipelined);
            }
        }
        self.receive(&out.records);
        let (anchor, n) = match self.cross(req, out.records.anchor, &out.records.tags) {
            Some((anchor, tags)) => (anchor, self.upload(core, &tags)),
            None => (out.records.anchor, self.upload(core, &out.records.tags)),
        };

        // 3. Optional audit against a full per-pixel cast of the camera actually drawn.
        let audit = if self.opts.audit {
            let t = Instant::now();
            let (px, faces, hit) = self.pool.install(|| grid.audit(&out.state.s, &c, w, h));
            Some((px, faces, hit, t.elapsed().as_secs_f64() * 1e3))
        } else {
            None
        };

        // 4. Launch discovery for the next frame; it runs while the GPU draws this one (or
        //    hand on the set discovered now).
        let faces_s = out.state.s.len();
        let next_cam = match (&self.prev_cam, self.opts.predict) {
            (Some(prev), true) => extrapolate(prev, &c),
            _ => c,
        };
        self.prev_cam = Some(c);
        if let Some(rt) = &mut self.rt
            && rt.now && self.opts.pipelined {
            // The ray queries read discovery's value of this frame, the set the drawer draws
            // the frame after: discovered now (for the camera it is discovered for), handed on.
            let o = self.pool.install(|| grid.discover(out.state, &next_cam, w, h, &settings));
            rt.apply(&o.records);
            rt.ahead = true;
            rt.trace(core, false);
            let (tx, rx) = channel();
            let _ = tx.send(o);
            self.pending = Some(rx);
            self.state = None;
        } else {
            self.state = Some(out.state);
            if self.opts.pipelined {
                let st = self.state.take().unwrap();
                let (tx, rx) = channel();
                let g = grid.clone();
                self.pool.spawn(move || {
                    let _ = tx.send(g.discover(st, &next_cam, w, h, &settings));
                });
                self.pending = Some(rx);
            }
        }

        // 5. The frame's camera and world for drawing S.
        let pixels = (w as f64) * (h as f64);
        let mut counters = vec![
            ("rays".into(), out.rays as f64),
            ("rays_per_pixel".into(), out.rays as f64 / pixels),
            ("faces_s".into(), faces_s as f64),
            ("faces_drawn".into(), n as f64),
            ("faces_uploaded".into(), self.uploaded as f64),
            ("faces_found".into(), out.faces_found as f64),
            ("quadtree_ms".into(), out.phase_ms[0] as f64),
            ("gather_ms".into(), out.quad_ms[0] as f64),
            ("trace_ms".into(), out.quad_ms[1] as f64),
            ("classify_ms".into(), out.quad_ms[2] as f64),
            ("merge_ms".into(), out.phase_ms[1] as f64),
            ("build_ms".into(), out.phase_ms[2] as f64),
            ("tiles_accepted".into(), out.tiles_accepted as f64),
            ("discovery_ms".into(), out.ms as f64),
            ("algorithm_cluster".into(), (self.visibility == "cluster") as u32 as f64),
            ("wait_ms".into(), wait_ms),
        ];
        if let Some((px, faces, hit, ms)) = audit {
            counters.push(("miss_px".into(), px as f64));
            counters.push(("miss_px_pct".into(), 100.0 * px as f64 / pixels));
            counters.push(("miss_faces".into(), faces as f64));
            counters.push(("hit_px".into(), hit as f64));
            counters.push(("audit_ms".into(), ms));
        }
        counters.extend(out.extra);
        self.begin_frame(core, req, anchor, n, counters, out.ms);
    }

    fn stats(&self, core: &Core, req: &FrameRequest) -> (Vec<(String, f64)>, Option<Legend>, Vec<StageTime>) {
        let f = &self.frame;
        let (accel, accel_stages) = core.accel_stats();
        let counters = f.counters.iter().cloned().chain(core.accum.counter(req.mode)).chain(core.storages.counters()).chain(accel).collect();
        let gate = self.gate.as_ref().map(|g| StageTime::cpu("gate", &g.chain.nodes.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>(), g.ms));
        let stages = [StageTime::cpu("discover", &self.vis_nodes, f.discovery_ms)].into_iter().chain(gate).chain(accel_stages).chain(self.read_stages.iter().cloned()).collect();
        (counters, None, stages)
    }

    fn gates(&self) -> Vec<GateReport> {
        self.gate.as_ref().map_or(vec![], |g| g.chain.reports())
    }

    fn quantities(&self) -> &'static [Quantity] {
        quantities(&self.visibility)
    }

    /// The viewed quantity, where it is cluster discovery's: its tags rasterised.
    fn view(&mut self, core: &Core, enc: &mut wgpu::CommandEncoder, ticket: mr_gpu::Ticket) {
        let Some(name) = core.view.as_ref().map(|v| v.quantity.name).filter(|_| self.tags_valid) else { return };
        let Some(&q) = self.quantities().iter().find(|q| q.name == name) else { return };
        if self.views.as_ref().is_none_or(|v| !v.is(core, q.name)) {
            let module = self.drawing.module(core, "discover view", "");
            self.views = Some(CategoryRaster::new(core, q.name, &self.drawing.pl_draw, &module, &format!("fs_{}", q.name)));
        }
        // A diagnostic, not a node's work.
        core.ring.stage(enc, ticket, "view", &[]);
        let f = &self.frame;
        let (Some(bind), Some(world), Some(bound)) = (self.bind0.as_ref(), f.world.as_ref(), f.bound.as_ref()) else { return };
        let n = f.n;
        self.views.as_ref().unwrap().encode(core, enc, bind, world, bound, |pass| {
            if n > 0 {
                pass.draw(0..4, 0..n);
            }
        });
    }

    fn finish(&mut self, _: &Core, _: &mut wgpu::CommandEncoder, _: mr_gpu::Ticket) {}
}

/// The storages the shadow rays walk (after the acceleration structures).
struct Storage;
/// The face drawer's draw passes.
struct DrawFaces;
/// The deferred drawers' shading pass.
struct Shading;

impl Node<CpuSampler> for Storage {
    fn run(&mut self, cx: &mut Cx<CpuSampler>) {
        cx.region.store(cx.core, cx.enc, cx.ticket, cx.req);
    }
}

impl Node<CpuSampler> for DrawFaces {
    fn run(&mut self, cx: &mut Cx<CpuSampler>) {
        cx.region.draw(cx.core, cx.enc, cx.ticket, cx.req);
    }
}

impl Node<CpuSampler> for Shading {
    fn run(&mut self, cx: &mut Cx<CpuSampler>) {
        cx.region.shade(cx.core, cx.enc, cx.ticket, cx.req);
    }
}

/// The CPU discovery executor for `g`: storages, drawing and shading as nodes (discovery on
/// the CPU and the records' upload run before them: the visibility node and its transfer).
pub(crate) fn create(p: &InitParams, devices: &Devices, waker: Waker, g: &Checked, world: Option<fn() -> grid::CpuWorld>) -> anyhow::Result<Box<dyn Renderer>> {
    let passes = exec::passes(g, crate::home_slot(g), |role, _component| -> Option<Box<dyn Node<CpuSampler>>> {
        Some(match role {
            Role::Storage => Box::new(Storage),
            Role::Draw => Box::new(DrawFaces),
            Role::Shading => Box::new(Shading),
            _ => return None,
        })
    })?;
    crate::exec::run_or_split(p, CpuSampler::new(p, devices, waker, g, world)?, g, passes)
}
