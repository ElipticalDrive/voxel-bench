//! The compiler without fusion: checks a graph against what its parts declare, orders every
//! node's functions from the facts they state, places them on their kernels' devices, and runs
//! them with every output stored.
//!
//! The order is the general rule: a function runs after the writers of what it reads (the
//! producers of its inputs; within a node, the functions writing the state it reads). A cycle
//! of such dependencies, which no timing breaks yet, makes the graph invalid.
//!
//! Placement: a node's functions run on its kernel's device, in the API that device runs
//! (`scalar` Rust on the CPU, `wgsl` on the GPU). An open function runs where its caller does,
//! compiled into it, so its provider needs code for the caller's API; its state reaches the
//! caller's device through the node's own words ([`crate::DynNode::gpu_words`]). A stored value
//! read on another device than it was written on crosses through its type's stored form.
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::{
    Component, DynNode, Io, Knobs, Library, Screen, Value,
    gpu::{self, Gpu, Pipeline},
    graph::{End, Graph},
    image::Image,
    model::{Access, Domain, Need, Out, Read, Write},
};

/// Why a graph cannot run, attached to the node or edge at fault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invalid {
    pub at: String,
    pub reason: String,
}

impl std::fmt::Display for Invalid {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}: {}", self.at, self.reason)
    }
}

/// The devices a kernel can be pinned to, and the API each runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Device {
    Cpu,
    Gpu,
}

impl Device {
    fn api(self) -> &'static str {
        match self {
            Device::Cpu => "scalar",
            Device::Gpu => "wgsl",
        }
    }
    fn name(self) -> &'static str {
        match self {
            Device::Cpu => "the CPU",
            Device::Gpu => "the GPU",
        }
    }
}

struct Node {
    id: String,
    decl: Component,
    knobs: Knobs,
    device: Device,
    dynamic: Box<dyn DynNode>,
    /// Per input, the slot of the output bound to it, if any.
    bound: Vec<Option<usize>>,
    /// Per output, its slot.
    slots: Vec<usize>,
}

/// Shows a value as an image.
type Show = fn(&Value) -> Image;

/// What a slot holds this frame: the value on the CPU, its stored form on the GPU (with its
/// number of elements), or both.
#[derive(Default)]
struct Slot {
    cpu: Option<Value>,
    gpu: Option<(wgpu::Buffer, usize)>,
}

/// What one binding of a GPU function is bound to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Bind {
    Screen,
    /// A node's `$bind.K`.
    State(usize, usize),
    Input(usize),
    Output(usize),
    /// The items an emitting function writes into a slot, and their counter.
    Emit(usize),
    Count(usize),
}

struct GpuFn {
    pipeline: Pipeline,
    binds: Vec<Bind>,
}

/// A node's bindings on the GPU and the version of its words they hold. Where the node's
/// state-writing functions run on the GPU, the buffers are its state: uploaded once, then
/// replaced only when it grows.
#[derive(Default)]
struct GpuState {
    version: Option<u64>,
    owned: bool,
    /// Each binding's buffer and length in words.
    buffers: Vec<(wgpu::Buffer, usize)>,
}

/// A graph ready to run: nodes made, functions ordered and placed, a slot for every output.
pub struct Program {
    nodes: Vec<Node>,
    /// (node, function) in the order they run each frame.
    schedule: Vec<(usize, usize)>,
    /// Open functions whose callable value someone on the CPU reads; the others are only
    /// compiled into GPU callers.
    host_open: HashSet<(usize, usize)>,
    slots: Vec<Slot>,
    /// Per slot, its port (for its stored form).
    ports: Vec<crate::Port>,
    /// The system's outputs: name, slot, how to show it.
    outputs: Vec<(String, usize, Show)>,
    gpu: Option<Arc<Gpu>>,
    gpu_fns: HashMap<(usize, usize), GpuFn>,
    gpu_states: Vec<GpuState>,
    /// Per slot written by emission on the GPU, the room its buffer is given (in items):
    /// what the last call emitted, grown by readback when a call emits more.
    emit_room: HashMap<usize, usize>,
}

fn invalid(at: impl ToString, reason: impl ToString) -> Invalid {
    Invalid {
        at: at.to_string(),
        reason: reason.to_string(),
    }
}

