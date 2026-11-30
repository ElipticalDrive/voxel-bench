//! Asynchronous edges: values arriving at times not known in advance, the frame never waiting.
//!
//! An edge marked `async` splits the graph. Its producer is the part of the graph joined to its
//! source by edges that are not asynchronous; that part runs as a program of its own on a
//! thread of its own, frame after frame at its own pace, each of its frames finishing one value
//! of every asynchronous output it has. The rest (the parts holding the graph's outputs, and
//! any part feeding no asynchronous edge) is the frame. Where the producer's node was, the
//! frame holds a node of the system's own with the same id and outputs, whose one function
//! hands on, once a frame, the values the producer finished since, in their stored form: each
//! value in exactly one frame, oldest first; the empty value of its type in a frame in which
//! none arrived. The producer starts its next frame only once the frame took its last values,
//! so it is never more than one value ahead and holds no queue.
//!
//! The input taking an asynchronous edge must declare it ([`crate::Port::asynchronous`]);
//! binding one to any other is a type mismatch. A producer that fails gives its failure to the
//! frame (the program fails, as for a crash in a frame). A knob of a producer's node is changed
//! on the producer's thread, between two of its frames.
//!
//! Not yet: an asynchronous edge carrying an open value or a type with no stored form, one
//! whose producer is joined to the graph's outputs by other edges (the frame would have to
//! wait for its own producer), and one into a producer.
use std::{
    collections::{HashMap, HashSet, VecDeque},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, Condvar, Mutex, MutexGuard, mpsc},
    thread::JoinHandle,
};

use crate::{
    Component, Domain, DynNode, FnDecl, Io, Library, Port, Role, Screen, Stored,
    compile::{EdgeShown, Failure, Invalid, Options, Program, panic_text},
    graph::{End, Graph, NodeSpec},
    model::{Out, Write},
};

/// A knob change for a producer's node: node, knob, value, and where the answer goes.
type KnobChange = (String, String, f64, mpsc::Sender<Result<(), String>>);

/// What a producer and the frame share.
#[derive(Default)]
struct Line {
    /// The frame's size, once the frame ran; the producer runs at the latest.
    screen: Option<Screen>,
    /// Per source node, the values of its asynchronous outputs (stored form) the producer
    /// finished and the frame has not taken.
    boxes: HashMap<String, Vec<Vec<u32>>>,
    /// Per source node, the values the frame took so far.
    taken: HashMap<String, u64>,
    knobs: VecDeque<KnobChange>,
    failed: Option<Failure>,
    stop: bool,
}

