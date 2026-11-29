//! GPU discovery whose face set leaves its region: drawn on another GPU than discovery's (the
//! CPU sampler's drawing, as CPU discovery's set) or by the CPU rasteriser. Discovery runs as
//! a pipeline of its own on its GPU (the discovery node and what only it reads, with a drawer
//! and shading of its own that never run: the sampler's passes need them built), and each
//! frame its list is read back to the host (the frame's commands submitted and waited for: a
//! stall within the frame, the set's transfer; the drawer's side uploads it as it would CPU
//! discovery's).

use std::collections::VecDeque;

use glam::IVec3;
use mr_components::graph::{self, Checked, Device, Node as GraphNode, Role};
use mr_core::*;

use super::traced::ReadBack;
use super::{GpuSampler, Storage, Visibility};
use crate::exec::{self, Executor, Node};

/// GPU discovery's set read back each frame.
pub(crate) struct ReadSet {
    exec: Executor<GpuSampler>,
    read: ReadBack,
    faces: Vec<(IVec3, u32, u16)>,
    /// Discovery's frames completed on its GPU (their stats).
    done: Done,
    /// The last frame's read-back (submission, wait, decoding) and its GPU stats.
    ms: f32,
    last: Option<FrameStats>,
}

#[derive(Default)]
struct Done(VecDeque<FrameStats>);

impl FrameSink for Done {
    fn complete(&mut self, frame: CompletedFrame<'_>) {
        self.0.push_back(frame.stats);
        if self.0.len() > 4 {
            self.0.pop_front();
        }
    }
}

/// Discovery's own graph: GPU discovery node `id` of `g` and what it reads (each on its device
/// in `g`), drawn and shaded (unlit, no rays) on its GPU by nodes that never run.
fn discovery_graph(g: &Checked, id: &str) -> anyhow::Result<Checked> {
    let mut nodes = std::collections::BTreeMap::new();
    let mut stack = vec![id.to_string()];
    while let Some(n) = stack.pop() {
        if nodes.contains_key(&n) {
            continue;
        }
        let mut node = g.node(&n).clone();
        // Hole detection reads the drawer's image: it does not leave the region.
        if n == id {
            anyhow::ensure!(!node.inputs.contains_key("where"), "`{id}`: hole detection beside GPU discovery whose set is read back: not yet");
        }
        node.timing.clear();
        if node.role != Role::World {
            node.device = Some(g.devices[&n]);
        }
        stack.extend(node.inputs.values().cloned());
        nodes.insert(n, node);
    }
    let at = g.devices[id];
    anyhow::ensure!(matches!(at, Device::Gpu(_)), "`{id}` is not on a GPU");
    let mut draw = GraphNode::new(Role::Draw, "raster");
    draw.device = Some(at);
    draw.inputs.insert("faces".into(), id.into());
    let mut shading = GraphNode::new(Role::Shading, "direct");
    shading.device = Some(at);
    shading.inputs.insert("hits".into(), "set-draw".into());
    nodes.insert("set-draw".into(), draw);
    nodes.insert("set-shading".into(), shading);
    let d = graph::Graph { executor: "gpu".into(), nodes };
    d.accept().map_err(|e| anyhow::anyhow!("GPU discovery `{id}` as a pipeline of its own: {e}"))?;
    let ck = d.check().map_err(anyhow::Error::msg)?;
    anyhow::ensure!(ck.region.is_some_and(|r| r.id == graph::RegionId::GpuSampler), "GPU discovery `{id}`: not the GPU sampler's shape");
    Ok(ck)
}