impl Program {
    /// Checks `graph` and prepares it to run. Every problem found is returned, each on the node
    /// or edge at fault.
    pub fn compile(graph: &Graph, lib: &Library) -> Result<Program, Vec<Invalid>> {
        let mut errors = vec![];
        let mut kernels = HashMap::from([("cpu".to_string(), Device::Cpu)]);
        for (name, kind) in &graph.kernels {
            let device = match kind.as_str() {
                "cpu" => Device::Cpu,
                "gpu" => Device::Gpu,
                _ => {
                    errors.push(invalid(
                        name,
                        format!("no kind of kernel `{kind}` (there are: cpu, gpu)"),
                    ));
                    continue;
                }
            };
            if kernels.insert(name.clone(), device).is_some() {
                errors.push(invalid(name, "a second kernel with this name"));
            }
        }
        let mut nodes: Vec<Node> = vec![];
        let mut slot_count = 0;
        for spec in &graph.nodes {
            if nodes.iter().any(|n| n.id == spec.id) {
                errors.push(invalid(&spec.id, "a second node with this id"));
                continue;
            }
            let Some(decl) = lib.component(&spec.component) else {
                errors.push(invalid(
                    &spec.id,
                    format!("no component `{}` in the library", spec.component),
                ));
                continue;
            };
            if let Err(e) = check_declaration(&decl) {
                errors.push(invalid(
                    &spec.id,
                    format!(
                        "component `{}` declares itself wrongly: {e}",
                        spec.component
                    ),
                ));
                continue;
            }
            let kernel = spec.kernel.as_deref().unwrap_or("cpu");
            let Some(&device) = kernels.get(kernel) else {
                errors.push(invalid(&spec.id, format!("no kernel `{kernel}`")));
                continue;
            };
            let mut knobs = Knobs {
                values: decl.knobs.iter().map(|k| (k.name, k.default)).collect(),
            };
            for (name, value) in &spec.knobs {
                match knobs.values.iter_mut().find(|(n, _)| n == name) {
                    Some(k) => k.1 = *value,
                    None => errors.push(invalid(
                        &spec.id,
                        format!("`{}` has no knob `{name}`", spec.component),
                    )),
                }
            }
            let dynamic = (decl.new)(&knobs);
            let slots = (slot_count..slot_count + decl.outputs.len()).collect();
            slot_count += decl.outputs.len();
            let bound = vec![None; decl.inputs.len()];
            nodes.push(Node {
                id: spec.id.clone(),
                decl,
                knobs,
                device,
                dynamic,
                bound,
                slots,
            });
        }
        if !errors.is_empty() {
            return Err(errors);
        }

        for edge in &graph.edges {
            let at = format!("{} -> {}", edge.from, edge.to);
            let (from, to) = match (
                find(&nodes, &edge.from, true),
                find(&nodes, &edge.to, false),
            ) {
                (Ok(f), Ok(t)) => (f, t),
                (f, t) => {
                    errors.extend([f.err(), t.err()].into_iter().flatten());
                    continue;
                }
            };
            let (out, inp) = (
                &nodes[from.0].decl.outputs[from.1],
                &nodes[to.0].decl.inputs[to.1],
            );
            if out.ty != inp.ty {
                errors.push(invalid(
                    &at,
                    format!(
                        "mismatched types: {} carries {}, {} takes {}",
                        edge.from, out.ty_name, edge.to, inp.ty_name
                    ),
                ));
            } else if nodes[to.0].bound[to.1].is_some() {
                errors.push(invalid(&at, format!("{} is already bound", edge.to)));
            } else {
                nodes[to.0].bound[to.1] = Some(nodes[from.0].slots[from.1]);
            }
        }
        for n in &nodes {
            errors.extend(missing_inputs(n));
        }
        let ports: Vec<crate::Port> = nodes
            .iter()
            .flat_map(|n| n.decl.outputs.iter().cloned())
            .collect();
        let writer = writers(&nodes);

        let mut outputs = vec![];
        for (name, e) in &graph.outputs {
            match find(&nodes, e, true) {
                Ok((n, p)) => {
                    let port = &nodes[n].decl.outputs[p];
                    match lib.observers.iter().find(|o| o.ty == port.ty) {
                        Some(o) => outputs.push((name.clone(), nodes[n].slots[p], o.image)),
                        None => errors.push(invalid(e, format!("mismatched types: output `{name}` is an image, and nothing shows {} as one", port.ty_name))),
                    }
                    if nodes[n].device != Device::Cpu && port.stored.is_none() {
                        errors.push(invalid(
                            e,
                            format!(
                                "output `{name}` is on {} and {} has no stored form to bring it back",
                                nodes[n].device.name(),
                                port.ty_name
                            ),
                        ));
                    }
                }
                Err(err) => errors.push(err),
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }

        let host_open = place(&nodes, &writer, &mut errors);
        if !errors.is_empty() {
            return Err(errors);
        }
        let schedule = order(&nodes, &writer)?;

        let mut gpu_fns = HashMap::new();
        let gpu = if nodes.iter().any(|n| n.device == Device::Gpu) {
            let gpu = Gpu::get().map_err(|e| vec![invalid("gpu", e)])?;
            for &(n, f) in &schedule {
                let node = &nodes[n];
                if node.device == Device::Gpu && node.decl.functions[f].domain != Domain::Open {
                    match shader(&nodes, &writer, &ports, n, f) {
                        Ok((src, binds)) => {
                            let writable: Vec<bool> = binds
                                .iter()
                                .map(|b| {
                                    matches!(
                                        b,
                                        Bind::Output(_)
                                            | Bind::State(..)
                                            | Bind::Emit(_)
                                            | Bind::Count(_)
                                    )
                                })
                                .collect();
                            match gpu.pipeline(&src, &writable) {
                                Ok(pipeline) => {
                                    gpu_fns.insert((n, f), GpuFn { pipeline, binds });
                                }
                                Err(e) => errors.push(invalid(
                                    format!("{}.{}", node.id, node.decl.functions[f].name),
                                    format!("its WGSL does not build: {e}\n{src}"),
                                )),
                            }
                        }
                        Err(e) => errors.push(e),
                    }
                }
            }
            Some(gpu)
        } else {
            None
        };
        if !errors.is_empty() {
            return Err(errors);
        }
        Ok(Program {
            gpu_states: nodes
                .iter()
                .map(|n| GpuState {
                    owned: n.device == Device::Gpu
                        && n.decl.functions.iter().any(|f| f.writes_state()),
                    ..Default::default()
                })
                .collect(),
            nodes,
            schedule,
            host_open,
            slots: (0..slot_count).map(|_| Slot::default()).collect(),
            ports,
            outputs,
            gpu,
            gpu_fns,
            emit_room: HashMap::new(),
        })
    }

    /// Makes one frame and returns the system's outputs.
    pub fn frame(&mut self, screen: Screen) -> Vec<(String, Image)> {
        // Last frame's values are gone before this frame starts: nothing reads them, and a node
        // updating its state in place then owns it alone.
        self.slots.iter_mut().for_each(|s| *s = Slot::default());
        for i in 0..self.schedule.len() {
            let (n, f) = self.schedule[i];
            let decl = &self.nodes[n].decl.functions[f];
            if decl.domain == Domain::Open {
                if self.host_open.contains(&(n, f)) {
                    self.host_call(n, f, screen);
                }
            } else if self.nodes[n].device == Device::Cpu {
                for r in decl.reads.clone() {
                    if let Read::Input { input, how } = r
                        && how != Access::Calls
                        && let Some(slot) = self.nodes[n].bound[input]
                    {
                        self.bring_to_cpu(slot, screen);
                    }
                }
                self.host_call(n, f, screen);
            } else {
                self.gpu_call(n, f, screen);
            }
        }
        let outputs: Vec<(String, usize, Show)> = self.outputs.clone();
        outputs
            .into_iter()
            .map(|(name, slot, show)| {
                self.bring_to_cpu(slot, screen);
                let value = self.slots[slot]
                    .cpu
                    .as_ref()
                    .expect("an output was not produced");
                (name, show(value))
            })
            .collect()
    }

    fn host_call(&mut self, n: usize, f: usize, screen: Screen) {
        let node = &mut self.nodes[n];
        let mut io = Io {
            inputs: node
                .bound
                .iter()
                .map(|s| s.and_then(|s| self.slots[s].cpu.as_ref()))
                .collect(),
            outputs: (0..node.slots.len()).map(|_| None).collect(),
            screen,
        };
        node.dynamic.call(f, &mut io);
        for (p, v) in io.outputs.into_iter().enumerate() {
            if let Some(v) = v {
                assert!(
                    node.decl.functions[f].writes_output(p),
                    "{} wrote output {p}, which `{}` does not declare",
                    node.id,
                    node.decl.functions[f].name
                );
                self.slots[node.slots[p]].cpu = Some(v);
            }
        }
    }

    /// Brings the value in `slot` to the CPU if it is only on the GPU.
    fn bring_to_cpu(&mut self, slot: usize, screen: Screen) {
        if self.slots[slot].cpu.is_some() {
            return;
        }
        let stored = self.ports[slot]
            .stored
            .expect("placement checked crossings");
        let (buf, count) = self.slots[slot]
            .gpu
            .as_ref()
            .expect("a value was not produced");
        let words = self
            .gpu
            .as_ref()
            .unwrap()
            .download(buf, count * stored.words);
        self.slots[slot].cpu = Some((stored.download)(&words, screen));
    }

    fn gpu_call(&mut self, n: usize, f: usize, screen: Screen) {
        let gpu = self.gpu.clone().expect("a GPU node without a GPU");
        let binds = self.gpu_fns[&(n, f)].binds.clone();
        let decl = &self.nodes[n].decl.functions[f];
        let (writes_state, domain) = (decl.writes_state(), decl.domain);
        // The number of calls: one per pixel, one per item, or one.
        let calls = match domain {
            Domain::Items { input } => {
                let slot = self.nodes[n].bound[input].expect("an items input is needed");
                self.put_on_gpu(&gpu, slot)
            }
            Domain::Once => 1,
            _ => screen.pixels(),
        };
        let emits = binds.iter().any(|b| matches!(b, Bind::Emit(_)));
        if calls == 0 {
            // Nothing to call: what it emits is no items.
            for b in &binds {
                if let Bind::Emit(slot) = *b {
                    self.slots[slot].gpu = Some((gpu.output(1), 0));
                }
            }
            return;
        }
        let (groups, sys) = match domain {
            Domain::Items { .. } => {
                // Workgroups of 64 in rows of at most 65535 groups.
                let gx = calls.div_ceil(64).min(65535) as u32;
                let gy = calls.div_ceil(64 * gx as usize) as u32;
                ([gx, gy], [calls as u32, gx * 64])
            }
            Domain::Once => ([1, 1], [1, 1]),
            _ => (
                [screen.w.div_ceil(8), screen.h.div_ceil(8)],
                [screen.w, screen.h],
            ),
        };
        loop {
            // A call that emits more than its room is run again from the state it started
            // with, so a copy of that state is kept while it runs.
            let start = (writes_state && emits).then(|| {
                self.state_on_gpu(&gpu, n);
                let state = &self.gpu_states[n].buffers;
                state
                    .iter()
                    .map(|(b, w)| (gpu.copy(b, *w), *w))
                    .collect::<Vec<_>>()
            });
            let mut out = None;
            let mut emitted = vec![];
            let mut owned = vec![];
            for b in &binds {
                owned.push(match *b {
                    Bind::Screen => gpu.upload(&sys),
                    Bind::State(m, k) => {
                        self.state_on_gpu(&gpu, m);
                        self.gpu_states[m]
                            .buffers
                            .get(k)
                            .map(|b| b.0.clone())
                            .unwrap_or_else(|| {
                                panic!("{} gives no words for its `$bind.{k}`", self.nodes[m].id)
                            })
                    }
                    Bind::Input(slot) => {
                        self.put_on_gpu(&gpu, slot);
                        self.slots[slot].gpu.as_ref().unwrap().0.clone()
                    }
                    Bind::Output(slot) => {
                        let words = self.ports[slot].stored.expect("checked").words;
                        let buf = gpu.output(calls * words);
                        out = Some((slot, buf.clone()));
                        buf
                    }
                    Bind::Emit(slot) => {
                        let words = self.ports[slot].stored.expect("checked").words;
                        let room = *self.emit_room.entry(slot).or_insert(64);
                        let buf = gpu.output(room.max(1) * words);
                        emitted.push((slot, buf.clone(), None));
                        buf
                    }
                    Bind::Count(slot) => {
                        let buf = gpu.output(1);
                        let e = emitted.iter_mut().find(|e| e.0 == slot).expect("emit first");
                        e.2 = Some(buf.clone());
                        buf
                    }
                });
            }
            let refs: Vec<&wgpu::Buffer> = owned.iter().collect();
            gpu.dispatch(&self.gpu_fns[&(n, f)].pipeline, &refs, groups);
            if let Some((slot, buf)) = out {
                self.slots[slot].gpu = Some((buf, calls));
            }
            // How many items each emitted output got (a wait for the GPU); more than its room
            // grows the room and runs the call again.
            let mut too_small = false;
            for (slot, buf, count) in emitted {
                let count = gpu.download(&count.expect("a counter"), 1)[0] as usize;
                let room = self.emit_room.get_mut(&slot).unwrap();
                if count > (*room).max(1) {
                    too_small = true;
                }
                *room = count;
                self.slots[slot].gpu = Some((buf, count));
            }
            if too_small {
                if let Some(start) = start {
                    self.gpu_states[n].buffers = start;
                }
                continue;
            }
            if !writes_state {
                return;
            }
            let state = &self.gpu_states[n];
            let mut read = |k: usize| {
                let (buf, words) = &state.buffers[k];
                gpu.download(buf, *words)
            };
            let Some(grown) = self.nodes[n].dynamic.gpu_grow(&mut read) else {
                return;
            };
            self.gpu_states[n].buffers =
                grown.iter().map(|w| (gpu.upload(w), w.len())).collect();
        }
    }

    /// Puts the value in `slot` on the GPU if it is only on the CPU; returns its number of
    /// elements.
    fn put_on_gpu(&mut self, gpu: &Gpu, slot: usize) -> usize {
        if self.slots[slot].gpu.is_none() {
            let stored = self.ports[slot]
                .stored
                .expect("placement checked crossings");
            let value = self.slots[slot]
                .cpu
                .as_ref()
                .expect("a value was not produced");
            let words = (stored.upload)(value);
            let count = words.len() / stored.words;
            self.slots[slot].gpu = Some((gpu.upload(&words), count));
        }
        self.slots[slot].gpu.as_ref().unwrap().1
    }

    /// Makes node `m`'s bindings current on the GPU: from its words when they changed, or once
    /// where the GPU owns its state.
    fn state_on_gpu(&mut self, gpu: &Gpu, m: usize) {
        let state = &mut self.gpu_states[m];
        let version = if state.owned {
            0
        } else {
            self.nodes[m].dynamic.gpu_version()
        };
        if state.version != Some(version) {
            state.buffers = self.nodes[m]
                .dynamic
                .gpu_words()
                .iter()
                .map(|w| (gpu.upload(w), w.len()))
                .collect();
            state.version = Some(version);
        }
    }
}

/// The node and port index of `e`, among outputs or inputs.
fn find(nodes: &[Node], e: &End, outputs: bool) -> Result<(usize, usize), Invalid> {
    let n = nodes
        .iter()
        .position(|n| n.id == e.node)
        .ok_or(invalid(e, format!("no node `{}`", e.node)))?;
    let ports = if outputs {
        &nodes[n].decl.outputs
    } else {
        &nodes[n].decl.inputs
    };
    let p = ports.iter().position(|p| p.name == e.port).ok_or_else(|| {
        let names: Vec<_> = ports.iter().map(|p| p.name).collect();
        invalid(
            e,
            format!(
                "no {} `{}` (it has: {})",
                if outputs { "output" } else { "input" },
                e.port,
                names.join(", ")
            ),
        )
    })?;
    Ok((n, p))
}

/// Why `n` lacks inputs it needs: each one it always needs, and each group of alternatives
/// with none connected.
fn missing_inputs(n: &Node) -> Vec<Invalid> {
    let mut errors = vec![];
    let mut groups: Vec<&str> = vec![];
    for (i, port) in n.decl.inputs.iter().enumerate() {
        match port.need {
            Need::Always if n.bound[i].is_none() => errors.push(invalid(
                &n.id,
                format!("needs input `{}`, which is not connected", port.name),
            )),
            Need::OneOf(g) if !groups.contains(&g) => groups.push(g),
            _ => {}
        }
    }
    for g in groups {
        let group = (0..n.bound.len()).filter(|&i| n.decl.inputs[i].need == Need::OneOf(g));
        if group.clone().all(|i| n.bound[i].is_none()) {
            let names: Vec<_> = group
                .map(|i| format!("`{}`", n.decl.inputs[i].name))
                .collect();
            errors.push(invalid(
                &n.id,
                format!(
                    "needs one of its inputs {} connected ({g})",
                    names.join(", ")
                ),
            ));
        }
    }
    errors
}

/// Per slot, the (node, function) writing it.
fn writers(nodes: &[Node]) -> HashMap<usize, (usize, usize)> {
    nodes
        .iter()
        .enumerate()
        .flat_map(|(n, node)| {
            node.slots.iter().enumerate().map(move |(p, &s)| {
                let f = node.decl.functions.iter().position(|f| f.writes_output(p));
                (s, (n, f.expect("checked: one writer per output")))
            })
        })
        .collect()
}

/// How function `f` of `node` writes output `port`.
fn out_kind(node: &Node, f: usize, port: usize) -> Out {
    node.decl.functions[f]
        .writes
        .iter()
        .find_map(|w| match w {
            Write::Output { port: p, how } if *p == port => Some(*how),
            _ => None,
        })
        .expect("the writer writes it")
}

/// Checks that every function has code for the device it runs on and that every value read on
/// another device can cross; returns the open functions whose callable value the CPU reads.
fn place(
    nodes: &[Node],
    writer: &HashMap<usize, (usize, usize)>,
    errors: &mut Vec<Invalid>,
) -> HashSet<(usize, usize)> {
    let name = |n: usize, f: usize| format!("{}.{}", nodes[n].id, nodes[n].decl.functions[f].name);
    let mut host_open = HashSet::new();
    // (node, function, device it runs on) still to visit: every non-open function, then the
    // open functions they call, on their callers' devices.
    let mut todo: Vec<(usize, usize, Device)> = vec![];
    for (n, node) in nodes.iter().enumerate() {
        for (f, decl) in node.decl.functions.iter().enumerate() {
            if decl.domain != Domain::Open {
                todo.push((n, f, node.device));
            }
        }
    }
    let mut seen = HashSet::new();
    while let Some((n, f, device)) = todo.pop() {
        if !seen.insert((n, f, device)) {
            continue;
        }
        let node = &nodes[n];
        let decl = &node.decl.functions[f];
        let api = device.api();
        if !decl.apis.contains(&api) || (device == Device::Gpu && node.decl.wgsl.is_none()) {
            errors.push(invalid(
                name(n, f),
                format!("runs on {} and has no `{api}` code", device.name()),
            ));
            continue;
        }
        if device == Device::Cpu && decl.domain == Domain::Open {
            host_open.insert((n, f));
            if node.device == Device::Gpu && node.decl.functions.iter().any(|g| g.writes_state())
            {
                errors.push(invalid(
                    name(n, f),
                    "not yet on the GPU: called on the CPU, and its node's state lives on the GPU",
                ));
                continue;
            }
        }
        if device == Device::Gpu && decl.domain != Domain::Open {
            let one_output = decl.writes.len() == 1
                && matches!(decl.writes[0], Write::Output { how: Out::One, .. });
            let screen = decl.domain == Domain::Screen && one_output && !decl.reads_state();
            let state_or_emit = decl.writes.iter().all(|w| {
                matches!(
                    w,
                    Write::State
                        | Write::Output {
                            how: Out::Emit,
                            ..
                        }
                )
            });
            let items = matches!(decl.domain, Domain::Items { .. }) && state_or_emit;
            let reads_stored = decl
                .reads
                .iter()
                .any(|r| matches!(r, Read::Input { how, .. } if *how != Access::Calls));
            let once = decl.domain == Domain::Once && state_or_emit && !reads_stored;
            if !screen && !items && !once {
                errors.push(invalid(
                    name(n, f),
                    "not yet on the GPU: only screen functions writing one value per pixel and reading no state, items functions writing state and emitting items, and once functions doing so with no stored input",
                ));
                continue;
            }
            for w in &decl.writes {
                if let Write::Output { port, .. } = *w
                    && node.decl.outputs[port].stored.is_none()
                {
                    errors.push(invalid(
                        name(n, f),
                        format!(
                            "its output {} has no stored form on the GPU",
                            node.decl.outputs[port].ty_name
                        ),
                    ));
                }
            }
        }
        for r in &decl.reads {
            let Read::Input { input, how } = *r else {
                continue;
            };
            // An unconnected input is not read: the node sees it is not there.
            let Some(slot) = node.bound[input] else {
                continue;
            };
            let (p, g) = writer[&slot];
            let port = nodes[p].slots.iter().position(|&s| s == slot).unwrap();
            let callable = out_kind(&nodes[p], g, port) == Out::Callable;
            let at = format!("{}.{}", node.id, node.decl.inputs[input].name);
            match (how, callable) {
                (Access::Calls, true) => todo.push((p, g, device)),
                (Access::Calls, false) => errors.push(invalid(
                    at,
                    "is called, and what is bound to it is stored, not open",
                )),
                (_, true) => errors.push(invalid(
                    at,
                    "is read as stored, and what is bound to it is open",
                )),
                (_, false) => {
                    let stored = node.decl.inputs[input].stored.is_some();
                    if device == Device::Gpu && how != Access::AtOwn {
                        errors.push(invalid(at, "not yet on the GPU: reading an input other than at the call's own index"));
                    } else if (device == Device::Gpu || nodes[p].device != device) && !stored {
                        errors.push(invalid(
                            at,
                            format!(
                                "{} is written on {}, read on {}, and has no stored form to cross",
                                node.decl.inputs[input].ty_name,
                                nodes[p].device.name(),
                                device.name()
                            ),
                        ));
                    }
                }
            }
        }
    }
    host_open
}

/// The WGSL of GPU function `f` of node `n`: its node's code and every open function it calls,
/// compiled in, around a generated entry over the screen. Returns it with its bindings.
fn shader(
    nodes: &[Node],
    writer: &HashMap<usize, (usize, usize)>,
    ports: &[crate::Port],
    n: usize,
    f: usize,
) -> Result<(String, Vec<Bind>), Invalid> {
    let mut binds = vec![];
    let mut decls: Vec<&str> = vec![];
    let mut code = String::new();
    let mut todo = vec![n];
    let mut included = HashSet::new();
    // Every (node, output) whose `$emit.PORT` some included code names.
    let mut emit_names: Vec<(usize, usize)> = vec![];
    while let Some(m) = todo.pop() {
        if !included.insert(m) {
            continue;
        }
        let node = &nodes[m];
        for p in node.decl.inputs.iter().chain(&node.decl.outputs) {
            if !decls.contains(&p.wgsl) {
                decls.push(p.wgsl);
            }
        }
        let src = node.decl.wgsl.expect("placement checked");
        let text = gpu::rewrite(src, |head, name| match head {
            "self" => Ok(format!("n{m}_{name}")),
            "bind" => {
                let k: usize = name
                    .parse()
                    .map_err(|_| format!("`$bind.{name}` is not a number"))?;
                let b = Bind::State(m, k);
                let i = binds.iter().position(|x| *x == b).unwrap_or_else(|| {
                    binds.push(b);
                    binds.len() - 1
                });
                Ok(i.to_string())
            }
            "knob" => node
                .knobs
                .values
                .iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| format!("({v:?})"))
                .ok_or(format!("no knob `{name}`")),
            "bound" => {
                let i = node
                    .decl
                    .inputs
                    .iter()
                    .position(|p| p.name == name)
                    .ok_or(format!("`$bound.{name}`: no input `{name}`"))?;
                Ok(node.bound[i].is_some().to_string())
            }
            "emit" => {
                let p = node
                    .decl
                    .outputs
                    .iter()
                    .position(|p| p.name == name)
                    .ok_or(format!("`$emit.{name}`: no output `{name}`"))?;
                if node.decl.outputs[p].stored.is_none() {
                    return Err(format!(
                        "`$emit.{name}`: its type has no stored form on the GPU"
                    ));
                }
                if !emit_names.contains(&(m, p)) {
                    emit_names.push((m, p));
                }
                Ok(format!("n{m}_emit_{p}"))
            }
            port => {
                let i = node
                    .decl
                    .inputs
                    .iter()
                    .position(|p| p.name == port)
                    .ok_or(format!("`${port}` is no input"))?;
                let slot = node.bound[i].ok_or(format!(
                    "calls `${port}.{name}`, and input `{port}` is not connected (test `$bound.{port}`)"
                ))?;
                let (p, _) = writer[&slot];
                todo.push(p);
                Ok(format!("n{p}_{name}"))
            }
        })
        .map_err(|e| invalid(&node.id, format!("its WGSL: {e}")))?;
        code.push_str(&text);
        code.push('\n');
    }
    let node = &nodes[n];
    let decl = &node.decl.functions[f];
    let mut entry = String::new();
    let bind = |b: Bind, binds: &mut Vec<Bind>| {
        binds.push(b);
        binds.len() - 1
    };
    let s = bind(Bind::Screen, &mut binds);
    entry += &format!("@group(0) @binding({s}) var<storage, read> sys_screen: vec2<u32>;\n");
    // What this function emits goes to a buffer of the room it is given, with a counter; the
    // emitters other code in the shader names (functions not run here) discard.
    for w in &decl.writes {
        if let Write::Output {
            port,
            how: Out::Emit,
        } = *w
        {
            let slot = node.slots[port];
            let element = ports[slot].stored.expect("placement checked").element;
            let b = bind(Bind::Emit(slot), &mut binds);
            let c = bind(Bind::Count(slot), &mut binds);
            entry += &format!(
                "@group(0) @binding({b}) var<storage, read_write> sys_emit{port}: array<{element}>;\n\
                 @group(0) @binding({c}) var<storage, read_write> sys_count{port}: atomic<u32>;\n\
                 fn n{n}_emit_{port}(e: {element}) {{\n\
                 \x20   let k = atomicAdd(&sys_count{port}, 1u);\n\
                 \x20   if (k < arrayLength(&sys_emit{port})) {{ sys_emit{port}[k] = e; }}\n\
                 }}\n"
            );
        }
    }
    for &(m, p) in &emit_names {
        let emitted_here = m == n && decl.writes.contains(&Write::Output { port: p, how: Out::Emit });
        if !emitted_here {
            let element = nodes[m].decl.outputs[p].stored.expect("checked").element;
            entry += &format!("fn n{m}_emit_{p}(e: {element}) {{}}\n");
        }
    }
    if decl.domain == Domain::Once {
        entry += &format!(
            "@compute @workgroup_size(1)\nfn main() {{\n    n{n}_{}();\n}}\n",
            decl.name
        );
        let src = format!("{}{}\n{code}\n{entry}", gpu::PRELUDE, decls.concat());
        return Ok((src, binds));
    }
    let items = matches!(decl.domain, Domain::Items { .. });
    let mut args = String::new();
    for (j, r) in decl.reads.iter().enumerate() {
        if let Read::Input {
            input,
            how: Access::AtOwn,
        } = *r
        {
            let element = node.decl.inputs[input]
                .stored
                .expect("placement checked")
                .element;
            let Some(slot) = node.bound[input] else {
                // Not connected: the function gets its element's zero value.
                args += &format!(", {element}()");
                continue;
            };
            let b = bind(Bind::Input(slot), &mut binds);
            entry += &format!(
                "@group(0) @binding({b}) var<storage, read> sys_in{j}: array<{element}>;\n"
            );
            args += &format!(", sys_in{j}[i]");
        }
    }
    if items {
        // `sys_screen` holds the number of items and the calls per row of workgroups.
        entry += &format!(
            "@compute @workgroup_size(64)\n\
             fn main(@builtin(global_invocation_id) g: vec3<u32>) {{\n\
             \x20   let count = sys_screen.x;\n\
             \x20   let i = g.y * sys_screen.y + g.x;\n\
             \x20   if (i >= count) {{ return; }}\n\
             \x20   n{n}_{}(i, count{args});\n\
             }}\n",
            decl.name
        );
        let src = format!("{}{}\n{code}\n{entry}", gpu::PRELUDE, decls.concat());
        return Ok((src, binds));
    }
    let Write::Output { port, .. } = decl.writes[0] else {
        unreachable!("placement checked")
    };
    let slot = node.slots[port];
    let element = ports[slot].stored.expect("placement checked").element;
    let o = bind(Bind::Output(slot), &mut binds);
    entry += &format!(
        "@group(0) @binding({o}) var<storage, read_write> sys_out: array<{element}>;\n\
         @compute @workgroup_size(8, 8)\n\
         fn main(@builtin(global_invocation_id) g: vec3<u32>) {{\n\
         \x20   let screen = sys_screen;\n\
         \x20   if (g.x >= screen.x || g.y >= screen.y) {{ return; }}\n\
         \x20   let i = g.y * screen.x + g.x;\n\
         \x20   sys_out[i] = n{n}_{}(g.xy, screen{args});\n\
         }}\n",
        decl.name
    );
    let src = format!("{}{}\n{code}\n{entry}", gpu::PRELUDE, decls.concat());
    Ok((src, binds))
}

