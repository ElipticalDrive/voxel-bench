//! Ray queries' acceleration structures: one BLAS per chunk from the
//! geometry node the `rayquery` kernels trace (`greedy` / `naive` quads as triangles, or
//! `boxes`, one AABB per occupied 4^3 brick with a software DDA inside), and a TLAS of the
//! chunks translated relative to the camera's block, rebuilt every frame (precision never
//! degrades far from the origin). The core keeps them when any ray-casting site of the graph
//! is a ray query (the primary rays of `rayquery-gpu`, or another region's shadow and bounce rays),
//! bound in group 0 from [`ACCEL_BINDING`]; the trace (`g_rt_trace`, from the geometry
//! component) sits in the root, as naga cannot write ray queries back into a module.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

use glam::IVec3;
use mr_components::geometry::{Knobs, Merge, RtKind};
use mr_core::chunk::cell_of_index;
use mr_core::gate::{GateChain, GateNode, GateReport, Get, Put, Wire, WireError};
use mr_core::*;
use mr_gpu::voxels::VoxelWorld;
use mr_gpu::{DEVICE_BOUND, Gpu, GrowableBuffer, RangeAlloc, wgpu};
use rayon::prelude::*;

/// Group 0's bindings of the acceleration structures: the TLAS, the geometry hits are decoded
/// from, the chunk info per instance slot (between the hit records and the region's).
pub(crate) const ACCEL_BINDING: u32 = 5;

/// How the acceleration structures are built (the geometry node's knobs and the build's).
#[derive(Clone)]
pub(crate) struct AccelSpec {
    /// The geometry component.
    pub geometry: String,
    /// naive: skip faces hidden by solid neighbours.
    pub cull: bool,
    /// Prefer fast BVH builds over fast traversal (a build flag, not code).
    pub fast_build: bool,
    /// Chunk BLAS rebuilds per frame, nearest first (0 = all).
    pub build_budget: usize,
    /// The gates on the geometry's edges into the ray queries (the edge, its gates).
    pub gates: Option<(String, Vec<GateNode>)>,
    /// A culling node between the geometry and the ray queries: they trace its culled set
    /// (the chunks in view, the face directions turned to the camera), as the rasteriser
    /// draws it.
    pub culled: Option<String>,
    /// The geometry is a discovery node's face set ([`Accel::set_faces`] each frame), not
    /// meshed from the world.
    pub set: bool,
}

const MAX_SLOTS: u32 = 1 << 16;
const NO_BRICK: u32 = 0xffff_ffff;

struct ChunkAs {
    slot: u32,
    blas: wgpu::Blas,
    /// Range in the shared geometry buffer (u32 units).
    range: (u32, u32),
    _inputs: Vec<wgpu::Buffer>,
}

/// CPU-side geometry for one chunk's BLAS, derived from its primitives (the quads, or the
/// occupied bricks: what crosses a gate).
enum Built {
    Triangles { vertices: Vec<[f32; 3]>, indices: Vec<u32>, quads: Vec<[u32; 2]> },
    Aabbs { boxes: Vec<[f32; 6]>, bricks: Vec<u32> },
}

impl Built {
    /// Two triangles per quad.
    fn triangles(quads: Vec<[u32; 2]>) -> Self {
        let mut vertices = Vec::with_capacity(quads.len() * 4);
        let mut indices = Vec::with_capacity(quads.len() * 6);
        for q in &quads {
            let base = vertices.len() as u32;
            vertices.extend(mr_mesh::Quad::decode(*q).corners().map(|c| c.to_array()));
            indices.extend([base, base + 1, base + 2, base + 2, base + 1, base + 3]);
        }
        Built::Triangles { vertices, indices, quads }
    }

    /// One box per occupied 4^3 brick (index `x | z << 3 | y << 6`), the whole chunk for
    /// [`NO_BRICK`] (a uniform solid chunk).
    fn aabbs(bricks: Vec<u32>) -> Self {
        let boxes = bricks
            .iter()
            .map(|&bi| {
                if bi == NO_BRICK {
                    return [0.0, 0.0, 0.0, 32.0, 32.0, 32.0];
                }
                let b = bi as i32;
                let lo = IVec3::new(b & 7, (b >> 6) & 7, (b >> 3) & 7).as_vec3() * 4.0;
                [lo.x, lo.y, lo.z, lo.x + 4.0, lo.y + 4.0, lo.z + 4.0]
            })
            .collect();
        Built::Aabbs { boxes, bricks }
    }

