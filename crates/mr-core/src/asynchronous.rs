//! Asynchronous edges: values arriving at times not known in advance, the frame never waiting.
//!
//! An edge marked `async` splits the graph into parts joined by the other edges. Its producer
//! is the part joined to its source; that part runs as a program of its own on a thread of its
//! own, run after run at its own pace, each run finishing one value of every asynchronous
//! output it has. The rest (the parts holding the graph's outputs, and any part feeding no
//! asynchronous edge) is the frame. Every part reading an asynchronous edge, the frame or a
//! producer alike, holds where the source node was a node of the system's own with the same id
//! and outputs ([`Arrival`]), whose one function hands on, once a run of that part's program,
//! the values the producer finished since, in their stored form: each value in exactly one run
//! of each reading part, oldest first; the empty value of its type in a run in which none
//! arrived. How many finished values may wait is a knob of each asynchronous edge, `waiting`
//! ([`KNOBS`]): a producer starts its next run only while, for every edge from it, fewer values
//! than that wait for the part reading it (several edges from one source into one part share the
//! values waiting, so the smallest holds). By default that is one: the producer is never more
//! than one value ahead and nothing queues. Producers so feed
//! producers to any depth, in chains and trees; the program holding the frame owns every
//! producer's thread, and dropping it stops them all.
//!
//! The input taking an asynchronous edge must declare it ([`crate::Port::asynchronous`]);
//! binding one to any other is a type mismatch. A producer that fails gives its failure to the
//! parts reading it (their programs fail, as for a crash in them), and so on to the frame. A
//! knob of a producer's node, at any depth, is changed on that producer's thread, between two
//! of its runs; the values already waiting still arrive.
//!
//! Not yet: an asynchronous edge carrying an open value or a type with no stored form, one
//! whose producer is joined to the graph's outputs by other edges (the frame would have to
//! wait for its own producer), and a cycle of producers through asynchronous edges only (each
//! would wait for the next to take its last value before running, and that one for it).
use std::{
    collections::{HashMap, HashSet, VecDeque},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, Condvar, Mutex, MutexGuard, mpsc},
    thread::JoinHandle,
};

use crate::{
    Component, Domain, DynNode, FnDecl, Io, Library, Port, Role, Screen, Stored,
    compile::{EdgeShown, Failure, Invalid, Options, Program, panic_text},
    gate::Gate,
    graph::{EdgeSpec, End, Graph, NodeSpec},
    model::{KnobDecl, Out, Write},
};

/// The knobs an asynchronous edge has.
pub(crate) const KNOBS: &[KnobDecl] = &[KnobDecl {
    name: "waiting",
    default: 1.0,
    doc: "how many finished values may wait on the edge (a whole number from 1, or inf)",
    modes: &[],
}];

/// How many finished values may wait on asynchronous edge `e` (`None`: any number), or why
/// what it says is no such number.
pub(crate) fn waiting(e: &EdgeSpec) -> Result<Option<u64>, String> {
    let v = e.knob("waiting").ok_or("not an asynchronous edge")?;
    if v == f64::INFINITY {
        Ok(None)
    } else if v >= 1.0 && v.fract() == 0.0 {
        Ok(Some(v as u64))
    } else {
        Err(format!(
            "knob `waiting` is how many finished values may wait: a whole number from 1, or inf, not {v}"
        ))
    }
}

/// A knob change for a producer's node: node, knob, value, and where the answer goes.
type KnobChange = (String, String, f64, mpsc::Sender<Result<(), String>>);

/// A part reading an asynchronous edge: the frame, or the producer of that index.
type Reader = Option<usize>;

/// What a producer and the parts reading it share.
#[derive(Default)]
struct Line {
    /// The frame's size, once the frame ran; the producer runs at the latest.
    screen: Option<Screen>,
    /// Per source node and part reading it, what waits for that part.
    queues: HashMap<(String, Reader), Queue>,
    knobs: VecDeque<KnobChange>,
    failed: Option<Failure>,
    stop: bool,
}

/// The values of a source node waiting for one part reading it.
struct Queue {
    /// Per value the producer finished and the part has not taken, oldest first: its
    /// asynchronous outputs, in their stored form.
    values: VecDeque<Vec<Vec<u32>>>,
    /// The producer runs only while fewer values than this wait here.
    most: Option<u64>,
    /// How many the part took so far.
    taken: u64,
}