#[derive(Default)]
struct Shared {
    line: Mutex<Line>,
    wake: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Line> {
        self.line.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// A producer's node as the frame sees it: the system's node handing on what arrived.
pub(crate) struct Arrival {
    pub(crate) node: String,
    ports: Vec<Port>,
    outs: Vec<Out>,
    shared: Arc<Shared>,
}

/// Made only by the system, from an [`Arrival`].
fn made_by_the_system(_: &crate::Knobs) -> Box<dyn DynNode> {
    unreachable!("an arriving node is made by the system")
}

impl Arrival {
    /// Its declaration: one function, once a frame, writing every output, with no code of
    /// its own, so run by any native API.
    pub(crate) fn component(&self, lib: &Library) -> Component {
        Component {
            doc: "Hands on what an asynchronous producer finished.",
            inputs: vec![],
            outputs: self.ports.clone(),
            knobs: vec![],
            functions: vec![FnDecl {
                name: "arrive",
                domain: Domain::Once,
                reads: vec![],
                writes: self
                    .outs
                    .iter()
                    .enumerate()
                    .map(|(port, &how)| Write::Output { port, how })
                    .collect(),
                pure: false,
                apis: lib
                    .apis
                    .iter()
                    .filter(|(_, a)| a.facts.native)
                    .map(|(n, _)| *n)
                    .collect(),
            }],
            new: made_by_the_system,
            code: vec![],
            role: Role::Technique,
            known: crate::known::none,
        }
    }

    pub(crate) fn receiver(&self) -> Box<dyn DynNode> {
        Box::new(Receiver {
            node: self.node.clone(),
            stored: self
                .ports
                .iter()
                .map(|p| p.stored.expect("checked: stored"))
                .collect(),
            shared: self.shared.clone(),
        })
    }
}

struct Receiver {
    node: String,
    stored: Vec<Stored>,
    shared: Arc<Shared>,
}

impl DynNode for Receiver {
    fn call(&mut self, _: usize, io: &mut Io) {
        let arrived = {
            let mut line = self.shared.lock();
            let values = line.boxes.remove(&self.node);
            if values.is_some() {
                *line.taken.entry(self.node.clone()).or_default() += 1;
                self.shared.wake.notify_all();
            }
            values
        };
        for (i, stored) in self.stored.iter().enumerate() {
            let size = stored.grid.map(|g| g(io.screen) * stored.words);
            // A grid made for another size of frame does not fit this one: empty.
            let value = arrived
                .as_ref()
                .map(|a| &a[i])
                .filter(|w| size.is_none_or(|s| w.len() == s));
            let empty;
            let words = match value {
                Some(w) => w,
                None => {
                    empty = vec![0; size.unwrap_or(0)];
                    &empty
                }
            };
            io.outputs[i] = Some((stored.download)(words, io.screen, None));
        }
    }
}

/// A part of the graph run on a thread of its own, producing values for asynchronous edges.
pub(crate) struct Producer {
    nodes: HashSet<String>,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    /// Its edges, as its program compiled them.
    pub(crate) edges: Vec<EdgeShown>,
}

impl Producer {
    pub(crate) fn has(&self, node: &str) -> bool {
        self.nodes.contains(node)
    }

    /// Gives the producer the frame's size; its failure, if it failed.
    pub(crate) fn frame(&self, screen: Screen) -> Option<Failure> {
        let mut line = self.shared.lock();
        if line.screen != Some(screen) {
            line.screen = Some(screen);
            self.shared.wake.notify_all();
        }
        line.failed.clone()
    }

    /// Per source node, the values the frame took so far.
    pub(crate) fn arrived(&self) -> Vec<(String, u64)> {
        let line = self.shared.lock();
        line.taken.iter().map(|(n, &k)| (n.clone(), k)).collect()
    }

    /// Changes a knob of one of its nodes, between two of its frames.
    pub(crate) fn set_knob(&self, node: &str, knob: &str, value: f64) -> Result<(), String> {
        let (tell, answer) = mpsc::channel();
        {
            let mut line = self.shared.lock();
            if let Some(f) = &line.failed {
                return Err(f.to_string());
            }
            line.knobs
                .push_back((node.into(), knob.into(), value, tell));
            self.shared.wake.notify_all();
        }
        answer
            .recv()
            .unwrap_or_else(|_| Err(format!("{node}: its producer's thread ended")))
    }
}

impl Drop for Producer {
    fn drop(&mut self) {
        self.shared.lock().stop = true;
        self.shared.wake.notify_all();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// A producer's part of the graph, before its thread starts.
struct Part {
    graph: Graph,
    /// Its source nodes read asynchronously, each with its outputs read so (by name).
    sources: Vec<(String, Vec<String>)>,
    shared: Arc<Shared>,
}

/// A source node read asynchronously: its id, the outputs read so and how each is written.
type Source = (String, Vec<Port>, Vec<Out>);

/// A graph split at its asynchronous edges.
pub(crate) struct Split {
    /// The frame's graph: the producers' sources replaced by arriving nodes.
    pub(crate) frame: Graph,
    pub(crate) arrivals: Vec<Arrival>,
    parts: Vec<Part>,
}

fn invalid(at: impl ToString, reason: impl ToString) -> Invalid {
    Invalid {
        at: at.to_string(),
        reason: reason.to_string(),
    }
}

/// Splits `graph` at its asynchronous edges (see the module's documentation); a graph with
/// none is the frame's whole.
pub(crate) fn split(graph: &Graph, lib: &Library) -> Result<Split, Vec<Invalid>> {
    let unsplit = || Split {
        frame: graph.clone(),
        arrivals: vec![],
        parts: vec![],
    };
    if !graph.edges.iter().any(|e| e.asynchronous) {
        return Ok(unsplit());
    }
    let index: HashMap<&str, usize> = graph
        .nodes
        .iter()
        .enumerate()
        .rev()
        .map(|(i, n)| (n.id.as_str(), i))
        .collect();
    let at = |e: &End| index.get(e.node.as_str()).copied();
    // Parts: nodes joined by edges that are not asynchronous.
    let mut parent: Vec<usize> = (0..graph.nodes.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for e in graph.edges.iter().filter(|e| !e.asynchronous) {
        if let (Some(a), Some(b)) = (at(&e.from), at(&e.to)) {
            let (a, b) = (root(&mut parent, a), root(&mut parent, b));
            parent[a] = b;
        }
    }
    let framed: HashSet<usize> = graph
        .outputs
        .iter()
        .filter_map(|(_, e)| at(e))
        .map(|n| root(&mut parent, n))
        .collect();
    let mut errors = vec![];
    // Per producer part (its root), its sources and their ports, in the order first read.
    let mut producers: Vec<(usize, Vec<Source>)> = vec![];
    for e in graph.edges.iter().filter(|e| e.asynchronous) {
        let shown = format!("{} -> {}", e.from, e.to);
        let (Some(f), Some(t)) = (at(&e.from), at(&e.to)) else {
            for end in [&e.from, &e.to] {
                if at(end).is_none() {
                    errors.push(invalid(end, format!("no node `{}`", end.node)));
                }
            }
            continue;
        };
        // A node of an unknown component is refused by the program it falls in.
        let (Some(fc), Some(tc)) = (
            lib.component(&graph.nodes[f].component),
            lib.component(&graph.nodes[t].component),
        ) else {
            continue;
        };
        let (Some(out_i), Some(inp)) = (
            fc.outputs.iter().position(|p| p.name == e.from.port),
            tc.inputs.iter().find(|p| p.name == e.to.port),
        ) else {
            for (end, ports, kind) in [
                (&e.from, &fc.outputs, "output"),
                (&e.to, &tc.inputs, "input"),
            ] {
                if !ports.iter().any(|p| p.name == end.port) {
                    let names: Vec<_> = ports.iter().map(|p| p.name).collect();
                    errors.push(invalid(
                        end,
                        format!("no {kind} `{}` (it has: {})", end.port, names.join(", ")),
                    ));
                }
            }
            continue;
        };
        let out = &fc.outputs[out_i];
        let how = fc.functions.iter().find_map(|g| {
            g.writes.iter().find_map(|w| match w {
                Write::Output { port, how } if *port == out_i => Some(*how),
                _ => None,
            })
        });
        let rf = root(&mut parent, f);
        let refused = if out.ty != inp.ty {
            Some(format!(
                "mismatched types: {} carries {}, {} takes {}",
                e.from, out.ty_name, e.to, inp.ty_name
            ))
        } else if !inp.asynchronous {
            Some(format!(
                "mismatched types: {} does not take an asynchronous edge",
                e.to
            ))
        } else if how == Some(Out::Callable) {
            Some(
                "not yet: an asynchronous edge carrying an open value (it is called in its frame)"
                    .into(),
            )
        } else if out.stored.is_none() {
            Some(format!(
                "not yet: an asynchronous edge carrying {}, which has no stored form (to hand it between threads)",
                out.ty_name
            ))
        } else if framed.contains(&rf) {
            Some(format!(
                "not yet: {} is joined to the graph's outputs by other edges, so its producer would be the frame, which never waits",
                e.from.node
            ))
        } else {
            None
        };
        if let Some(reason) = refused {
            errors.push(invalid(shown, reason));
            continue;
        }
        let k = match producers.iter().position(|(r, _)| *r == rf) {
            Some(k) => k,
            None => {
                producers.push((rf, vec![]));
                producers.len() - 1
            }
        };
        let sources = &mut producers[k].1;
        let s = match sources.iter().position(|(n, ..)| *n == e.from.node) {
            Some(s) => s,
            None => {
                sources.push((e.from.node.clone(), vec![], vec![]));
                sources.len() - 1
            }
        };
        let (_, ports, outs) = &mut sources[s];
        if !ports.iter().any(|p| p.name == out.name) {
            ports.push(out.clone());
            // A value handed on whole: emitted items stay emitted, anything else is one value.
            outs.push(if how == Some(Out::Emit) {
                Out::Emit
            } else {
                Out::One
            });
        }
    }
    for e in graph.edges.iter().filter(|e| e.asynchronous) {
        if let Some(t) = at(&e.to)
            && producers.iter().any(|(r, _)| *r == root(&mut parent, t))
        {
            errors.push(invalid(
                format!("{} -> {}", e.from, e.to),
                "not yet: an asynchronous edge into a producer (only the frame takes them)",
            ));
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let part_of: Vec<Option<usize>> = (0..graph.nodes.len())
        .map(|n| {
            let r = root(&mut parent, n);
            producers.iter().position(|(p, _)| *p == r)
        })
        .collect();
    let in_part = |e: &End| at(e).and_then(|n| part_of[n]);
    let mut frame = Graph {
        kernels: graph.kernels.clone(),
        nodes: vec![],
        edges: vec![],
        outputs: graph.outputs.clone(),
    };
    let mut parts: Vec<Part> = producers
        .iter()
        .map(|(_, sources)| Part {
            graph: Graph {
                kernels: graph.kernels.clone(),
                ..Graph::default()
            },
            sources: sources
                .iter()
                .map(|(n, ports, _)| {
                    (
                        n.clone(),
                        ports.iter().map(|p| p.name.to_string()).collect(),
                    )
                })
                .collect(),
            shared: Arc::default(),
        })
        .collect();
    for (n, spec) in graph.nodes.iter().enumerate() {
        match part_of[n] {
            Some(k) => parts[k].graph.nodes.push(spec.clone()),
            None => frame.nodes.push(spec.clone()),
        }
    }
    let mut arrivals = vec![];
    for (k, (_, sources)) in producers.into_iter().enumerate() {
        for (node, ports, outs) in sources {
            for p in &ports {
                parts[k].graph.outputs.push((
                    format!("{node}.{}", p.name),
                    End {
                        node: node.clone(),
                        port: p.name.into(),
                    },
                ));
            }
            frame.nodes.push(NodeSpec {
                id: node.clone(),
                component: String::new(),
                knobs: vec![],
                kernel: None,
                api: None,
                on: vec![],
            });
            arrivals.push(Arrival {
                node,
                ports,
                outs,
                shared: parts[k].shared.clone(),
            });
        }
    }
    for e in &graph.edges {
        match (e.asynchronous, in_part(&e.from)) {
            (false, Some(k)) => parts[k].graph.edges.push(e.clone()),
            _ => frame.edges.push(e.clone()),
        }
    }
    Ok(Split {
        frame,
        arrivals,
        parts,
    })
}

impl Split {
    /// Starts every producer on a thread of its own, its program compiled there; every
    /// problem any of them found if one did not compile.
    pub(crate) fn start(
        self,
        lib: &Library,
        options: Options,
    ) -> Result<Vec<Producer>, Vec<Invalid>> {
        let mut producers = vec![];
        let mut errors = vec![];
        for part in self.parts {
            match start(part, lib.clone(), options) {
                Ok(p) => producers.push(p),
                Err(e) => errors.extend(e),
            }
        }
        if errors.is_empty() {
            Ok(producers)
        } else {
            Err(errors)
        }
    }
}

/// Starts one producer: its program compiled on its thread, then frame after frame, each
/// started once the frame took the last values.
fn start(part: Part, lib: Library, options: Options) -> Result<Producer, Vec<Invalid>> {
    let Part {
        graph,
        sources,
        shared,
    } = part;
    let nodes: HashSet<String> = graph.nodes.iter().map(|n| n.id.clone()).collect();
    let name = format!(
        "producer of {}",
        sources
            .iter()
            .map(|(n, _)| n.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );
    let (tell, compiled) = mpsc::channel::<Result<Vec<EdgeShown>, Vec<Invalid>>>();
    let line = shared.clone();
    let thread = std::thread::Builder::new()
        .name(name.clone())
        .spawn(move || {
            let mut program = match Program::compile_with(&graph, &lib, options) {
                Ok(p) => {
                    let _ = tell.send(Ok(p.edges().to_vec()));
                    p
                }
                Err(e) => {
                    let _ = tell.send(Err(e));
                    return;
                }
            };
            let run = catch_unwind(AssertUnwindSafe(|| produce(&mut program, &line, &sources)));
            if let Err(panic) = run {
                line.lock().failed = Some(Failure {
                    at: "the producer's thread".into(),
                    reason: format!("panicked: {}", panic_text(&*panic)),
                });
            }
        })
        .map_err(|e| vec![invalid(&name, format!("its thread could not start: {e}"))])?;
    match compiled.recv() {
        Ok(Ok(edges)) => Ok(Producer {
            nodes,
            shared,
            thread: Some(thread),
            edges,
        }),
        Ok(Err(e)) => {
            let _ = thread.join();
            Err(e)
        }
        Err(_) => {
            let _ = thread.join();
            Err(vec![invalid(&name, "its thread ended while compiling")])
        }
    }
}

/// The producer's loop: knob changes between frames; a frame once the frame's size is known
/// and every value of the last was taken; until told to stop or failed.
fn produce(program: &mut Program, shared: &Shared, sources: &[(String, Vec<String>)]) {
    let mut line = shared.lock();
    loop {
        if let Some((node, knob, value, tell)) = line.knobs.pop_front() {
            drop(line);
            let _ = tell.send(program.set_knob(&node, &knob, value));
            line = shared.lock();
            continue;
        }
        if line.stop {
            return;
        }
        let ready = line.failed.is_none()
            && line.screen.is_some()
            && sources.iter().all(|(n, _)| !line.boxes.contains_key(n));
        let Some(screen) = line.screen.filter(|_| ready) else {
            line = shared.wake.wait(line).unwrap_or_else(|e| e.into_inner());
            continue;
        };
        drop(line);
        let out = program.frame_stored(screen);
        line = shared.lock();
        match out {
            Ok(values) => {
                for (node, ports) in sources {
                    let words = ports
                        .iter()
                        .map(|p| {
                            let name = format!("{node}.{p}");
                            values
                                .iter()
                                .find(|(n, ..)| *n == name)
                                .map(|(_, w, _)| w.clone())
                                .expect("every asynchronous output is stored")
                        })
                        .collect();
                    line.boxes.insert(node.clone(), words);
                }
            }
            Err(f) => line.failed = Some(f),
        }
    }
}
