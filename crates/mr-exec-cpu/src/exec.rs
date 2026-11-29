//! The generic CPU executor: one executor for any graph, walking the graph's schedule
//! (`graph::Schedule`) pass by pass. It names no component: each pass is a [`Node`], an
//! implementation built for the graph by the lane modules, and every edge's value is a
//! resource the executor owns, one per producing pass (its output; any number of consumers
//! read it). Dispatch is per pass (a few virtual calls and downcasts per frame); all
//! per-ray and per-pixel work happens inside a node, monomorphised as before.
//!
//! The post node's diagnostic view (`view`) is the executor's: while one is chosen it keeps
//! one value per pixel, which the node writing that quantity fills as it runs (and still
//! shades), and after the passes maps it through the shared colour ramp into the image.

use std::any::Any;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use std::collections::HashMap;

use mr_components::graph::Checked;
use mr_reference::{Pool, World};
use mr_components::visibility::record::Record;
use mr_core::gate::{GateChain, Get, Wire, WireError};
use mr_core::*;

use crate::Pixel;

/// An edge's value: a node's output, owned by the executor.
pub(crate) type Res = Box<dyn Any + Send + Sync>;

/// What every pass of a frame shares.
pub(crate) struct Cx<'a> {
    pub pool: &'a Pool,
    pub world: &'a World,
    pub req: &'a FrameRequest,
    pub width: u32,
    pub height: u32,
    /// The post's view: the quantity's name and the per-pixel values its writer fills
    /// (row-major; a `u32` count or an `f32`'s bits).
    pub view: Option<(&'a str, &'a [AtomicU32])>,
}

/// What a pass reports for the frame (merged into its [`FrameStats`]).
#[derive(Default)]
pub(crate) struct Report {
    pub stages: Vec<StageTime>,
    pub counters: Vec<(String, f64)>,
    pub legend: Option<Legend>,
    pub gates: Vec<mr_core::gate::GateReport>,
}

/// A node's implementation on the CPU: one pass of the schedule (fused nodes are compiled
/// into it).
pub(crate) trait Node: Send {
    /// Its output resource, for a `width` x `height` image (once, at creation).
    fn output(&mut self, width: u32, height: u32) -> Res;
    /// Applies the world changes it receives (the world applied its own) to its output.
    fn update(&mut self, _out: &mut Res, _updates: &[WorldUpdate]) -> anyhow::Result<()> {
        Ok(())
    }
    /// Does its work for this frame: reads `ins` (its producers' outputs, in the order it
    /// was built with), writes `out`.
    fn run(&mut self, cx: &Cx, ins: &[&Res], out: &mut Res, report: &mut Report);
    /// Its knobs; `None` if `name` is not one.
    fn set_param(&mut self, _out: &mut Res, _name: &str, _value: &ParamValue) -> Option<anyhow::Result<()>> {
        None
    }
    /// A node to replace while running (an edit to the graph); `None` if it is not this node.
    fn switch(&mut self, _out: &mut Res, _s: &mr_components::graph::Switch) -> Option<anyhow::Result<()>> {
        None
    }
    /// After a resize: resizes `out` if its size follows the image's.
    fn resize(&mut self, _out: &mut Res, _width: u32, _height: u32) {}
    /// CPU bytes it keeps beyond its output, and in it.
    fn memory(&self, _out: &Res) -> u64 {
        0
    }
    /// The per-pixel quantities it can write for the post's view (as it is now).
    fn quantities(&self) -> &'static [Quantity] {
        &[]
    }
    /// A pass carrying its output through the gates `chain` (its serialized form's), if its
    /// output has one; `late`: its reader reads it a frame late (an edge timed `prev`; the
    /// chain may be empty, then the pass holds a copy of last frame's value).
    fn gate(&self, _chain: GateChain, _late: bool, _width: u32, _height: u32) -> Option<Box<dyn Node>> {
        None
    }
    /// Whether its output is seen from its frame's camera (hits, screen triangles), so a
    /// reader of it a frame late runs with last frame's camera; not so the meshes of the world.
    fn viewed(&self) -> bool {
        true
    }
    /// The camera of the frame whose value it now outputs, when that is not this frame's (a
    /// gate's: what arrived was cast earlier). The passes reading it, directly or through
    /// others, run with that camera.
    fn shown_camera(&self) -> Option<Camera> {
        None
    }
}