    /// The primitives it is derived from, as words (a quad two, a brick one).
    fn words(&self) -> &[u32] {
        match self {
            Built::Triangles { quads, .. } => bytemuck::cast_slice(quads),
            Built::Aabbs { bricks, .. } => bricks,
        }
    }
}

/// A chunk's primitives on their way from the geometry to its BLAS (none: the chunk is gone
/// or has no surface).
struct ChunkGeometry {
    pos: IVec3,
    built: Option<Built>,
}

impl Wire for ChunkGeometry {
    /// One stream per chunk: its changes stay in order.
    fn stream(&self) -> Option<u64> {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.pos.to_array().hash(&mut h);
        Some(h.finish() | 1)
    }

    fn pieces(&self) -> u32 {
        self.built.is_some() as u32
    }

    fn encode(&self, out: &mut Vec<u8>) {
        let words = self.built.as_ref().map_or(&[][..], |b| b.words());
        out.reserve(17 + words.len() * 4);
        let mut p = Put(out);
        self.pos.to_array().into_iter().for_each(|c| p.i32(c));
        p.u8(match self.built {
            None => 0,
            Some(Built::Triangles { .. }) => 1,
            Some(Built::Aabbs { .. }) => 2,
        });
        p.u32(words.len() as u32);
        p.bytes(bytemuck::cast_slice(words));
    }

    fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        let mut g = Get(bytes);
        let pos = IVec3::new(g.i32()?, g.i32()?, g.i32()?);
        let kind = g.u8()?;
        let n = g.count(4)?;
        let mut words = vec![0u32; n];
        bytemuck::cast_slice_mut::<u32, u8>(&mut words).copy_from_slice(g.take(n * 4)?);
        g.end()?;
        let built = match kind {
            0 if n == 0 => None,
            1 if n % 2 == 0 && n > 0 => Some(Built::triangles(bytemuck::cast_slice(&words).to_vec())),
            2 if n > 0 && words.iter().all(|&b| b == NO_BRICK || b < 512) => Some(Built::aabbs(words)),
            _ => return Err(WireError(format!("chunk geometry of kind {kind} with {n} words"))),
        };
        Ok(ChunkGeometry { pos, built })
    }
}

/// The gates on the geometry: the chunks it built since the last frame, what was last sent
/// per chunk (a hash: a neighbour rebuilt to the same primitives is not sent again), what
/// arrived and waits for its BLAS build (the latest per chunk), the host's time in the gates
/// this frame.
struct GeometryGate {
    chain: GateChain,
    sent: HashMap<IVec3, u64>,
    arrived: HashMap<IVec3, Option<Built>>,
    ms: f64,
}

impl GeometryGate {
    /// Puts the chunks built this frame whose primitives differ from what was last sent
    /// through the gates at `now`, and keeps what arrives.
    fn pass(&mut self, now: f64, built: Vec<(IVec3, Option<Built>)>) {
        use std::hash::{Hash, Hasher};
        let start = Instant::now();
        let mut out = vec![];
        for (pos, built) in built {
            let same = match &built {
                None => self.sent.remove(&pos).is_none(),
                Some(b) => {
                    let mut h = std::collections::hash_map::DefaultHasher::new();
                    b.words().hash(&mut h);
                    self.sent.insert(pos, h.finish()) == Some(h.finish())
                }
            };
            if !same {
                out.push(ChunkGeometry { pos, built });
            }
        }
        for c in self.chain.gates.pass_all(now, out) {
            self.arrived.insert(c.pos, c.built);
        }
        self.ms = start.elapsed().as_secs_f64() * 1e3;
    }
}

fn tlas(gpu: &Gpu, cap: u32) -> wgpu::Tlas {
    gpu.device.create_tlas(&wgpu::CreateTlasDescriptor {
        label: Some("chunks"),
        max_instances: cap,
        flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
        update_mode: wgpu::AccelerationStructureUpdateMode::Build,
    })
}