/// What a component must say of itself for the system to drive it.
fn check_declaration(c: &Component) -> Result<(), String> {
    for (p, port) in c.outputs.iter().enumerate() {
        let writers = c.functions.iter().filter(|f| f.writes_output(p)).count();
        if writers != 1 {
            return Err(format!(
                "output `{}` is written by {writers} functions, not one",
                port.name
            ));
        }
    }
    for f in &c.functions {
        for r in &f.reads {
            if let Read::Input { input, .. } = r
                && *input >= c.inputs.len()
            {
                return Err(format!(
                    "`{}` reads input {input}, which does not exist",
                    f.name
                ));
            }
        }
        for w in &f.writes {
            if let Write::Output { port, .. } = w
                && *port >= c.outputs.len()
            {
                return Err(format!(
                    "`{}` writes output {port}, which does not exist",
                    f.name
                ));
            }
        }
        if let Domain::Items { input } = f.domain
            && !f.reads_input(input)
        {
            return Err(format!(
                "`{}` runs over the items of input {input} without reading it",
                f.name
            ));
        }
    }
    Ok(())
}

/// Orders every (node, function) after the writers of what it reads; graph order breaks ties.
fn order(
    nodes: &[Node],
    writer_of_slot: &HashMap<usize, (usize, usize)>,
) -> Result<Vec<(usize, usize)>, Vec<Invalid>> {
    let mut ids = vec![];
    let mut index = HashMap::new();
    for (n, node) in nodes.iter().enumerate() {
        for f in 0..node.decl.functions.len() {
            index.insert((n, f), ids.len());
            ids.push((n, f));
        }
    }
    let mut after: Vec<Vec<usize>> = vec![vec![]; ids.len()];
    for (n, node) in nodes.iter().enumerate() {
        for (f, decl) in node.decl.functions.iter().enumerate() {
            let me = index[&(n, f)];
            for (i, slot) in node.bound.iter().enumerate() {
                if let Some(slot) = slot
                    && decl.reads_input(i)
                {
                    after[me].push(index[&writer_of_slot[slot]]);
                }
            }
            if decl.reads_state() || decl.writes_state() {
                for (g, other) in node.decl.functions.iter().enumerate() {
                    // State writers run in declared order, and before the readers.
                    if g != f && other.writes_state() && (!decl.writes_state() || g < f) {
                        after[me].push(index[&(n, g)]);
                    }
                }
            }
        }
    }
    let mut waiting: Vec<usize> = after.iter().map(Vec::len).collect();
    let mut before: Vec<Vec<usize>> = vec![vec![]; ids.len()];
    for (me, deps) in after.iter().enumerate() {
        for &d in deps {
            before[d].push(me);
        }
    }
    let mut out = vec![];
    let mut ready: Vec<usize> = (0..ids.len()).filter(|&i| waiting[i] == 0).collect();
    while let Some(&i) = ready.iter().min() {
        ready.retain(|&r| r != i);
        out.push(ids[i]);
        for &b in &before[i] {
            waiting[b] -= 1;
            if waiting[b] == 0 {
                ready.push(b);
            }
        }
    }
    if out.len() < ids.len() {
        let stuck: Vec<String> = (0..ids.len())
            .filter(|&i| waiting[i] > 0)
            .map(|i| {
                format!(
                    "{}.{}",
                    nodes[ids[i].0].id, nodes[ids[i].0].decl.functions[ids[i].1].name
                )
            })
            .collect();
        return Err(vec![invalid(
            stuck.join(", "),
            "a cycle with no timing to break it",
        )]);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    //! Validity from declarations alone, with stand-in components: a number source, a doubler,
    //! and a sink of another type.
    use super::*;
    use crate::{FnDecl, Out, Port, model::Access};

    struct Num(u32);
    impl DynNode for Num {
        fn call(&mut self, _: usize, io: &mut Io) {
            let v = io.inputs.first().map_or(1, |_| *io.input::<u32>(0) * 2);
            io.put(0, v + self.0);
        }
    }

    fn component(input: bool, out: Port) -> Component {
        Component {
            doc: "",
            inputs: if input {
                vec![Port::of::<u32>("in")]
            } else {
                vec![]
            },
            outputs: vec![out],
            knobs: vec![],
            functions: vec![FnDecl {
                name: "f",
                domain: crate::Domain::Once,
                reads: if input {
                    vec![Read::Input {
                        input: 0,
                        how: Access::AtOwn,
                    }]
                } else {
                    vec![]
                },
                writes: vec![Write::Output {
                    port: 0,
                    how: Out::One,
                }],
                pure: true,
                apis: vec!["scalar"],
            }],
            new: |_| Box::new(Num(0)),
            wgsl: None,
        }
    }

    /// Adds what is connected: one of `a` and `b` (alternatives), and `bias` if there.
    struct Sum;
    impl DynNode for Sum {
        fn call(&mut self, _: usize, io: &mut Io) {
            let v: u32 = (0..3).filter_map(|i| io.input_if::<u32>(i)).sum();
            io.put(0, v);
        }
    }

    fn sum() -> Component {
        let read = |input| Read::Input {
            input,
            how: Access::AtOwn,
        };
        Component {
            doc: "",
            inputs: vec![
                Port::of::<u32>("a").one_of("operand"),
                Port::of::<u32>("b").one_of("operand"),
                Port::of::<u32>("bias").optional(),
            ],
            outputs: vec![Port::of::<u32>("out")],
            knobs: vec![],
            functions: vec![FnDecl {
                name: "f",
                domain: crate::Domain::Once,
                reads: vec![read(0), read(1), read(2)],
                writes: vec![Write::Output {
                    port: 0,
                    how: Out::One,
                }],
                pure: true,
                apis: vec!["scalar"],
            }],
            new: |_| Box::new(Sum),
            wgsl: None,
        }
    }

    fn lib() -> Library {
        Library {
            components: vec![
                ("sum", sum),
                ("source", || component(false, Port::of::<u32>("out"))),
                ("double", || component(true, Port::of::<u32>("out"))),
                ("other", || component(false, Port::of::<f32>("out"))),
            ],
            observers: vec![],
        }
    }

    fn compile(text: &str) -> Result<Program, Vec<Invalid>> {
        Program::compile(&Graph::parse(text).unwrap(), &lib())
    }

    fn reasons(text: &str) -> Vec<String> {
        compile(text)
            .err()
            .expect("expected invalid")
            .into_iter()
            .map(|e| e.to_string())
            .collect()
    }

    /// The value of node `id`'s first output after one frame.
    fn run(text: &str, id: &str) -> u32 {
        let mut p = compile(text).unwrap_or_else(|e| panic!("{e:?}"));
        p.frame(Screen { w: 1, h: 1 });
        let n = p.nodes.iter().position(|n| n.id == id).unwrap();
        let slot = p.nodes[n].slots[0];
        *p.slots[slot].cpu.as_ref().unwrap().downcast_ref().unwrap()
    }

    #[test]
    fn a_node_needs_only_the_inputs_it_says_it_needs() {
        let s = "node x = source\nnode s = sum\n";
        assert_eq!(run(&format!("{s}edge x.out -> s.a\n"), "s"), 1);
        assert_eq!(run(&format!("{s}edge x.out -> s.b\n"), "s"), 1);
        let both = format!(
            "{s}node y = source\nedge x.out -> s.a\nedge y.out -> s.b\nedge y.out -> s.bias\n"
        );
        assert_eq!(run(&both, "s"), 3);
        assert_eq!(
            reasons(&format!("{s}edge x.out -> s.bias\n")),
            ["s: needs one of its inputs `a`, `b` connected (operand)"]
        );
    }

    #[test]
    fn a_chain_runs_in_dependency_order_whatever_the_file_order() {
        let p = compile("node b = double\nnode a = source\nedge a.out -> b.in\n").unwrap();
        assert_eq!(p.schedule, vec![(1, 0), (0, 0)]);
    }

    #[test]
    fn invalid_graphs_say_why_where() {
        let r = reasons("node a = other\nnode b = double\nedge a.out -> b.in\n");
        assert!(r[0].starts_with("a.out -> b.in: mismatched types"), "{r:?}");
        assert_eq!(
            reasons("node b = double\n"),
            ["b: needs input `in`, which is not connected"]
        );
        assert_eq!(
            reasons("node a = source k=1\n"),
            ["a: `source` has no knob `k`"]
        );
        assert_eq!(
            reasons("node a = nothing\n"),
            ["a: no component `nothing` in the library"]
        );
        let r =
            reasons("node a = double\nnode b = double\nedge a.out -> b.in\nedge b.out -> a.in\n");
        assert_eq!(r, ["a.f, b.f: a cycle with no timing to break it"]);
        let r = reasons("node a = source\noutput image = a.out\n");
        assert!(
            r[0].starts_with("a.out: mismatched types: output `image` is an image"),
            "{r:?}"
        );
    }
}