/// An edge resource's serialized form, for gates inside the pipeline.
pub(crate) trait Crossing: Send + Sync + 'static + Sized {
    /// Whether the value is seen from its frame's camera (hits, screen triangles): then the
    /// passes after its gate run with the camera of the frame it was made in. A value that
    /// is not (the meshes of the world) leaves them this frame's camera.
    const VIEWED: bool = true;
    /// What is sent of the producer's output (a copy; state only the producer keeps, such
    /// as the chunks a geometry remeshes from, left out).
    fn sent(&self) -> Self;
    fn encode(&self, out: &mut Vec<u8>);
    fn decode(bytes: &[u8]) -> Result<Self, WireError>;
    /// What the reader reads before anything has arrived (no hit anywhere, say).
    fn blank(width: u32, height: u32) -> Self;
    /// Whether a value that arrived fits a `width` x `height` frame (one sent before a
    /// resize does not: it is dropped).
    fn fits(&self, width: u32, height: u32) -> bool;
}

/// Hit records on the wire: a count, then each record's 8 bytes.
pub(crate) fn encode_records(records: &[Record], out: &mut Vec<u8>) {
    out.reserve(4 + records.len() * 8);
    out.extend_from_slice(&(records.len() as u32).to_le_bytes());
    records.iter().for_each(|r| out.extend_from_slice(&r.0.to_le_bytes()));
}

/// What [`encode_records`] wrote.
pub(crate) fn decode_records(g: &mut Get) -> Result<Vec<Record>, WireError> {
    let n = g.count(8)?;
    Ok(g.take(n * 8)?.as_chunks::<8>().0.iter().map(|b| Record(u64::from_le_bytes(*b))).collect())
}

/// Hit records alone (the column marcher's).
impl Crossing for Vec<Record> {
    fn sent(&self) -> Self {
        self.clone()
    }
    fn encode(&self, out: &mut Vec<u8>) {
        encode_records(self, out)
    }
    fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        let mut g = Get(bytes);
        let r = decode_records(&mut g)?;
        g.end()?;
        Ok(r)
    }
    fn blank(width: u32, height: u32) -> Self {
        vec![Record::SKY; (width * height) as usize]
    }
    fn fits(&self, width: u32, height: u32) -> bool {
        self.len() == (width * height) as usize
    }
}

/// A [`Crossing`] as gates take it: the frame id it was made in, then its form.
#[derive(Clone)]
struct OnWire<T> {
    frame_id: u64,
    value: T,
}

impl<T: Crossing> Wire for OnWire<T> {
    fn encode(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.frame_id.to_le_bytes());
        self.value.encode(out)
    }
    fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        let mut g = Get(bytes);
        let frame_id = g.u64()?;
        Ok(OnWire { frame_id, value: T::decode(g.0)? })
    }
}

/// The gates on an edge inside the pipeline: each frame its producer's output is serialized
/// through them (sent at the frame's time); its reader reads the last value that arrived
/// (the blank one before any has), and the passes after it run with the camera of the frame
/// it was made in (looked up by frame id; this frame's when the id was lost or before any
/// arrived), as the GPU's gated shading does.
pub(crate) struct GatePass<T> {
    chain: GateChain,
    width: u32,
    height: u32,
    /// The cameras of the frames sent and not yet arrived or passed, oldest first.
    cameras: std::collections::VecDeque<(u64, Camera)>,
    /// The camera of the value it outputs (`None`: none arrived since the start or a resize).
    shown: Option<Camera>,
    /// Its reader reads it a frame late (`prev`): what arrived this frame waits here, with
    /// its camera, and is output the next.
    late: bool,
    pending: Option<(T, Option<Camera>)>,
}

impl<T: Crossing> GatePass<T> {
    pub fn boxed(chain: GateChain, late: bool, width: u32, height: u32) -> Box<dyn Node> {
        Box::new(Self { chain, width, height, cameras: Default::default(), shown: None, late, pending: None })
    }
}