impl ReadSet {
    /// GPU discovery node `id` of `g`, its set read back each frame.
    pub(crate) fn new(p: &InitParams, devices: &Devices, waker: Waker, g: &Checked, id: &str) -> anyhow::Result<Self> {
        let d = discovery_graph(g, id)?;
        let slot = crate::home_slot(&d);
        // Discovery's passes only: the drawer and shading are built, never run.
        let passes = exec::passes(&d, slot, |role, _| -> Option<Box<dyn Node<GpuSampler>>> {
            Some(match role {
                Role::Storage => Box::new(Storage),
                Role::Visibility => Box::new(Visibility),
                _ => return None,
            })
        })?;
        let (core, region, far) = GpuSampler::new(p, devices, waker, &d)?;
        anyhow::ensure!(far.is_none(), "GPU discovery's own pipeline is one GPU's");
        tracing::info!("GPU discovery `{id}` on gpu{slot}, its set read back each frame");
        Ok(Self { exec: Executor::new(core, region, passes, false), read: ReadBack::default(), faces: Vec::new(), done: Done::default(), ms: 0.0, last: None })
    }

    /// Discovery for `req`'s camera and the set it found, read back.
    pub(crate) fn discover(&mut self, req: &FrameRequest) -> anyhow::Result<&[(IVec3, u32, u16)]> {
        let req = FrameRequest { readback: false, ..req.clone() };
        let start = std::time::Instant::now();
        let (mut enc, ticket, stats) = self.exec.encode(&req, &mut self.done)?;
        let (core, region) = self.exec.parts();
        if !region.now.redraw {
            self.faces = region.read_list(core, &mut enc, &mut self.read);
        }
        self.exec.submit(enc, ticket, &req, stats, &mut self.done)?;
        self.ms = start.elapsed().as_secs_f32() * 1e3;
        if let Some(s) = self.done.0.pop_back() {
            self.done.0.clear();
            self.last = Some(s);
        }
        Ok(&self.faces)
    }

    /// Its counters (the read-back's time, the set's size, discovery's GPU time) and its GPU's
    /// stages (a few frames late).
    pub(crate) fn report(&self) -> (Vec<(String, f64)>, Vec<StageTime>) {
        let mut c = vec![("set_readback_ms".into(), self.ms as f64), ("set_faces".into(), self.faces.len() as f64)];
        let last = self.last.as_ref();
        if let Some(ms) = last.and_then(|s| s.gpu_ms) {
            c.push(("set_gpu_ms".into(), ms as f64));
        }
        c.extend(last.into_iter().flat_map(|s| s.counters.iter().filter(|(k, _)| k.starts_with("faces") || k.starts_with("rays")).map(|(k, v)| (format!("set_{k}"), *v))));
        (c, last.map(|s| s.stages.clone()).unwrap_or_default())
    }

    pub(crate) fn update(&mut self, updates: Vec<WorldUpdate>) -> anyhow::Result<()> {
        self.exec.update(updates)
    }

    /// A knob of discovery's (its node's or region's); `None` if not one.
    pub(crate) fn offer(&mut self, name: &str, value: &ParamValue) -> Option<anyhow::Result<()>> {
        self.exec.offer(name, value)
    }

    pub(crate) fn resize(&mut self, width: u32, height: u32) -> anyhow::Result<()> {
        self.exec.resize(width, height)
    }

    pub(crate) fn memory(&self) -> MemoryReport {
        self.exec.memory()
    }
}

/// The CPU rasteriser's side reads it as a face set made elsewhere.
impl mr_exec_cpu::FaceSource for ReadSet {
    fn faces(&mut self, req: &FrameRequest) -> anyhow::Result<&[(IVec3, u32, u16)]> {
        self.discover(req)
    }
    fn report(&self) -> (Vec<(String, f64)>, Vec<StageTime>) {
        ReadSet::report(self)
    }
    fn update(&mut self, updates: Vec<WorldUpdate>) -> anyhow::Result<()> {
        ReadSet::update(self, updates)
    }
    fn set_param(&mut self, name: &str, value: &ParamValue) -> Option<anyhow::Result<()>> {
        self.offer(name, value)
    }
    fn resize(&mut self, width: u32, height: u32) -> anyhow::Result<()> {
        ReadSet::resize(self, width, height)
    }
    fn memory(&self) -> u64 {
        self.memory().gpu_bytes
    }
}