impl AccelSpec {
    /// For the ray queries of `walks`, if it has any: their geometry node with its knobs
    /// (`cull`, `fast_build`, `build_budget`; `merge` only `block`: ray queries have no
    /// per-pixel block lookup).
    pub fn of(g: &mr_components::graph::Checked, walks: &mr_components::shaders::Walks) -> anyhow::Result<Option<Self>> {
        let Some(geo) = &walks.geometry else { return Ok(None) };
        if geo.set {
            return Ok(Some(Self { geometry: geo.component.clone(), cull: true, fast_build: false, build_budget: 0, gates: gates_of(g, &geo.node), culled: None, set: true }));
        }
        let knobs = &g.node(&geo.node).knobs;
        let merge = knobs.get("merge").and_then(|v| v.as_str()).unwrap_or("block");
        anyhow::ensure!(merge == "block", "`{}`: merge = `{merge}`: ray queries have no per-pixel block lookup (only `block`)", geo.node);
        Ok(Some(Self {
            geometry: geo.component.clone(),
            cull: knobs.get("cull").and_then(|v| v.as_bool()).unwrap_or(true),
            fast_build: knobs.get("fast_build").and_then(|v| v.as_bool()).unwrap_or(false),
            build_budget: knobs.get("build_budget").and_then(|v| v.as_integer()).unwrap_or(0).max(0) as usize,
            gates: gates_of(g, &geo.node),
            culled: geo.culled.clone(),
            set: false,
        }))
    }
}

/// The gates on `geometry`'s edges (`accept` has them all alike), as the edge and its gates.
pub(crate) fn gates_of(g: &mr_components::graph::Checked, geometry: &str) -> Option<(String, Vec<GateNode>)> {
    g.gates.iter().find(|e| e.source == geometry).map(|e| (e.edge(), e.gates.clone()))
}

impl AccelSpec {
    /// Its gates' nodes (empty without).
    pub fn gate_nodes(&self) -> Vec<String> {
        self.gates.iter().flat_map(|(_, n)| n.iter().map(|(id, _)| id.clone())).collect()
    }
}

/// The acceleration structures and the geometry their hits are decoded from.
pub(crate) struct Accel {
    gpu: Arc<Gpu>,
    pub rt: RtKind,
    geometry: String,
    knobs: Knobs,
    pub fast_build: bool,
    pub build_budget: usize,
    tlas: wgpu::Tlas,
    tlas_cap: u32,
    geo_buf: GrowableBuffer,
    geo_alloc: RangeAlloc,
    chunk_info: wgpu::Buffer,
    chunks: HashMap<IVec3, ChunkAs>,
    free_slots: Vec<u32>,
    dirty: HashSet<IVec3>,
    /// The gates between the geometry and the BLAS builds, if any.
    gate: Option<GeometryGate>,
    /// The bindings changed (the TLAS or the geometry buffer grew).
    rebind: bool,
    /// Through a culling: only the chunks in view are instances, each with its face
    /// directions turned to the camera in its custom data (bits 16-21 over the slot).
    culled: bool,
    /// A face set's unit quads per chunk (the geometry is the set, not the world's).
    set: Option<HashMap<IVec3, Vec<[u32; 2]>>>,
    /// This frame's TLAS instances, BLAS rebuilds and their CPU time.
    instances: u32,
    rebuilt: usize,
    pub build_ms: f64,
}

impl Accel {
    pub fn new(gpu: &Arc<Gpu>, s: &AccelSpec) -> anyhow::Result<Self> {
        let (_, rt) = mr_components::geometry::rt(&s.geometry).ok_or_else(|| anyhow::anyhow!("geometry `{}` builds no acceleration structure (have: greedy, naive, boxes)", s.geometry))?;
        let geo_buf = GrowableBuffer::new(gpu, "geometry", 1 << 20, u64::MAX, wgpu::BufferUsages::STORAGE);
        let geo_words = (geo_buf.size() / 4) as u32;
        let chunk_info = gpu.storage("chunk info", MAX_SLOTS as u64 * 16, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST, || "the BLAS slots (fixed)".into());
        let tlas_cap = 4096;
        Ok(Self {
            tlas: tlas(gpu, tlas_cap),
            tlas_cap,
            geo_buf,
            rt,
            geometry: s.geometry.clone(),
            knobs: Knobs { merge: Merge::Block, cull: s.cull },
            fast_build: s.fast_build,
            build_budget: s.build_budget,
            geo_alloc: RangeAlloc::new(geo_words),
            chunk_info,
            chunks: HashMap::new(),
            free_slots: (0..MAX_SLOTS).rev().collect(),
            dirty: HashSet::new(),
            gate: s.gates.as_ref().map(|(edge, nodes)| GeometryGate { chain: GateChain::new(edge, nodes), sent: HashMap::new(), arrived: HashMap::new(), ms: 0.0 }),
            rebind: false,
            culled: s.culled.is_some(),
            set: s.set.then(HashMap::new),
            instances: 0,
            rebuilt: 0,
            build_ms: 0.0,
            gpu: gpu.clone(),
        })
    }