impl<T: Crossing> Node for GatePass<T> {
    fn output(&mut self, width: u32, height: u32) -> Res {
        (self.width, self.height) = (width, height);
        Box::new(T::blank(width, height))
    }
    fn run(&mut self, cx: &Cx, ins: &[&Res], out: &mut Res, report: &mut Report) {
        let start = std::time::Instant::now();
        if let Some((v, camera)) = self.pending.take() {
            *out.downcast_mut::<T>().expect("the gated edge's value") = v;
            self.shown = camera;
        }
        let value = ins[0].downcast_ref::<T>().expect("the gated edge's value").sent();
        self.cameras.push_back((cx.req.frame_id, cx.req.camera));
        let got = self.chain.gates.pass(cx.req.time, Some(OnWire { frame_id: cx.req.frame_id, value }));
        if let Some(v) = got.into_iter().rev().find(|v| v.value.fits(self.width, self.height)) {
            // The frames before it are passed: their values can only arrive late now.
            let camera = match self.cameras.iter().position(|(id, _)| *id == v.frame_id) {
                Some(i) => self.cameras.drain(..=i).next_back().expect("found").1,
                None => cx.req.camera,
            };
            let camera = T::VIEWED.then_some(camera);
            if self.late {
                self.pending = Some((v.value, camera));
            } else {
                *out.downcast_mut::<T>().expect("the gated edge's value") = v.value;
                self.shown = camera;
            }
        }
        // No more cameras kept than messages could still arrive (each is at least a packet).
        let in_flight: usize = self.chain.gates.0.iter().map(|g| g.in_flight()).sum();
        let drop = self.cameras.len().saturating_sub(in_flight);
        self.cameras.drain(..drop);
        let nodes: Vec<String> = self.chain.nodes.iter().map(|(id, _)| id.clone()).collect();
        let stage = if nodes.is_empty() { "hold" } else { "gate" };
        report.stages.push(StageTime::cpu(stage, &nodes, start.elapsed().as_secs_f32() * 1e3));
        report.gates.extend(self.chain.reports());
    }
    fn resize(&mut self, out: &mut Res, width: u32, height: u32) {
        (self.width, self.height) = (width, height);
        *out = Box::new(T::blank(width, height));
        self.shown = None;
        self.pending = None;
    }
    fn shown_camera(&self) -> Option<Camera> {
        self.shown
    }
}

/// Puts a gate pass on every gated edge inside the pipeline (the world's side and the frame
/// are the worker's: `EdgeGates::in_worker`): after the producing pass, its reader reading the gate's output.
pub(crate) fn gate_edges(g: &Checked, width: u32, height: u32, passes: &mut Vec<Pass>, index: &mut HashMap<String, usize>) -> anyhow::Result<()> {
    for e in g.gates.iter().filter(|e| !e.in_worker()) {
        let at = format!("`{}` on `{}`", e.gates[0].0, e.edge());
        let (Some(&p), Some(&r)) = (index.get(&e.source), index.get(&e.reader)) else {
            anyhow::bail!("{at}: `{}` and `{}` run as one pass here, nothing crosses between them", e.source, e.reader);
        };
        let node = passes[p].node.gate(GateChain::new(&e.edge(), &e.gates), false, width, height).ok_or_else(|| anyhow::anyhow!("{at}: `{}` gives its output no serialized form yet", e.source))?;
        for pass in passes.iter_mut() {
            pass.ins.iter_mut().filter(|j| **j > p).for_each(|j| *j += 1);
        }
        index.values_mut().filter(|j| **j > p).for_each(|j| *j += 1);
        passes.insert(p + 1, Pass { node, ins: vec![p], late: false });
        let reader = &mut passes[r + 1];
        anyhow::ensure!(reader.ins.contains(&p), "{at}: `{}` does not read `{}` as a pass", e.reader, e.source);
        reader.ins.iter_mut().filter(|j| **j == p).for_each(|j| *j = p + 1);
    }
    Ok(())
}