impl Queue {
    fn has_room(&self) -> bool {
        self.most.is_none_or(|most| (self.values.len() as u64) < most)
    }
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

/// The line of a producer some program reads, as that program sees it.
pub(crate) struct Feed(Arc<Shared>);

impl Feed {
    /// Gives the producer the size its reader runs at; its failure, if it failed.
    pub(crate) fn frame(&self, screen: Screen) -> Option<Failure> {
        let mut line = self.0.lock();
        if line.screen != Some(screen) {
            line.screen = Some(screen);
            self.0.wake.notify_all();
        }
        line.failed.clone()
    }
}

/// The producers a program holding these arriving nodes reads, each once.
pub(crate) fn feeds(arrivals: &[Arrival]) -> Vec<Feed> {
    let mut feeds: Vec<Feed> = vec![];
    for a in arrivals {
        if !feeds.iter().any(|f| Arc::ptr_eq(&f.0, &a.shared)) {
            feeds.push(Feed(a.shared.clone()));
        }
    }
    feeds
}

/// A producer's node as a part reading it sees it: the system's node handing on what arrived.
pub(crate) struct Arrival {
    pub(crate) node: String,
    ports: Vec<Port>,
    outs: Vec<Out>,
    shared: Arc<Shared>,
    reader: Reader,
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
            reader: self.reader,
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
    reader: Reader,
    stored: Vec<Stored>,
    shared: Arc<Shared>,
}

impl DynNode for Receiver {
    fn call(&mut self, _: usize, io: &mut Io) {
        let arrived = {
            let mut line = self.shared.lock();
            let queue = line
                .queues
                .get_mut(&(self.node.clone(), self.reader))
                .expect("made with the arriving node");
            let value = queue.values.pop_front();
            if value.is_some() {
                queue.taken += 1;
                self.shared.wake.notify_all();
            }
            value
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

    /// Per source node, the values every part reading it took so far.
    pub(crate) fn arrived(&self) -> Vec<(String, u64)> {
        let line = self.shared.lock();
        let mut taken: HashMap<&str, u64> = HashMap::new();
        for ((node, _), queue) in &line.queues {
            let least = taken.entry(node).or_insert(queue.taken);
            *least = (*least).min(queue.taken);
        }
        taken
            .into_iter()
            .filter(|&(_, k)| k > 0)
            .map(|(n, k)| (n.to_string(), k))
            .collect()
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

/// A source node read asynchronously as its producer gives it: its id, its outputs read so
/// (by name) and the parts reading it.
type Given = (String, Vec<String>, Vec<Reader>);

/// A producer's part of the graph, before its thread starts.
struct Part {
    /// Its graph: the sources of the producers it reads replaced by arriving nodes.
    graph: Graph,
    arrivals: Vec<Arrival>,
    sources: Vec<Given>,
    shared: Arc<Shared>,
}

/// A source node read asynchronously: its id, the outputs read so and how each is written,
/// and the parts reading it.
type Source = (String, Vec<Port>, Vec<Out>, Vec<(Reader, Option<u64>)>);

/// An asynchronous edge run: its index, the roots of its source's and its reader's parts, its
/// output port, how that output is written and how many values may wait on it.
type Crossing = (usize, usize, usize, Port, Option<Out>, Option<u64>);

/// A graph split at its asynchronous edges.
pub(crate) struct Split {
    /// The frame's graph: the sources of the producers it reads replaced by arriving nodes.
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
pub(crate) fn split(graph: &Graph, lib: &Library, gates: &[Gate], inputs: &[crate::input::Input]) -> Result<Split, Vec<Invalid>> {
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
    let mut taken: Vec<Crossing> = vec![];
    for (i, e) in graph.edges.iter().enumerate().filter(|(_, e)| e.asynchronous) {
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
        let component = |n: &NodeSpec| match (gates.iter().find(|g| g.node == n.id), inputs.iter().find(|i| i.node == n.id)) {
            (Some(g), _) => Some(g.component(lib)),
            (_, Some(i)) => Some(i.component(lib)),
            _ => lib.component(&n.component),
        };
        let (Some(fc), Some(tc)) = (component(&graph.nodes[f]), component(&graph.nodes[t])) else {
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
        match (refused, waiting(e)) {
            (Some(reason), _) | (None, Err(reason)) => errors.push(invalid(shown, reason)),
            (None, Ok(most)) => taken.push((i, rf, root(&mut parent, t), out.clone(), how, most)),
        }
    }
    // The producer parts (their roots), in the order first read.
    let mut roots: Vec<usize> = vec![];
    for &(_, rf, ..) in &taken {
        if !roots.contains(&rf) {
            roots.push(rf);
        }
    }
    let reader = |rt: usize| roots.iter().position(|&r| r == rt);
    // A producer waits for the producers reading it: one on a cycle of such waits never runs.
    let reads: Vec<(usize, usize)> = taken
        .iter()
        .filter_map(|&(_, rf, rt, ..)| Some((reader(rf)?, reader(rt)?)))
        .collect();
    let reaches = |from: usize, to: usize| {
        let (mut seen, mut next) = (HashSet::from([from]), vec![from]);
        while let Some(k) = next.pop() {
            for &(a, b) in &reads {
                if a == k && seen.insert(b) {
                    next.push(b);
                }
            }
        }
        seen.contains(&to)
    };
    for &(i, rf, rt, ..) in &taken {
        if let (Some(a), Some(b)) = (reader(rf), reader(rt))
            && (a == b || reaches(b, a))
        {
            let e = &graph.edges[i];
            errors.push(invalid(
                format!("{} -> {}", e.from, e.to),
                "not yet: a cycle of producers through asynchronous edges only (each would wait for the next to take its last value)",
            ));
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    // Per producer, its sources: their ports, how each is written, the parts reading them.
    let mut producers: Vec<Vec<Source>> = roots.iter().map(|_| vec![]).collect();
    for (i, rf, rt, out, how, most) in taken {
        let e = &graph.edges[i];
        let sources = &mut producers[reader(rf).expect("a producer")];
        let s = match sources.iter().position(|(n, ..)| *n == e.from.node) {
            Some(s) => s,
            None => {
                sources.push((e.from.node.clone(), vec![], vec![], vec![]));
                sources.len() - 1
            }
        };
        let (_, ports, outs, readers) = &mut sources[s];
        if !ports.iter().any(|p| p.name == out.name) {
            // A value handed on whole: emitted items stay emitted, anything else is one value.
            outs.push(if how == Some(Out::Emit) {
                Out::Emit
            } else {
                Out::One
            });
            ports.push(out);
        }
        match readers.iter_mut().find(|(r, _)| *r == reader(rt)) {
            // The edges share the values waiting: the smallest bound holds (`None`: none).
            Some((_, held)) => *held = [*held, most].into_iter().flatten().min(),
            None => readers.push((reader(rt), most)),
        }
    }
    let part_of: Vec<Reader> = (0..graph.nodes.len())
        .map(|n| reader(root(&mut parent, n)))
        .collect();
    let in_part = |e: &End| at(e).and_then(|n| part_of[n]);
    let mut frame = Graph {
        kernels: graph.kernels.clone(),
        outputs: graph.outputs.clone(),
        ..Graph::default()
    };
    let mut frame_arrivals = vec![];
    let mut parts: Vec<Part> = producers
        .iter()
        .map(|sources| Part {
            graph: Graph {
                kernels: graph.kernels.clone(),
                ..Graph::default()
            },
            arrivals: vec![],
            sources: sources
                .iter()
                .map(|(n, ports, _, readers)| {
                    (
                        n.clone(),
                        ports.iter().map(|p| p.name.to_string()).collect(),
                        readers.iter().map(|&(r, _)| r).collect(),
                    )
                })
                .collect(),
            shared: Arc::default(),
        })
        .collect();
    for (n, spec) in graph.nodes.iter().enumerate() {
        match part_of[n] {
            Some(_) if inputs.iter().any(|i| i.node == spec.id) => errors.push(invalid(
                &spec.id,
                "not yet: an input node read by an asynchronous producer (only the frame's part reads inputs)",
            )),
            Some(k) => parts[k].graph.nodes.push(spec.clone()),
            None => frame.nodes.push(spec.clone()),
        }
    }
    for (k, sources) in producers.into_iter().enumerate() {
        let shared = parts[k].shared.clone();
        for (node, ports, outs, readers) in sources {
            for p in &ports {
                parts[k].graph.outputs.push((
                    format!("{node}.{}", p.name),
                    End {
                        node: node.clone(),
                        port: p.name.into(),
                    },
                ));
            }
            for (r, most) in readers {
                let queue = Queue {
                    values: VecDeque::new(),
                    most,
                    taken: 0,
                };
                shared.lock().queues.insert((node.clone(), r), queue);
                let (into, arrivals) = match r {
                    Some(j) => {
                        let part = &mut parts[j];
                        (&mut part.graph, &mut part.arrivals)
                    }
                    None => (&mut frame, &mut frame_arrivals),
                };
                into.nodes.push(NodeSpec {
                    id: node.clone(),
                    component: String::new(),
                    knobs: vec![],
                    kernel: None,
                    api: None,
                    on: vec![],
                });
                arrivals.push(Arrival {
                    node: node.clone(),
                    ports: ports.clone(),
                    outs: outs.clone(),
                    shared: shared.clone(),
                    reader: r,
                });
            }
        }
    }
    // An edge falls in the part of its source, an asynchronous one in the part reading it.
    for e in &graph.edges {
        let end = if e.asynchronous { &e.to } else { &e.from };
        match in_part(end) {
            Some(k) => parts[k].graph.edges.push(e.clone()),
            None => frame.edges.push(e.clone()),
        }
    }
    Ok(Split {
        frame,
        arrivals: frame_arrivals,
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
        gates: &[Gate],
    ) -> Result<Vec<Producer>, Vec<Invalid>> {
        let mut producers = vec![];
        let mut errors = vec![];
        for part in self.parts {
            match start(part, lib.clone(), options, gates.to_vec()) {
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

/// Starts one producer: its program compiled on its thread, then run after run, each started
/// while every part reading it has room for its values.
fn start(
    part: Part,
    lib: Library,
    options: Options,
    gates: Vec<Gate>,
) -> Result<Producer, Vec<Invalid>> {
    let Part {
        graph,
        arrivals,
        sources,
        shared,
    } = part;
    // Its own nodes, not the arriving ones standing for the producers it reads.
    let nodes: HashSet<String> = graph
        .nodes
        .iter()
        .map(|n| n.id.clone())
        .filter(|id| !arrivals.iter().any(|a| a.node == *id))
        .collect();
    let name = format!(
        "producer of {}",
        sources
            .iter()
            .map(|(n, ..)| n.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );
    let (tell, compiled) = mpsc::channel::<Result<Vec<EdgeShown>, Vec<Invalid>>>();
    let line = shared.clone();
    let thread = std::thread::Builder::new()
        .name(name.clone())
        .spawn(move || {
            let compiled = catch_unwind(AssertUnwindSafe(|| {
                Program::compile_unguarded(&graph, &lib, options, &arrivals, &gates, &[])
            }))
            .unwrap_or_else(|panic| {
                Err(vec![invalid(
                    "the compiler",
                    format!("panicked: {}", panic_text(&*panic)),
                )])
            });
            let mut program = match compiled {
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

/// The producer's loop: knob changes between runs; a run once its readers' size is known and
/// while fewer values than may wait do wait for each part reading it; until told to stop or
/// failed.
/// Its program reads the producers it takes values from as the frame does.
fn produce(program: &mut Program, shared: &Shared, sources: &[Given]) {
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
        let room = line.queues.values().all(Queue::has_room);
        let ready = line.failed.is_none() && line.screen.is_some() && room;
        let Some(screen) = line.screen.filter(|_| ready) else {
            line = shared.wake.wait(line).unwrap_or_else(|e| e.into_inner());
            continue;
        };
        drop(line);
        let out = program.frame_stored(screen);
        line = shared.lock();
        match out {
            Ok(values) => {
                for (node, ports, readers) in sources {
                    let words: Vec<Vec<u32>> = ports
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
                    for r in readers {
                        let queue = line.queues.get_mut(&(node.clone(), *r));
                        queue.expect("made with the producer").values.push_back(words.clone());
                    }
                }
            }
            Err(f) => line.failed = Some(f),
        }
    }
}