    /// The root's code: the bindings and the geometry's trace `g_rt_trace(o, d, max_t,
    /// shadow)`; `flags` is the ray flags of rays that are not shadow rays (a WGSL
    /// expression: the primary rays' triangle culling, or `0u`).
    pub fn wgsl(&self, flags: &str) -> String {
        wgsl(&self.geometry, flags, self.culled)
    }

    /// Whether the ray queries trace a culling's set (the TLAS needs the camera's frustum).
    pub fn culled(&self) -> bool {
        self.culled
    }

    /// Only the boxes' DDA reads voxels.
    pub fn reads_voxels(&self) -> bool {
        matches!(self.rt, RtKind::Boxes)
    }

    pub fn layout_entries(&self, stages: wgpu::ShaderStages) -> Vec<wgpu::BindGroupLayoutEntry> {
        let e = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: stages, ty, count: None };
        let ro = wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None };
        vec![e(ACCEL_BINDING, wgpu::BindingType::AccelerationStructure { vertex_return: false }), e(ACCEL_BINDING + 1, ro), e(ACCEL_BINDING + 2, ro)]
    }

    pub fn bind_entries(&self) -> Vec<wgpu::BindGroupEntry<'_>> {
        vec![
            wgpu::BindGroupEntry { binding: ACCEL_BINDING, resource: wgpu::BindingResource::AccelerationStructure(&self.tlas) },
            wgpu::BindGroupEntry { binding: ACCEL_BINDING + 1, resource: self.geo_buf.buffer().as_entire_binding() },
            wgpu::BindGroupEntry { binding: ACCEL_BINDING + 2, resource: self.chunk_info.as_entire_binding() },
        ]
    }

    /// Chunks the GPU world changed (triangles: their neighbours too, whose face culling
    /// depends on them).
    pub fn updated(&mut self, world: &VoxelWorld, changed: &[IVec3]) {
        if self.set.is_some() {
            return;
        }
        for &pos in changed {
            self.dirty.insert(pos);
            if let RtKind::Triangles(_) = self.rt {
                for f in Face::ALL {
                    let nb = pos + f.normal();
                    if self.chunks.contains_key(&nb) || world.chunk(nb).is_some() {
                        self.dirty.insert(nb);
                    }
                }
            }
        }
    }

    /// Whether the geometry is a face set ([`Self::set_faces`]).
    pub fn of_set(&self) -> bool {
        self.set.is_some()
    }

    /// The face set traced from now on (absolute cell, face in `Face::ALL` order, block): one
    /// unit quad per face; the chunks whose quads changed are rebuilt.
    pub fn set_faces(&mut self, faces: impl IntoIterator<Item = (IVec3, u32, u16)>) {
        let Some(old) = &mut self.set else { return };
        let new = unit_quads(faces);
        self.dirty.extend(new.iter().filter(|(c, q)| old.get(c) != Some(q)).map(|(c, _)| *c));
        self.dirty.extend(old.keys().filter(|c| !new.contains_key(c)).copied());
        *old = new;
    }

    /// The face set traced from now on, its faces or (`exposed`) every exposed face of their
    /// blocks in `world` (a block's point's mask: `points::of_faces`).
    pub fn set_faces_through(&mut self, faces: impl IntoIterator<Item = (IVec3, u32, u16)>, exposed: bool, world: &VoxelWorld) {
        if !exposed {
            self.set_faces(faces);
            return;
        }
        let points = mr_components::geometry::points::of_faces(faces, Some(&|c| world.chunk(c)));
        self.set_faces(points.into_values().flatten().flat_map(|p| {
            let cell = IVec3::new(p[0] as i32, p[1] as i32, p[2] as i32);
            (0..6u32).filter(move |f| p[3] >> (16 + f) & 1 != 0).map(move |f| (cell, f, p[3] as u16))
        }));
    }

    /// Builds this frame's structures into `enc`: dirty chunks' BLASes (through the gates
    /// at `now`, if any), then the TLAS with the instances relative to `cam_block`; through a
    /// culling (`view`: the camera's view-projection and its offset in its block) only the
    /// chunks in view, with the face directions turned to the camera. Returns whether the
    /// bindings changed.
    pub fn build(&mut self, world: &VoxelWorld, enc: &mut wgpu::CommandEncoder, cam_block: IVec3, view: Option<(glam::Mat4, glam::Vec3)>, now: f64) -> bool {
        let start = Instant::now();
        self.rebuilt = self.rebuild(world, enc, cam_block >> 5, now);
        self.build_ms = start.elapsed().as_secs_f64() * 1e3;
        let n = self.chunks.len() as u32;
        if n > self.tlas_cap {
            self.tlas_cap = n.next_power_of_two();
            self.tlas = tlas(&self.gpu, self.tlas_cap);
            self.rebind = true;
        }
        let view = view.filter(|_| self.culled).map(|(m, frac)| (crate::faces::mesh::frustum_planes(m), frac));
        let mut k = 0;
        for (pos, ch) in &self.chunks {
            let t = (*pos * 32 - cam_block).as_vec3();
            let mut custom = ch.slot;
            if let Some((planes, frac)) = &view {
                let (min, max) = (t - *frac, t - *frac + 32.0);
                if !crate::faces::mesh::aabb_visible(planes, min, max) {
                    continue;
                }
                custom |= crate::faces::mesh::directions_in_view(min, max) << 16;
            }
            let transform = [1.0, 0.0, 0.0, t.x, 0.0, 1.0, 0.0, t.y, 0.0, 0.0, 1.0, t.z];
            self.tlas[k] = Some(wgpu::TlasInstance::new(&ch.blas, transform, custom, 0xff));
            k += 1;
        }
        let n = k as u32;
        let used = self.tlas.get().iter().filter(|i| i.is_some()).count() as u32;
        for k in n..used.max(n) {
            self.tlas[k as usize] = None;
        }
        enc.build_acceleration_structures(std::iter::empty(), std::iter::once(&self.tlas));
        self.instances = n;
        std::mem::take(&mut self.rebind)
    }

    /// The host's time in the gates this frame (`None` without gates).
    pub fn gate_ms(&self) -> Option<f32> {
        self.gate.as_ref().map(|g| g.ms as f32)
    }

    pub fn gate_reports(&self) -> Vec<GateReport> {
        self.gate.as_ref().map_or(vec![], |g| g.chain.reports())
    }

    pub fn counters(&self) -> Vec<(String, f64)> {
        // Primitives in all BLASes: a quad is two words of the geometry buffer, a box one.
        let words: u64 = self.chunks.values().map(|c| c.range.1 as u64).sum();
        let primitives = if matches!(self.rt, RtKind::Boxes) { words } else { words / 2 };
        vec![
            ("instances".into(), self.instances as f64),
            ("blas_rebuilt".into(), self.rebuilt as f64),
            ("build_ms".into(), self.build_ms),
            ("primitives".into(), primitives as f64),
        ]
    }

    /// Its knobs; `None` if `name` is not one.
    pub fn set_param(&mut self, name: &str, value: &ParamValue) -> Option<anyhow::Result<()>> {
        match name {
            "fast_build" => self.fast_build = value.as_bool().unwrap_or(false),
            "build_budget" => self.build_budget = value.as_i64().unwrap_or(0) as usize,
            _ => return None,
        }
        Some(Ok(()))
    }

    pub fn memory_bytes(&self) -> u64 {
        // BLAS sizes are driver-internal; BLAS input buffers are a lower bound.
        let inputs: u64 = self.chunks.values().flat_map(|c| c._inputs.iter()).map(|b| b.size()).sum();
        self.geo_buf.size() + self.chunk_info.size() + inputs
    }

    fn drop_chunk(&mut self, pos: IVec3) {
        if let Some(c) = self.chunks.remove(&pos) {
            self.geo_alloc.free(c.range.0, c.range.1);
            self.free_slots.push(c.slot);
        }
    }

    fn build_geometry(&self, world: &VoxelWorld, pos: IVec3) -> Option<Built> {
        if let Some(set) = &self.set {
            return set.get(&pos).filter(|q| !q.is_empty()).map(|q| Built::triangles(q.clone()));
        }
        match self.rt {
            RtKind::Triangles(mesh) => {
                let center = world.chunk(pos)?;
                let neighbors = Face::ALL.map(|f| world.chunk(pos + f.normal()));
                let mesh = mesh(center, neighbors, 0, self.knobs);
                (!mesh.quads.is_empty()).then(|| Built::triangles(mesh.quads))
            }
            RtKind::Boxes => match world.chunk(pos)? {
                ChunkData::Uniform(b) if b.is_air() => None,
                ChunkData::Uniform(_) => Some(Built::aabbs(vec![NO_BRICK])),
                ChunkData::Dense(d) => {
                    let mut occupied = [false; 512];
                    for (i, b) in d.0.iter().enumerate() {
                        if b.is_solid() {
                            let l: IVec3 = cell_of_index(i) >> 2;
                            occupied[(l.x | (l.z << 3) | (l.y << 6)) as usize] = true;
                        }
                    }
                    let bricks: Vec<u32> = occupied.iter().enumerate().filter(|(_, o)| **o).map(|(bi, _)| bi as u32).collect();
                    (!bricks.is_empty()).then(|| Built::aabbs(bricks))
                }
            },
        }
    }

    /// Rebuilds BLASes of dirty chunks into `enc`. Returns how many were rebuilt. The
    /// per-chunk inputs and BLASes grow with the world (radius) and the geometry: when the
    /// device runs out of memory for them, the renderer fails naming that (the errors that
    /// follow from the first refused allocation are its consequences, not reported).
    fn rebuild(&mut self, world: &VoxelWorld, enc: &mut wgpu::CommandEncoder, near: IVec3, now: f64) -> usize {
        // Through gates: the geometry builds every dirty chunk, the gates carry them, and
        // what arrived waits for its BLAS build (within the budget).
        let built = if let Some(mut g) = self.gate.take() {
            let dirty: Vec<IVec3> = self.dirty.drain().collect();
            let fresh: Vec<(IVec3, Option<Built>)> = dirty.par_iter().map(|&p| (p, self.build_geometry(world, p))).collect();
            g.pass(now, fresh);
            let (take, _) = budgeted(g.arrived.keys().copied().collect(), self.build_budget, near);
            let take: Vec<_> = take.into_iter().map(|p| (p, g.arrived.remove(&p).unwrap())).collect();
            self.gate = Some(g);
            take
        } else {
            if self.dirty.is_empty() {
                return 0;
            }
            let (take, keep) = budgeted(self.dirty.drain().collect(), self.build_budget, near);
            self.dirty.extend(keep);
            take.par_iter().map(|&p| (p, self.build_geometry(world, p))).collect()
        };
        if built.is_empty() {
            return 0;
        }
        let oom = self.gpu.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let invalid = self.gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let n = self.stage(world, enc, built);
        let invalid = pollster::block_on(invalid.pop());
        if let Some(e) = pollster::block_on(oom.pop()) {
            let bytes: u64 = self.chunks.values().flat_map(|c| c._inputs.iter()).map(|b| b.size()).sum();
            self.gpu.fail(format!(
                "geometry: acceleration structure: the device is out of memory for the chunks' BLAS inputs ({} chunks resident, {:.0} MiB of inputs; they grow with the radius and the geometry's faces): {e}; lower the client's radius or use a geometry with fewer faces",
                self.chunks.len(),
                bytes as f64 / (1u64 << 20) as f64
            ));
        } else if let Some(e) = invalid {
            self.gpu.fail(format!("wgpu error: {e}"));
        }
        n
    }

    /// Builds the BLASes of `built` into `enc` (a chunk without geometry dropped).
    fn stage(&mut self, world: &VoxelWorld, enc: &mut wgpu::CommandEncoder, built: Vec<(IVec3, Option<Built>)>) -> usize {
        let flags = if self.fast_build { wgpu::AccelerationStructureFlags::PREFER_FAST_BUILD } else { wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE };
        // Everything referenced by the build entries must outlive the build call.
        let mut staged: Vec<(IVec3, u32, wgpu::Blas, wgpu::BlasGeometrySizeDescriptors, Vec<wgpu::Buffer>, (u32, u32))> = vec![];
        for (pos, b) in built {
            let old_slot = self.chunks.get(&pos).map(|c| c.slot);
            if let Some(c) = self.chunks.remove(&pos) {
                self.geo_alloc.free(c.range.0, c.range.1);
                if b.is_none() {
                    self.free_slots.push(c.slot);
                }
            }
            let Some(b) = b else { continue };
            let Some(slot) = old_slot.or_else(|| self.free_slots.pop()) else {
                self.gpu.fail(format!("geometry: acceleration structure: more than {MAX_SLOTS} chunks; rays would miss the rest; lower the client's radius"));
                continue;
            };
            // Created, then written: `create_buffer_init`'s mapping panics when the device
            // refuses the allocation, before the error can be named.
            let gpu = &self.gpu;
            let upload = |data: &[u8]| {
                let b = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("blas input"), size: (data.len() as u64).next_multiple_of(4).max(4), usage: wgpu::BufferUsages::BLAS_INPUT | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
                gpu.queue.write_buffer(&b, 0, data);
                b
            };
            let (sizes, inputs, words, info) = match &b {
                Built::Triangles { vertices, indices, quads } => {
                    let vb = upload(bytemuck::cast_slice(vertices));
                    let ib = upload(bytemuck::cast_slice(indices));
                    let sizes = wgpu::BlasGeometrySizeDescriptors::Triangles {
                        descriptors: vec![wgpu::BlasTriangleGeometrySizeDescriptor {
                            vertex_format: wgpu::VertexFormat::Float32x3,
                            vertex_count: vertices.len() as u32,
                            index_format: Some(wgpu::IndexFormat::Uint32),
                            index_count: Some(indices.len() as u32),
                            flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE,
                        }],
                    };
                    (sizes, vec![vb, ib], bytemuck::cast_slice::<[u32; 2], u32>(quads).to_vec(), None)
                }
                Built::Aabbs { boxes, bricks } => {
                    let ab = upload(bytemuck::cast_slice(boxes));
                    let sizes = wgpu::BlasGeometrySizeDescriptors::AABBs {
                        descriptors: vec![wgpu::BlasAABBGeometrySizeDescriptor {
                            primitive_count: boxes.len() as u32,
                            flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE,
                        }],
                    };
                    (sizes, vec![ab], bricks.clone(), Some(world.table_lookup(pos).unwrap_or(0xffff_ffff)))
                }
            };
            let Some((off, grew)) = self.geo_buf.alloc(&self.gpu, &mut self.geo_alloc, words.len() as u32, 4, DEVICE_BOUND) else {
                self.free_slots.push(slot);
                continue;
            };
            if grew {
                self.rebind = true;
            }
            self.gpu.queue.write_buffer(self.geo_buf.buffer(), off as u64 * 4, bytemuck::cast_slice(&words));
            // Triangles: first quad; boxes: chunk-table value and first brick.
            let info = match info {
                None => [off / 2, 0, 0, 0],
                Some(value) => [value, off, 0, 0],
            };
            self.gpu.queue.write_buffer(&self.chunk_info, slot as u64 * 16, bytemuck::cast_slice(&info));
            let blas = self.gpu.device.create_blas(&wgpu::CreateBlasDescriptor { label: None, flags, update_mode: wgpu::AccelerationStructureUpdateMode::Build }, sizes.clone());
            staged.push((pos, slot, blas, sizes, inputs, (off, words.len() as u32)));
        }
        let n = staged.len();
        {
            let tri_geo: Vec<Vec<wgpu::BlasTriangleGeometry>> = staged
                .iter()
                .map(|(_, _, _, sizes, inputs, _)| match sizes {
                    wgpu::BlasGeometrySizeDescriptors::Triangles { descriptors } => vec![wgpu::BlasTriangleGeometry {
                        size: &descriptors[0],
                        vertex_buffer: &inputs[0],
                        first_vertex: 0,
                        vertex_stride: 12,
                        index_buffer: Some(&inputs[1]),
                        first_index: Some(0),
                        transform_buffer: None,
                        transform_buffer_offset: None,
                    }],
                    _ => vec![],
                })
                .collect();
            let entries: Vec<wgpu::BlasBuildEntry> = staged
                .iter()
                .zip(tri_geo)
                .map(|((_, _, blas, sizes, inputs, _), tri)| wgpu::BlasBuildEntry {
                    blas,
                    geometry: match sizes {
                        wgpu::BlasGeometrySizeDescriptors::Triangles { .. } => wgpu::BlasGeometries::TriangleGeometries(tri),
                        wgpu::BlasGeometrySizeDescriptors::AABBs { descriptors } => wgpu::BlasGeometries::AabbGeometries(vec![wgpu::BlasAabbGeometry {
                            size: &descriptors[0],
                            stride: 24,
                            aabb_buffer: &inputs[0],
                            primitive_offset: 0,
                        }]),
                    },
                })
                .collect();
            enc.build_acceleration_structures(entries.iter(), std::iter::empty());
        }
        for (pos, slot, blas, _, inputs, range) in staged {
            self.chunks.insert(pos, ChunkAs { slot, blas, range, _inputs: inputs });
        }
        n
    }
}