/// A placeholder among a pass's inputs for an edge timed `prev` ([`reads`]): this plus the
/// producer's position among the graph's nodes; [`late_edges`] resolves it.
const LATE: usize = 1 << 40;

/// Resolves the inputs timed `prev` (run before [`gate_edges`]): a hold pass on each such
/// edge keeps a copy of the producer's value of the last frame (its serialized form's
/// `sent`, through no gates; a blank one before the first frame and after a resize, when
/// the producer's output does not fit the frame), and the reader reads the hold. Behind a
/// reader that runs before its producer, the hold runs just before the reader and copies
/// the producer's output as it stands, last frame's (read with that frame's camera:
/// [`Executor`]); behind one that runs after it, the hold runs just after the producer and
/// outputs what it took a frame later. An input from a node that is no pass (the world's
/// changes, through the client) marks the reader `late`: the changes reach it a frame late.
pub(crate) fn late_edges(g: &Checked, width: u32, height: u32, passes: &mut Vec<Pass>, index: &mut HashMap<String, usize>) -> anyhow::Result<()> {
    // Inserts `pass` at `at`, every index at or after it moved on.
    fn insert(passes: &mut Vec<Pass>, index: &mut HashMap<String, usize>, at: usize, pass: Pass) {
        for p in passes.iter_mut() {
            p.ins.iter_mut().filter(|k| **k >= at && **k < LATE).for_each(|k| *k += 1);
        }
        index.values_mut().filter(|k| **k >= at).for_each(|k| *k += 1);
        passes.insert(at, pass);
    }
    let ids: Vec<String> = g.graph.nodes.keys().cloned().collect();
    let mut i = 0;
    while i < passes.len() {
        let mut j = 0;
        while j < passes[i].ins.len() {
            let x = passes[i].ins[j];
            if x < LATE {
                j += 1;
                continue;
            }
            let from = &ids[x - LATE];
            let Some(p) = index.get(from).copied() else {
                passes[i].ins.remove(j);
                passes[i].late = true;
                continue;
            };
            let before = p > i;
            let node = passes[p].node.gate(GateChain::new(&format!("{from} (prev)"), &[]), !before, width, height).ok_or_else(|| anyhow::anyhow!("`{from}` is read a frame late, and its output has no copy to keep yet"))?;
            if before {
                // The producer moves on by one, the reader too.
                insert(passes, index, i, Pass { node, ins: vec![p + 1], late: false });
                i += 1;
                passes[i].ins[j] = i - 1;
            } else {
                insert(passes, index, p + 1, Pass { node, ins: vec![p], late: false });
                i += 1;
                passes[i].ins[j] = p + 1;
            }
            j += 1;
        }
        i += 1;
    }
    Ok(())
}

/// One pass: its node and the passes whose outputs it reads (an earlier pass: this frame's
/// output; a later one: last frame's, an edge timed `prev`); `late`: the world's changes
/// reach it a frame late.
pub(crate) struct Pass {
    pub node: Box<dyn Node>,
    pub ins: Vec<usize>,
    pub late: bool,
}

impl Pass {
    pub fn new(node: Box<dyn Node>, ins: Vec<usize>) -> Self {
        Self { node, ins, late: false }
    }
}

/// The view's knobs among the options (where the post node's knobs come over them).
#[derive(serde::Deserialize)]
#[serde(default)]
struct ViewOptions {
    view: String,
    view_max: u32,
}

impl Default for ViewOptions {
    fn default() -> Self {
        Self { view: "image".into(), view_max: 256 }
    }
}

/// The executor: the passes in frame order; one's output is the image (`Vec<P>`), the last
/// one's unless a pass reads it a frame late.
pub(crate) struct Executor<P> {
    pool: Pool,
    world: World,
    width: u32,
    height: u32,
    passes: Vec<Pass>,
    outs: Vec<Res>,
    /// The pass whose output is the image.
    image: usize,
    /// The pipeline graph it runs (the host's, then with the edits taken while running).
    graph: mr_components::graph::Graph,
    /// The knob values a compiled pipeline baked in ([`crate::Spec::KNOBS`]).
    baked: mr_core::baked::Knobs,
    /// Compiled for this machine ([`crate::Spec::NATIVE`]).
    native: bool,
    /// The post's view (`image`: none), its scale's top and, while one is chosen, the
    /// per-pixel values.
    view: String,
    view_max: u32,
    values: Vec<AtomicU32>,
    /// Each pass's camera in the last frame (what a reader of its output a frame late runs
    /// with); empty before the first frame.
    last_cameras: Vec<Camera>,
    /// The world's changes for the passes reading them a frame late: those that arrived
    /// for this frame, and those that arrived for the last (applied at this frame's start).
    arriving: Vec<WorldUpdate>,
    held: Vec<WorldUpdate>,
    _px: std::marker::PhantomData<P>,
}

impl<P: Pixel> Executor<P> {
    pub fn new(p: &InitParams, threads: usize, world: World, passes: Vec<Pass>) -> anyhow::Result<Self> {
        Self::of(p, &mr_components::graph::of_init("cpu", p)?, threads, world, passes)
    }

    /// The executor of graph `g`'s `passes` (or of a part of a graph the GPU executor runs:
    /// its host side).
    pub fn of(p: &InitParams, g: &Checked, threads: usize, world: World, mut passes: Vec<Pass>) -> anyhow::Result<Self> {
        anyhow::ensure!(passes.iter().enumerate().all(|(i, s)| s.ins.iter().all(|&j| j != i && j < passes.len())), "a pass reads itself or no pass");
        let outs: Vec<Res> = passes.iter_mut().map(|s| s.node.output(p.width, p.height)).collect();
        let image = outs.iter().rposition(|o| o.is::<Vec<P>>()).unwrap_or(outs.len().saturating_sub(1));
        let o: ViewOptions = p.options()?;
        let (view, view_max) = mr_components::post::view_chosen(g, &o.view, o.view_max);
        let mut e = Self { graph: g.graph.clone(), pool: Pool::new(p.devices.cpu_threads(threads))?, world, width: p.width, height: p.height, passes, outs, image, baked: &[], native: false, view: String::new(), view_max, values: vec![], last_cameras: vec![], arriving: vec![], held: vec![], _px: std::marker::PhantomData };
        e.set_view(&view)?;
        Ok(e)
    }

    /// Every pass's quantities.
    fn quantities(&self) -> Vec<Quantity> {
        self.passes.iter().flat_map(|p| p.node.quantities()).copied().collect()
    }

    /// The view `name` (`image`: none), if a pass writes it.
    fn set_view(&mut self, name: &str) -> anyhow::Result<()> {
        let viewed = mr_components::post::view_quantity(name, &self.quantities())?.is_some();
        self.view = name.to_string();
        self.values = if viewed { (0..self.width * self.height).map(|_| AtomicU32::new(0)).collect() } else { vec![] };
        Ok(())
    }

    /// Maps the view's values into the image; its legend (`None`: no view).
    fn show(&mut self) -> Option<Legend> {
        let q = mr_components::post::view_quantity(&self.view, &self.quantities()).ok()??;
        let legend = q.legend(self.view_max as f64);
        let image = self.outs.get_mut(self.image)?.downcast_mut::<Vec<P>>()?;
        let pool = &self.pool;
        let values = &self.values;
        pool.install(|| {
            use rayon::prelude::*;
            image.par_iter_mut().zip(values.par_iter()).for_each(|(px, v)| {
                let v = v.load(Relaxed);
                let [r, g, b] = legend.color(if q.float { f32::from_bits(v) as f64 } else { v as f64 });
                *px = P::from_rgba8([r, g, b, 255]);
            });
        });
        Some(legend)
    }

    /// A compiled pipeline's: refuses its `baked` knobs, says when it is `native`.
    pub fn baked(self, baked: mr_core::baked::Knobs, native: bool) -> Self {
        Self { baked, native, ..self }
    }