/// Faces (absolute cell, face in `Face::ALL` order, block) as unit quads per chunk, each
/// chunk's sorted (the quads `naive` meshes for the same faces).
fn unit_quads(faces: impl IntoIterator<Item = (IVec3, u32, u16)>) -> HashMap<IVec3, Vec<[u32; 2]>> {
    let mut chunks: HashMap<IVec3, Vec<[u32; 2]>> = HashMap::new();
    for (cell, face, block) in faces {
        let l = cell.rem_euclid(IVec3::splat(CHUNK_SIZE));
        let w0 = l.x as u32 | (l.y as u32) << 5 | (l.z as u32) << 10 | face << 25;
        chunks.entry(cell.div_euclid(IVec3::splat(CHUNK_SIZE))).or_default().push([w0, block as u32]);
    }
    for q in chunks.values_mut() {
        q.sort_unstable();
    }
    chunks
}

/// The chunks of `chunks` to build this frame, nearest `near` first, and the rest (`budget` 0:
/// all).
fn budgeted(mut chunks: Vec<IVec3>, budget: usize, near: IVec3) -> (Vec<IVec3>, Vec<IVec3>) {
    if budget > 0 && chunks.len() > budget {
        chunks.sort_unstable_by_key(|p| (*p - near).length_squared());
        let rest = chunks.split_off(budget);
        return (chunks, rest);
    }
    (chunks, vec![])
}