    /// Runs every pass for `req`: the frame's stats and the camera the last pass's output
    /// was made with when not this frame's.
    pub fn frame(&mut self, req: &FrameRequest) -> anyhow::Result<(FrameStats, Option<Camera>)> {
        // The changes that arrived for the last frame reach the passes reading them late.
        if !self.held.is_empty() || !self.arriving.is_empty() {
            let held = std::mem::replace(&mut self.held, std::mem::take(&mut self.arriving));
            for (s, out) in self.passes.iter_mut().zip(&mut self.outs).filter(|(s, _)| s.late) {
                s.node.update(out, &held)?;
            }
        }
        self.world.prepare();
        let start = std::time::Instant::now();
        let mut report = Report::default();
        let (passes, outs, last) = (&mut self.passes, &mut self.outs, &self.last_cameras);
        let views: Vec<bool> = passes.iter().map(|p| p.node.viewed()).collect();
        let view = (!self.values.is_empty()).then_some((self.view.as_str(), self.values.as_slice()));
        let cx = Cx { pool: &self.pool, world: &self.world, req, width: self.width, height: self.height, view };
        let cameras = self.pool.install(|| {
            // Per pass, the camera its output was made with when not this frame's (behind a
            // gate, or read a frame late).
            let mut cameras: Vec<Option<Camera>> = Vec::with_capacity(passes.len());
            for (i, pass) in passes.iter_mut().enumerate() {
                // Earlier passes' outputs are this frame's, later ones' last frame's.
                let (done, rest) = outs.split_at_mut(i);
                let (out, after) = rest.split_first_mut().expect("a pass's output");
                let ins: Vec<&Res> = pass.ins.iter().map(|&j| if j < i { &done[j] } else { &after[j - i - 1] }).collect();
                let camera = pass.ins.iter().find_map(|&j| if j < i { cameras[j] } else { last.get(j).copied().filter(|_| views[j]) });
                match camera {
                    Some(camera) => {
                        let req = FrameRequest { camera, ..req.clone() };
                        pass.node.run(&Cx { req: &req, ..cx }, &ins, out, &mut report);
                    }
                    None => pass.node.run(&cx, &ins, out, &mut report),
                }
                cameras.push(pass.node.shown_camera().or(camera));
            }
            cameras
        });
        let shown = cameras.last().copied().flatten();
        if passes_read_late(&self.passes) {
            self.last_cameras = cameras.into_iter().map(|c| c.unwrap_or(req.camera)).collect();
        }
        if let Some(legend) = self.show() {
            report.legend = Some(legend);
        }
        if self.native {
            // A pipeline compiled for this machine (observations tell it from the generic build).
            report.counters.push(("compiled_native".into(), 1.0));
        }
        let stats = FrameStats { cpu_ms: start.elapsed().as_secs_f32() * 1e3, gpu_ms: None, counters: report.counters, legend: report.legend, stages: report.stages, gates: report.gates };
        Ok((stats, shown))
    }

    /// The last output of type `T` (a hold pass may run after the pass making it).
    pub fn output<T: 'static>(&self) -> Option<&T> {
        self.outs.iter().rev().find_map(|o| o.downcast_ref::<T>())
    }

    fn image(&self) -> &[P] {
        self.outs.get(self.image).and_then(|o| o.downcast_ref::<Vec<P>>()).map_or(&[], |v| v.as_slice())
    }
}

impl<P: Pixel> Renderer for Executor<P> {
    fn update(&mut self, updates: Vec<WorldUpdate>) -> anyhow::Result<()> {
        let rest = self.world.apply(updates);
        for (s, out) in self.passes.iter_mut().zip(&mut self.outs).filter(|(s, _)| !s.late) {
            s.node.update(out, &rest)?;
        }
        if self.passes.iter().any(|s| s.late) {
            self.arriving.extend(rest);
        }
        Ok(())
    }

    fn render(&mut self, req: &FrameRequest, sink: &mut dyn FrameSink) -> anyhow::Result<()> {
        let (stats, _) = self.frame(req)?;
        sink.complete(CompletedFrame { frame_id: req.frame_id, stats, pixels: Some(bytemuck::cast_slice(self.image())) });
        Ok(())
    }