impl Drop for Accel {
    fn drop(&mut self) {
        let _ = self.gpu.device.poll(wgpu::PollType::wait_indefinitely());
        let positions: Vec<IVec3> = self.chunks.keys().copied().collect();
        for p in positions {
            self.drop_chunk(p);
        }
    }
}

/// The root code of ray queries over `geometry`'s acceleration structures (see
/// [`Accel::wgsl`]).
/// `culled`: the instances carry the face directions to keep (`rt_culled`, `rt_keeps`; the
/// slot is `rt_slot` of the custom data).
pub(crate) fn wgsl(geometry: &str, flags: &str, culled: bool) -> String {
    let (geo, _) = mr_components::geometry::rt(geometry).expect("checked");
    format!(
        "@group(0) @binding({b0}) var acc: acceleration_structure;\n\
         @group(0) @binding({b1}) var<storage, read> geo: array<u32>;              // quads or brick lists\n\
         @group(0) @binding({b2}) var<storage, read> chunk_info: array<vec4<u32>>; // per instance slot\n\
         fn rt_flags() -> u32 {{ return {flags}; }}\n\
         const RT_CULLED: bool = {culled};\n\
         fn rt_slot(custom: u32) -> u32 {{ return custom & 0xffffu; }}\n\
         fn rt_keeps(custom: u32, face: u32) -> bool {{ return ((custom >> (16u + face)) & 1u) != 0u; }}\n{geo}",
        b0 = ACCEL_BINDING,
        b1 = ACCEL_BINDING + 1,
        b2 = ACCEL_BINDING + 2,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A face set's unit quads are `naive`'s quads of the same faces: every exposed face of a
    /// chunk, by its cell, face and block, gives the chunk's naive mesh (culled).
    #[test]
    fn unit_quads_are_naives() {
        let mut c = ChunkData::Uniform(BlockId::AIR);
        for x in 0..32 {
            for z in 0..32 {
                for y in 0..(3 + (x * 7 + z * 3) % 5) {
                    c.set(IVec3::new(x, y, z), BlockId(1 + ((x ^ z) % 3) as u16));
                }
            }
        }
        let pos = IVec3::new(-1, 0, 2);
        let mesh = mr_components::geometry::naive::mesh(&c, [None; 6], 0, true);
        let faces = mesh.quads.iter().map(|&q| {
            let q = mr_mesh::Quad::decode(q);
            (pos * CHUNK_SIZE + q.pos, q.face as u32, q.block.0)
        });
        let mut want = mesh.quads.clone();
        want.sort_unstable();
        let got = unit_quads(faces);
        assert_eq!(got.len(), 1);
        assert_eq!(got[&pos], want);
    }
}