    fn edit(&mut self, edits: &str) -> anyhow::Result<()> {
        let (g, switches) = mr_components::graph::live(&self.graph, edits)?;
        for s in &switches {
            let mut nodes = self.passes.iter_mut().zip(&mut self.outs);
            nodes.find_map(|(p, out)| p.node.switch(out, s)).unwrap_or_else(|| anyhow::bail!("{} node `{}` cannot change while running", s.role.name(), s.node))?;
        }
        self.graph = g.graph;
        Ok(())
    }

    fn set_param(&mut self, name: &str, value: &ParamValue) -> anyhow::Result<()> {
        mr_core::baked::refuse(self.baked, name, &value.to_json())?;
        // The post's view.
        match name {
            "view" => return self.set_view(value.as_str().unwrap_or("")),
            "view_max" => {
                self.view_max = value.as_i64().unwrap_or(256).clamp(1, 16384) as u32;
                return Ok(());
            }
            _ => {}
        }
        for (s, out) in self.passes.iter_mut().zip(&mut self.outs) {
            if let Some(r) = s.node.set_param(out, name, value) {
                return r;
            }
        }
        match name {
            "shadows" => {
                self.world.shadows = mr_reference::parse_shadows(value)?;
                Ok(())
            }
            "threads" => {
                let n = value.as_i64().unwrap_or(0) as usize;
                if n != self.pool.threads {
                    self.pool = Pool::new(n)?;
                }
                Ok(())
            }
            _ => anyhow::bail!("unknown parameter `{name}`"),
        }
    }

    fn flush(&mut self, _: &mut dyn FrameSink) -> anyhow::Result<()> {
        Ok(())
    }

    fn resize(&mut self, width: u32, height: u32) -> anyhow::Result<()> {
        (self.width, self.height) = (width, height);
        if !self.values.is_empty() {
            self.values = (0..width * height).map(|_| AtomicU32::new(0)).collect();
        }
        for (s, out) in self.passes.iter_mut().zip(&mut self.outs) {
            s.node.resize(out, width, height);
        }
        // Outputs made before the resize are gone: nothing is read a frame late from them.
        self.last_cameras.clear();
        Ok(())
    }

    fn memory(&self) -> MemoryReport {
        let cpu_bytes = self.passes.iter().zip(&self.outs).map(|(s, o)| s.node.memory(o)).sum::<u64>() + std::mem::size_of_val(self.image()) as u64 + self.values.len() as u64 * 4;
        MemoryReport { cpu_bytes, gpu_bytes: 0, gpu_device_bytes: 0 }
    }
}

/// Whether the shading runs in a pass of its own (`placement = deferred`): as its knob says,
/// and always when it reads its hits a frame late (fused into the pass making them, it
/// could only read this frame's).
pub(crate) fn deferred(g: &Checked, placement: &str) -> anyhow::Result<bool> {
    Ok(mr_components::parse_placement(placement)? || g.node(g.shading()).when("hits") == mr_components::graph::When::Prev)
}

/// Whether a pass reads a later pass's output (last frame's).
fn passes_read_late(passes: &[Pass]) -> bool {
    passes.iter().enumerate().any(|(i, p)| p.ins.iter().any(|&j| j > i))
}

/// The image resource of a `width` x `height` frame.
pub(crate) fn image<P: Pixel>(width: u32, height: u32) -> Res {
    Box::new(vec![P::zeroed(); (width * height) as usize])
}

/// The passes node `id`'s inputs reach, in port order: a pass directly, through fused
/// nodes (kernels) the passes they read.
pub(crate) fn reads(g: &Checked, id: &str, index: &HashMap<String, usize>, out: &mut Vec<usize>) {
    let n = g.node(id);
    for (port, from) in &n.inputs {
        if n.when(port) == mr_components::graph::When::Prev {
            // Resolved once every pass exists (`late_edges`).
            let k = LATE + g.graph.nodes.keys().position(|x| x == from).expect("a node");
            if !out.contains(&k) {
                out.push(k);
            }
            continue;
        }
        match index.get(from) {
            Some(&i) if !out.contains(&i) => out.push(i),
            Some(_) => {}
            None if g.graph.nodes.contains_key(from) => reads(g, from, index, out),
            None => {}
        }
    }
}
