//! Asynchronous edges: values arriving at times not known in advance, the frame never waiting.
//!
//! An edge marked `async` splits the graph into parts joined by the other edges. Its producer
//! is the part joined to its source; that part runs as a program of its own on a thread of its
//! own, run after run at its own pace, each run finishing one value of every asynchronous
//! output it has. The rest (the parts holding the graph's outputs, and any part feeding no
//! asynchronous edge of another part) is the frame. Every part reading an asynchronous edge of
//! another program, the frame or a producer alike, holds where the source node was a node of
//! the system's own with the same id and outputs ([`Arrival`]), whose one function hands on,
//! once a run of that part's program, the value it took when the run started: the oldest the
//! producer finished and the part had not taken, in its stored form, so each value in exactly
//! one run of each reading part, oldest first; the empty value of its type in a run in which
//! none had arrived. An edge whose source the reading program runs itself (the frame feeding
//! the frame, a producer feeding itself) is a late edge of that program: each value its source
//! finishes reaches the input in the program's next run, the empty value in its first.
//!
//! How many finished values may wait is a knob of each asynchronous edge, `waiting`
//! ([`KNOBS`]): a producer starts its next run only while, for every edge from it, fewer values
//! than that wait for the part reading it (several edges from one source into one part share the
//! values waiting, so the smallest holds). By default that is one: the producer is never more
//! than one value ahead and nothing queues. Producers so feed
//! producers to any depth, in chains, trees and cycles; on a cycle (a producer reading,
//! through asynchronous edges only, a producer reading it), a producer starts its next run
//! whatever waits for the producers on its cycle, and gives what it finished once there is
//! room: a reading producer takes a value when it starts a run (none in its first), so
//! neither waits for the other. The program holding the frame owns every producer's thread,
//! and dropping it stops them all. An input node in a producer's part is set by the caller as in the frame; the
//! value reaches the producer's next run.
//!
//! Where the frame is the source and a producer the reader, the frame never waits: after each
//! frame its value joins those waiting for the producer, and when as many as the edge's knob
//! lets wait are waiting untaken, the frame's newest value replaces the oldest of them; how
//! many were replaced is counted ([`Program::replaced`]). With `waiting=inf` none is. A part
//! made only of input nodes runs nothing: the caller is its producer, each value it sets
//! joining the values waiting for each part reading it in the same way, the caller never
//! waiting. A part made only of gates is an asynchronous node with an asynchronous input (the
//! gates of an asynchronous edge, [`crate::gate`]): it runs only when a value waits for it (or
//! what it reads failed), each value crossing once, in order; a value joining what it reads
//! wakes it, and the producers it reads start once it is started.
//!
//! A group read asynchronously ([`crate::groups`]) arrives whole: the nodes its joining part
//! joins are one part, as are the gates its joined value passes into one reader, so its members
//! are of one run, given and taken together. One joining input nodes alone is refused: the
//! caller sets them one at a time.
//!
//! The input taking an asynchronous edge must declare it ([`crate::Port::asynchronous`]);
//! binding one to any other is a type mismatch. A producer that fails gives its failure to the
//! parts reading it (their programs fail, as for a crash in them), and so on to the frame. A
//! knob of a producer's node, at any depth, is changed on that producer's thread, between two
//! of its runs; the values already waiting still arrive, as they were made (open functions
//! with the knobs their nodes' state was made with, which cross beside it).
//!
//! A type with neither an empty value nor a stored form, or open functions whose type states
//! no empty value, is a type mismatch on an asynchronous edge, as on a late one.
//!
//! Open functions cross as the state of the nodes they are made over ([`closure`]: the source
//! and every node they call, at any depth): the producer hands on those nodes' state words as
//! they stand when its run ends ([`Program::closure_words`]), and the reading program makes
//! the same nodes again from the library, their open functions only, giving them the words
//! that arrived at the start of each run; with none, the empty value of the type. A stored
//! value those functions read is part of that state: its stored words follow the nodes', once
//! however many of them read it, and the reading program gives it to them as it arrived. The
//! words are the same however they travel, so a gate can carry them as any stored value.
//! Open functions they call through a late edge are called as the sending program holds them
//! (over its source's state as the frame before ended), through an asynchronous edge as they
//! arrived there: those nodes made again cross too, and whether each such call holds its
//! type's empty value crosses after the stored values, so the reading program calls what the
//! sender would have called when it sent them.
//!
//! Not yet: the nodes made again follow a knob changed on the producer's node only when the
//! program is compiled anew.
use std::{
    any::TypeId,
    collections::{HashMap, HashSet, VecDeque},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Condvar, Mutex, MutexGuard, Weak,
        mpsc,
    },
    thread::JoinHandle,
};

use crate::{
    Component, Domain, DynNode, FnDecl, Io, Library, Port, Stored,
    check::Stated,
    compile::{Checked, EdgeShown, Engine, Failure, Invalid, Make, Mapping, Options, Program, panic_text, plan_nodes},
    input::InputElement,
    gate::Gate,
    graph::{EdgeSpec, End, Graph, NodeSpec},
    model::{KnobDecl, Out, Write},
};

/// The knobs an asynchronous edge has.
pub(crate) const KNOBS: &[KnobDecl] = &[KnobDecl {
    name: "waiting",
    default: 1.0,
    doc: "how many finished values may wait on the edge (a whole number from 1, or inf)",
    ..KnobDecl::NONE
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

/// A change asked of a producer's program between two of its runs.
enum Change {
    /// Node, knob, value.
    Knob(String, String, f64),
    /// A knob of another program's node, its code tried with the value ([`Program::try_knob`]).
    TryKnob(String, String, f64),
    /// An input node's value, in its stored form.
    Input(String, InputElement, Arc<[u32]>),
    /// An input node, a field of its value, the field's value.
    Field(String, String, f64),
    /// The program compiled anew from its part as given (the same nodes, other observations),
    /// made ready to take over and kept beside the one running; its edges as compiled answered
    /// where told.
    Remake(Box<Remade>, mpsc::Sender<Result<Vec<EdgeShown>, Vec<Invalid>>>),
    /// The program compiled anew takes over what runs (or is dropped, the running one staying).
    TakeOver(bool),
}

/// A producer's part as compiled anew: its graph, arriving nodes and sources, the gates and
/// input nodes as they now hold, and the sources whose values hold other parts than before.
pub(crate) struct Remade {
    graph: Graph,
    arrivals: Vec<Arrival>,
    sources: Vec<Given>,
    gates: Vec<Gate>,
    inputs: Vec<crate::input::Input>,
    changed: HashSet<String>,
    /// What makes its program, checked in the gathering of the graph's refusals; taken once.
    make: Option<Make>,
}

/// A change and where its answer goes.
type Asked = (Change, mpsc::Sender<Result<(), String>>);

/// The producers of a program ([`Program::asked_in_runs`]).
pub struct AskedInRuns(Vec<Arc<Shared>>);

impl AskedInRuns {
    /// How many changes (a knob, an input, a compiling anew) were asked of them so far while a
    /// run of theirs was under way: each counted once it waits for that run to end.
    pub fn count(&self) -> u64 {
        self.0.iter().map(|s| s.lock().asked_in_runs).sum()
    }
}

/// [`AskedInRuns`] of `producers`.
pub(crate) fn asked_in_runs(producers: &[Producer]) -> AskedInRuns {
    AskedInRuns(producers.iter().map(|p| p.shared.clone()).collect())
}

/// A part reading an asynchronous edge: the frame, or the producer of that index.
type Reader = Option<usize>;

/// What a producer and the parts reading it share.
#[derive(Default)]
struct Line {
    /// Whether the frame ran; the producer runs only from then.
    started: bool,
    /// Per source node and part reading it, what waits for that part.
    queues: HashMap<(String, Reader), Queue>,
    changes: VecDeque<Asked>,
    failed: Option<Failure>,
    stop: bool,
    /// Programs are being compiled anew: the producer runs nothing and gives nothing.
    paused: bool,
    /// The producer waits and nothing woke it since it began to ([`Shared::rouse`]): it runs
    /// nothing until something changes for it.
    asleep: bool,
    /// A run of the producer is under way.
    running: bool,
    /// Changes asked of the producer while a run of its was under way.
    asked_in_runs: u64,
}

impl Line {
    /// A change was just asked of the producer: counted where it waits for a run to end.
    fn asked(&mut self) {
        if self.running {
            self.asked_in_runs += 1;
        }
    }
}

/// The producers of a running program made to wait ([`Line::paused`]) until dropped.
pub(crate) struct Paused(Vec<Arc<Shared>>);

impl Paused {
    fn new(producers: &[Producer]) -> Paused {
        let lines: Vec<Arc<Shared>> = producers.iter().map(|p| p.shared.clone()).collect();
        lines.iter().for_each(|s| s.lock().paused = true);
        Paused(lines)
    }
}

impl Drop for Paused {
    fn drop(&mut self) {
        for s in &self.0 {
            let mut line = s.lock();
            line.paused = false;
            s.rouse(&mut line);
        }
    }
}

/// What a source's values are made of, per output read asynchronously: its type and, for open
/// functions, what the ports of the nodes they are made over hold ([`crate::parts`]).
type Carries = Vec<(TypeId, Vec<crate::parts::Held>)>;

fn carries(ports: &[Port], closures: &[Option<Closure>]) -> Carries {
    let over = |c: &Option<Closure>| c.iter().flat_map(|c| &c.nodes).map(|n| n.held.clone()).collect();
    ports.iter().zip(closures).map(|(p, c)| (p.ty, over(c))).collect()
}

/// One output of a source handed on: its stored form and, when its writer wrote it over a
/// grid, that grid's width and height.
pub(crate) type Words = (Arc<[u32]>, Option<[u32; 2]>);

/// The values of a source node waiting for one part reading it.
#[derive(Clone)]
struct Queue {
    /// Per value the producer finished and the part has not taken, oldest first: its
    /// asynchronous outputs, in their stored form.
    values: VecDeque<Vec<Words>>,
    /// What they are made of.
    carries: Carries,
    /// The producer runs only while fewer values than this wait here.
    most: Option<u64>,
    /// How many the part took so far.
    taken: u64,
    /// How many were replaced untaken by a newer value (only where the frame gives them).
    replaced: u64,
    /// The value the part took when its run started, until its arriving node hands it on.
    held: Option<Vec<Words>>,
    /// The part reading it is a producer the producer reaches back through asynchronous edges:
    /// the producer starts a run whatever waits here, and gives the value it finished once
    /// there is room (its reader takes one whenever it starts a run, never waiting for it).
    in_cycle: bool,
    /// The part reading it started a run (on a cycle, its first run reads the empty value).
    started: bool,
    /// An observed edge's values for the frame's caller: they never hold the producer, the
    /// newest replacing the oldest where as many as may wait are waiting.
    observed: bool,
    /// The node its values are reported under: the source of the edge as drawn (a gate's
    /// values: its edge's source, [`Graph::gated`]).
    shown: String,
    /// Read by a part made only of gates: what that part took has not yet arrived at the
    /// edge's reader, so is reported as no arrival.
    to_gates: bool,
}

impl Queue {
    fn has_room(&self) -> bool {
        self.most.is_none_or(|most| (self.values.len() as u64) < most)
    }

    /// Whether the producer may give its next value here: there is room, or the queue never
    /// holds it.
    fn takes(&self) -> bool {
        self.observed || self.has_room()
    }
}

#[derive(Default)]
struct Shared {
    line: Mutex<Line>,
    wake: Condvar,
    /// The lines of the producers reading it that run only on a value arriving: woken when a
    /// value joins its queues.
    readers: Mutex<Vec<Weak<Shared>>>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Line> {
        self.line.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Wakes the producer, `line` its line locked: something changed for it.
    fn rouse(&self, line: &mut Line) {
        line.asleep = false;
        self.wake.notify_all();
    }

    /// The producer waits on its line, until roused.
    fn sleep<'a>(&self, mut line: MutexGuard<'a, Line>) -> MutexGuard<'a, Line> {
        line.asleep = true;
        self.wake.wait(line).unwrap_or_else(|e| e.into_inner())
    }

    /// `reader` is woken when a value joins this line's queues.
    fn read_by(&self, reader: &Arc<Shared>) {
        let mut readers = self.readers.lock().unwrap_or_else(|e| e.into_inner());
        readers.retain(|r| r.strong_count() > 0);
        if !readers.iter().any(|r| std::ptr::eq(r.as_ptr(), Arc::as_ptr(reader))) {
            readers.push(Arc::downgrade(reader));
        }
    }

    /// A value joined its queues: wakes the producers reading it that wait for one. Called
    /// with its own line unlocked (a reader's thread locks its line, then this one).
    fn joined(&self) {
        let readers: Vec<Arc<Shared>> = self.readers.lock().unwrap_or_else(|e| e.into_inner()).iter().filter_map(Weak::upgrade).collect();
        for r in readers {
            r.rouse(&mut r.lock());
        }
    }

    /// Per source node as drawn, the values every part reading it took so far (a part made
    /// only of gates is not the edge's reader: its gates hand the values on; an observation is
    /// an output of the frame, no edge's queue).
    fn arrived(&self) -> Vec<(String, u64)> {
        self.per_node(|q| (!q.to_gates).then_some(q.taken), u64::min)
    }

    /// Per source node as drawn ([`Queue::shown`]) with any queue of an edge `of` counts, `of`
    /// each such queue joined over the parts reading it by `join` (nodes at zero too: the
    /// program joins them over its producers, [`Program::arrived`]). An observation's queue is
    /// left out: it holds an output of the frame, which no edge as drawn reads.
    fn per_node(&self, of: impl Fn(&Queue) -> Option<u64>, join: impl Fn(u64, u64) -> u64) -> Vec<(String, u64)> {
        let line = self.lock();
        let mut per: HashMap<&str, u64> = HashMap::new();
        for queue in line.queues.values().filter(|q| !q.observed) {
            let Some(n) = of(queue) else { continue };
            let k = per.entry(&queue.shown).or_insert(n);
            *k = join(*k, n);
        }
        per.into_iter().map(|(n, k)| (n.to_string(), k)).collect()
    }
}

/// The frame as the producer of the producers reading it: what its runs give them.
pub(crate) struct Gives {
    shared: Arc<Shared>,
    /// Its source nodes read by producers: id, what it hands on per output read so (stored:
    /// the name among the frame's outputs, [`given_name`]), the producers reading it.
    sources: Vec<Given>,
}

/// The name under which the frame's program keeps output `port` of `node` that a producer
/// reads: no name of the graph's outputs, which are words.
pub(crate) fn given_name(node: &str, port: &str) -> String {
    format!("given {node}.{port}")
}

impl Gives {
    /// Whether `node` is one of its sources.
    pub(crate) fn gives(&self, node: &str) -> bool {
        self.sources.iter().any(|(n, ..)| n == node)
    }

    /// The names of the frame's outputs it gives.
    pub(crate) fn names(&self) -> impl Iterator<Item = &String> {
        self.sources.iter().flat_map(|(_, gifts, _)| gifts).filter_map(|g| match g {
            Gift::Stored(name) => Some(name),
            Gift::Open(..) => None,
        })
    }

    /// After a frame: per source, the words of each output it gives ([`Gift`]) join the values
    /// waiting for each producer reading it; where as many as may wait are waiting, they
    /// replace the oldest, counted. The frame never waits.
    pub(crate) fn give(&self, mut words: impl FnMut(&Gift) -> Words) {
        let values: Vec<Vec<Words>> = self
            .sources
            .iter()
            .map(|(_, gifts, _)| gifts.iter().map(&mut words).collect())
            .collect();
        let mut line = self.shared.lock();
        for ((node, _, readers), value) in self.sources.iter().zip(values) {
            for r in readers {
                let queue = line.queues.get_mut(&(node.clone(), *r)).expect("made with the frame's gives");
                if !queue.has_room() {
                    queue.values.pop_front();
                    queue.replaced += 1;
                }
                queue.values.push_back(value.clone());
            }
        }
        self.shared.rouse(&mut line);
        drop(line);
        self.shared.joined();
    }

    /// Per source node, the values every producer reading it took so far.
    pub(crate) fn arrived(&self) -> Vec<(String, u64)> {
        self.shared.arrived()
    }

    /// Per source node, the most values any producer reading it lost, replaced untaken.
    pub(crate) fn replaced(&self) -> Vec<(String, u64)> {
        self.shared.per_node(|q| Some(q.replaced), u64::max)
    }
}

/// The line of a producer some program reads, as that program sees it: the line and the
/// queues on it this program takes from.
pub(crate) struct Feed(Arc<Shared>, Vec<(String, Reader)>);

impl Feed {
    /// At the start of a run of its reader: tells the producer its reader runs and takes the
    /// oldest value waiting in each of the reader's queues; the producer's failure, if it
    /// failed.
    pub(crate) fn frame(&self) -> Option<Failure> {
        let mut line = self.0.lock();
        line.started = true;
        for key in &self.1 {
            let queue = line.queues.get_mut(key).expect("made with the arriving node");
            let first = !std::mem::replace(&mut queue.started, true);
            queue.held = if first && queue.in_cycle { None } else { queue.values.pop_front() };
            if queue.held.is_some() {
                queue.taken += 1;
            }
        }
        self.0.rouse(&mut line);
        line.failed.clone()
    }

    /// Before a run of a reader run only on a value arriving: tells the producer its reader
    /// runs, taking nothing; the producer's failure, if it failed.
    pub(crate) fn start(&self) -> Option<Failure> {
        let mut line = self.0.lock();
        if !line.started {
            line.started = true;
            self.0.rouse(&mut line);
        }
        line.failed.clone()
    }

    /// Whether a value waits in any of its reader's queues, or the producer failed (its reader
    /// runs to take the failure).
    pub(crate) fn waiting(&self) -> bool {
        let line = self.0.lock();
        line.failed.is_some() || self.1.iter().any(|key| !line.queues[key].values.is_empty())
    }
}

/// The producers a program holding these arriving nodes reads, each once.
pub(crate) fn feeds(arrivals: &[Arrival]) -> Vec<Feed> {
    let mut feeds: Vec<Feed> = vec![];
    for a in arrivals {
        let key = (a.node.clone(), a.reader);
        match feeds.iter_mut().find(|f| Arc::ptr_eq(&f.0, &a.shared)) {
            Some(f) => f.1.push(key),
            None => feeds.push(Feed(a.shared.clone(), vec![key])),
        }
    }
    feeds
}

/// A producer's node as a part reading it sees it: the system's node handing on what arrived.
pub(crate) struct Arrival {
    pub(crate) node: String,
    ports: Vec<Port>,
    outs: Vec<Out>,
    /// Per output, for open functions, what they are made over: the reading program
    /// makes them again ([`Arrival::opened`]); the arriving node writes no such output.
    opened: Vec<Option<Closure>>,
    shared: Arc<Shared>,
    reader: Reader,
    /// For an observed edge a producer reads: the observation's name.
    pub(crate) observed: Option<String>,
}

/// Made only by the system, from an [`Arrival`].
fn made_by_the_system(_: &crate::Knobs) -> Box<dyn DynNode> {
    unreachable!("an arriving node is made by the system")
}

impl Arrival {
    /// Its declaration: one function, once a frame, writing every output, with no code of
    /// its own, so run by any native API.
    pub(crate) fn component(&self, lib: &Library) -> Component {
        let apis: Vec<&'static str> = lib.apis().iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect();
        let writes = |open: bool| -> Vec<Write> {
            self.outs
                .iter()
                .enumerate()
                .filter(|&(_, &how)| (how == Out::Callable) == open)
                .map(|(port, &how)| Write::Output { port, how })
                .collect()
        };
        let mut functions = vec![FnDecl {
            writes: writes(false),
            apis: apis.clone(),
            ..FnDecl::new("arrive", Domain::Once)
        }];
        // Open functions arriving are those of the nodes the reading program makes again
        // ([`Arrival::opened`]); the arriving node's own stands for them and is never called.
        if self.outs.contains(&Out::Callable) {
            functions.push(FnDecl { writes: writes(true), pure: true, apis, ..FnDecl::new("arrived", Domain::Open) });
        }
        Component {
            outputs: self.ports.clone(),
            functions,
            ..Component::new(
                "Hands on what an asynchronous producer finished.",
                crate::node_maker(made_by_the_system),
            )
        }
    }

    /// Per output carrying open functions: its index, what they are made over, and where their
    /// state words arrive.
    pub(crate) fn opened(&self) -> Vec<(usize, Closure, Tap)> {
        self.opened
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                let tap = Tap { shared: self.shared.clone(), key: (self.node.clone(), self.reader), at: i };
                Some((i, c.clone()?, tap))
            })
            .collect()
    }

    pub(crate) fn receiver(&self) -> Box<dyn DynNode> {
        Box::new(Receiver {
            node: self.node.clone(),
            reader: self.reader,
            stored: self
                .ports
                .iter()
                .zip(&self.outs)
                .map(|(p, &how)| (how != Out::Callable).then(|| p.stored.expect("checked: stored")))
                .collect(),
            shared: self.shared.clone(),
            extents: vec![],
        })
    }
}

struct Receiver {
    node: String,
    reader: Reader,
    /// Per output, its stored form (none: open functions, handed on to the nodes made again).
    stored: Vec<Option<Stored>>,
    shared: Arc<Shared>,
    /// The grids the values it handed on last were written over, where they were.
    extents: Vec<Option<[u32; 2]>>,
}

impl DynNode for Receiver {
    fn call(&mut self, _: usize, io: &mut Io) {
        let arrived = {
            let mut line = self.shared.lock();
            let queue = line
                .queues
                .get_mut(&(self.node.clone(), self.reader))
                .expect("made with the arriving node");
            queue.held.take()
        };
        self.extents.clear();
        for (i, stored) in self.stored.iter().enumerate() {
            let (words, extent) = arrived.as_ref().map_or((&[][..], None), |a| (&a[i].0[..], a[i].1));
            let Some(stored) = stored else {
                self.extents.push(None);
                continue;
            };
            io.outputs[i] = Some((stored.download)(words, None));
            self.extents.push(extent);
        }
    }

    fn extents(&self) -> Vec<Option<[u32; 2]>> {
        self.extents.clone()
    }
}

/// A part of the graph run on a thread of its own, producing values for asynchronous edges.
pub(crate) struct Producer {
    nodes: HashSet<String>,
    /// The nodes of other programs its open functions arriving are made over.
    called: HashSet<String>,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    /// The gates' links its program opened on its thread: closed when it is dropped, so a value
    /// crossing holds no drop.
    links: Arc<crate::gate::Links>,
    /// Its edges, as its program compiled them, each with its index in the graph split.
    pub(crate) edges: Vec<(usize, EdgeShown)>,
    /// The modes its nodes keep of corner cases ([`Program::stated`]).
    pub(crate) stated: Vec<Stated>,
    /// Its input nodes: name and what each holds.
    pub(crate) inputs: Vec<(String, InputElement)>,
    /// A part made only of input nodes runs nothing: the caller's values are its values. Per
    /// such input node, its type's port and its value now.
    fed: HashMap<String, (Port, Vec<u32>)>,
    sources: Vec<Given>,
    /// The observations of its part's edges and what the graph's ports hold, as its program
    /// was compiled.
    compiled: Compiled,
    /// The engines its program runs on (opened where its part was checked).
    engines: Vec<Engine>,
}

/// The nodes of `part` its producer runs: not the arriving ones standing for the producers it
/// reads.
fn own_nodes(part: &Part) -> HashSet<String> {
    part.graph.nodes.iter().map(|n| n.id.clone()).filter(|id| !part.arrivals.iter().any(|a| a.node == *id)).collect()
}

/// What a part's program is compiled anew for: what its graph observes, edge by edge, and what
/// ports hold ([`crate::parts`]).
type Compiled = (Vec<Option<String>>, Vec<(String, crate::parts::Held)>);

fn compiled(graph: &Graph) -> Compiled {
    (graph.edges.iter().map(|e| e.observe.clone()).collect(), graph.held.clone())
}

/// A producer's program as compiled anew: its edges, its sources and what it was compiled for.
type Anew = (Vec<(usize, EdgeShown)>, Vec<Given>, Compiled);

/// The lines of a running program's producers and of the frame as their producer, for a
/// program compiled anew from the same graph (other observations) to go on with them.
#[derive(Default)]
pub(crate) struct Lines {
    parts: Vec<(HashSet<String>, Arc<Shared>)>,
    frame: Option<Arc<Shared>>,
}

/// The lines `producers` and `gives` run on.
pub(crate) fn lines(producers: &[Producer], gives: Option<&Gives>) -> Lines {
    Lines {
        parts: producers.iter().map(|p| (p.nodes.clone(), p.shared.clone())).collect(),
        frame: gives.map(|g| g.shared.clone()),
    }
}

impl Producer {
    /// Whether `node` is one of its nodes or input nodes.
    pub(crate) fn has(&self, node: &str) -> bool {
        self.nodes.contains(node) || self.inputs.iter().any(|(n, _)| n == node)
    }

    /// Per source node, the values every part reading it took so far.
    pub(crate) fn arrived(&self) -> Vec<(String, u64)> {
        self.shared.arrived()
    }

    /// Whether it runs nothing until something changes for it: it waits (for room, a value, a
    /// reader's run, a failure taken) and nothing roused it since, or its thread ended.
    pub(crate) fn settled(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished) || self.shared.lock().asleep
    }

    /// Changes a knob of one of its nodes, between two of its runs.
    pub(crate) fn set_knob(&self, node: &str, knob: &str, value: f64) -> Result<(), String> {
        self.ask(node, Change::Knob(node.into(), knob.into(), value))
    }

    /// Refuses a knob of another program's node with a value its code calling open functions
    /// over that node as they arrived does not build with ([`Program::try_knob`]), between two
    /// of its runs.
    pub(crate) fn try_knob(&self, node: &str, knob: &str, value: f64) -> Result<(), String> {
        match self.called.contains(node) {
            true => self.ask(node, Change::TryKnob(node.into(), knob.into(), value)),
            false => Ok(()),
        }
    }

    /// Sets one of its input nodes ([`Program::set_input`]) from its next run on.
    pub(crate) fn set_input(&mut self, node: &str, element: &InputElement, words: Arc<[u32]>) -> Result<(), String> {
        if self.fed.contains_key(node) {
            return self.give(node, &words);
        }
        self.ask(node, Change::Input(node.into(), element.clone(), words))
    }

    /// A value the caller set at input node `node` of a part made only of input nodes: it joins
    /// the values waiting for each part reading it, the caller never waiting; where as many as
    /// may wait are waiting, it replaces the oldest, counted (as the frame gives its values).
    fn give(&mut self, node: &str, words: &[u32]) -> Result<(), String> {
        let (port, now) = self.fed.get_mut(node).expect("an input fed by the caller");
        let stored = port.stored.expect("an input's type is stored");
        if !words.len().is_multiple_of(stored.words) {
            return Err(format!("{} words are not whole elements of {} words", words.len(), stored.words));
        }
        *now = words.to_vec();
        if let Some(f) = &self.shared.lock().failed {
            return Err(f.to_string());
        }
        self.put(node, words);
        Ok(())
    }

    /// `words` join the values of input node `node` waiting for each part reading it.
    fn put(&self, node: &str, words: &[u32]) {
        let mut line = self.shared.lock();
        for (_, _, readers) in self.sources.iter().filter(|(n, ..)| n == node) {
            for r in readers {
                let queue = line.queues.get_mut(&(node.to_string(), *r)).expect("made with the producer");
                if !queue.has_room() {
                    queue.values.pop_front();
                    queue.replaced += 1;
                }
                queue.values.push_back(vec![(Arc::from(words), None)]);
            }
        }
        self.shared.rouse(&mut line);
        drop(line);
        self.shared.joined();
    }

    /// Per source node, the most values any part reading it lost, replaced untaken.
    pub(crate) fn replaced(&self) -> Vec<(String, u64)> {
        self.shared.per_node(|q| Some(q.replaced), u64::max)
    }

    /// Sets a field of one of its input nodes ([`Program::set_input_field`]) from its next
    /// run on.
    pub(crate) fn set_input_field(&mut self, node: &str, field: &str, value: f64) -> Result<(), String> {
        if let Some((port, now)) = self.fed.get(node) {
            let words = crate::input::with_fields(port, Some(now.clone()), &[(field.to_string(), value)])?.expect("fields given");
            return self.give(node, &words);
        }
        self.ask(node, Change::Field(node.into(), field.into(), value))
    }

    /// Makes `change` on its thread, between two of its runs.
    fn ask(&self, node: &str, change: Change) -> Result<(), String> {
        let (tell, answer) = mpsc::channel();
        {
            let mut line = self.shared.lock();
            if let Some(f) = &line.failed {
                return Err(f.to_string());
            }
            line.changes.push_back((change, tell));
            line.asked();
            self.shared.rouse(&mut line);
        }
        answer
            .recv()
            .unwrap_or_else(|_| Err(format!("{node}: its producer's thread ended")))
    }
}

impl Producer {
    /// Its program compiled anew from `part` on its thread, between two of its runs, where
    /// `part` observes other edges than its program does or its ports hold other parts; ready
    /// to take over what runs (its nodes' state, slots, what it finished) where told
    /// ([`Producer::take_over`]).
    fn remake(&self, part: Part, gates: &[Gate], inputs: &[crate::input::Input], changed: HashSet<String>) -> Result<Option<Anew>, Vec<Invalid>> {
        let seen = compiled(&part.graph);
        // A part made only of input nodes runs nothing.
        if seen == self.compiled || !self.fed.is_empty() {
            return Ok(None);
        }
        let Part { graph, edges, arrivals, sources, checked, .. } = part;
        let make = Some(checked.expect("checked in the gathering").make);
        let (back, answer) = mpsc::channel();
        let (tell, _) = mpsc::channel();
        {
            let mut line = self.shared.lock();
            if let Some(f) = &line.failed {
                return Err(vec![invalid(&f.at, &f.reason)]);
            }
            let remade = Remade { graph, arrivals, sources: sources.clone(), gates: gates.to_vec(), inputs: inputs.to_vec(), changed, make };
            line.changes.push_back((Change::Remake(Box::new(remade), back), tell));
            line.asked();
            self.shared.rouse(&mut line);
        }
        let shown = answer.recv().unwrap_or_else(|_| Err(vec![invalid("a producer", "its thread ended")]))?;
        Ok(Some((edges.into_iter().zip(shown).collect(), sources, seen)))
    }

    /// Its program compiled anew takes over what runs. A crash of its thread there (what it ran
    /// before dropped) is its failure, as one in a run: the program is the one compiled anew.
    fn take_over(&mut self, (edges, sources, seen): Anew) {
        let _ = self.ask("a producer", Change::TakeOver(true));
        (self.edges, self.sources, self.compiled) = (edges, sources, seen);
    }

    /// Its input nodes as `inputs` now hold; one of them the caller is the producer of, whose
    /// value holds other parts than before, has the value the text gives.
    fn hold(&mut self, inputs: &[crate::input::Input]) {
        let own = || inputs.iter().filter(|i| self.nodes.contains(&i.node));
        self.inputs = own().map(|i| (i.node.clone(), i.element().clone())).collect();
        let mut given = vec![];
        for i in own() {
            if let Some((port, now)) = self.fed.get_mut(&i.node).filter(|f| f.0.ty != i.port().ty) {
                *port = i.port().clone();
                *now = i.given().cloned().unwrap_or_else(|| crate::input::empty(i.port()));
                given.extend(i.given().map(|w| (i.node.clone(), w.clone())));
            }
        }
        given.iter().for_each(|(node, words)| self.put(node, words));
    }
}

impl Drop for Producer {
    fn drop(&mut self) {
        let mut line = self.shared.lock();
        line.stop = true;
        self.shared.rouse(&mut line);
        drop(line);
        self.links.close();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// A source node read asynchronously as its producer gives it: its id, what it hands on per
/// output read so ([`Gift`]) and the parts reading it.
type Given = (String, Vec<Gift>, Vec<Reader>);

/// What a source hands on for one output read asynchronously: the stored form of one of its
/// program's outputs (by name; an observed edge's: the observation's), or, for open functions,
/// the state words of the nodes they are made over (the source and every node they call, in
/// [`Called`] order, by id), then the stored words of the values they read (node id, input),
/// and the knobs those nodes' state was made with (see [`Program::closure_words`]).
#[derive(Clone)]
pub(crate) enum Gift {
    Stored(String),
    Open(Vec<String>, Vec<(String, usize)>, Vec<(String, usize)>),
}

/// A node of those open functions handed between programs are made over, as the program
/// reading them makes it again ([`closure`]): its id where it runs, its component and knobs,
/// per input it calls, the node (index among them) and output called, and per input holding a
/// stored value its open functions read, which value (numbered over all the nodes, each value
/// once: [`values`]); and the outputs of it called through a late or asynchronous edge, which
/// hold their type's empty value where that edge has none ([`empties`]).
#[derive(Clone)]
pub(crate) struct Called {
    pub(crate) id: String,
    /// The graph's node it is (made again or not).
    pub(crate) origin: String,
    pub(crate) component: String,
    pub(crate) knobs: Vec<(String, f64)>,
    /// The features it is made without.
    pub(crate) without: Vec<&'static str>,
    pub(crate) calls: Vec<(usize, usize, usize)>,
    pub(crate) reads: Vec<(usize, usize)>,
    pub(crate) empties: Vec<usize>,
    /// What its ports hold of their types' parts ([`crate::parts`]).
    pub(crate) held: crate::parts::Held,
}

/// The outputs of the nodes made over `called` that may hold their type's empty value (node
/// id, output): whether each does crosses after the stored values' words.
pub(crate) fn empties(called: &[Called]) -> Vec<(String, usize)> {
    called.iter().flat_map(|c| c.empties.iter().map(|&o| (c.id.clone(), o))).collect()
}

/// The stored values the open functions made over `called` read, each once, as the node (id)
/// and input that read it first: whose words cross after the nodes'.
pub(crate) fn values(called: &[Called]) -> Vec<(String, usize)> {
    let mut out: Vec<Option<(String, usize)>> = vec![];
    for c in called {
        for &(input, v) in &c.reads {
            if out.len() <= v {
                out.resize(v + 1, None);
            }
            out[v].get_or_insert_with(|| (c.id.clone(), input));
        }
    }
    out.into_iter().map(|v| v.expect("every value numbered is read")).collect()
}

/// Where a reading program takes the state words of open functions that arrived: the value
/// its part took this run, at one output.
pub(crate) struct Tap {
    shared: Arc<Shared>,
    key: (String, Reader),
    at: usize,
}

impl Tap {
    /// The words that arrived this run, if any did (taken: once a run).
    pub(crate) fn take(&self) -> Option<Arc<[u32]>> {
        let mut line = self.shared.lock();
        let queue = line.queues.get_mut(&self.key).expect("made with the arriving node");
        queue.held.as_mut().map(|held| std::mem::take(&mut held[self.at].0))
    }
}

/// What open functions handed between programs are made over.
#[derive(Clone)]
pub(crate) struct Closure {
    /// Their node, then every node they call, at any depth ([`closure`]).
    pub(crate) nodes: Vec<Called>,
    /// The output of the first one (its index) they are the value of.
    pub(crate) output: usize,
}

impl Closure {
    /// What a source hands on for them.
    fn gift(&self) -> Gift {
        Gift::Open(self.nodes.iter().map(|n| n.id.clone()).collect(), values(&self.nodes), empties(&self.nodes))
    }
}

/// The node of `graph` whose output `end` hands on, across any gates, and that output's index.
fn source_of<'a>(
    graph: &'a Graph,
    component: &dyn Fn(&NodeSpec) -> Option<Component>,
    at: &dyn Fn(&End) -> Option<usize>,
    gates: &[Gate],
    mut end: &'a End,
) -> Result<(usize, usize), String> {
    while let Some(g) = gates.iter().find(|g| g.node == end.node) {
        end = &graph.edges.iter().find(|e| e.to.node == g.node).ok_or(format!("nothing reaches {}", g.node))?.from;
    }
    let n = at(end).ok_or(format!("no node `{}`", end.node))?;
    let decl = component(&graph.nodes[n]).ok_or(format!("no component `{}` in the library", graph.nodes[n].component))?;
    let output = decl.outputs.iter().position(|o| o.name == end.port).ok_or(format!("no output `{}`", end.port))?;
    Ok((n, output))
}

/// What the open functions output `end` gives are made over ([`closure`]).
fn closure_of(
    lib: &Library,
    graph: &Graph,
    component: &dyn Fn(&NodeSpec) -> Option<Component>,
    at: &dyn Fn(&End) -> Option<usize>,
    gates: &[Gate],
    arrives: &dyn Fn(usize) -> bool,
    end: &End,
) -> Result<Closure, String> {
    let (_, output) = source_of(graph, component, at, gates, end)?;
    let f = at(end).ok_or(format!("no node `{}`", end.node))?;
    Ok(Closure { nodes: closure(lib, graph, component, at, gates, arrives, f)?, output })
}

/// The nodes the open functions of node `f` of `graph` are made over: `f` first, then every
/// node they call, at any depth, each once; or why they cannot be handed between programs.
/// Open functions that crossed a gate are made over the nodes made again on its far side
/// ([`gate::across`]): those of the open functions it carries. Open functions called through
/// a late edge are made over the nodes made again as their source's ended the frame before
/// ([`crate::compile::late_id`]); through an asynchronous edge (`arrives`: by its index, one
/// its reader's program takes from another), over the nodes made again as they arrived
/// ([`crate::compile::arrived_id`]); either may hold its type's empty value ([`Called::empties`]).
fn closure(
    lib: &Library,
    graph: &Graph,
    component: &dyn Fn(&NodeSpec) -> Option<Component>,
    at: &dyn Fn(&End) -> Option<usize>,
    gates: &[Gate],
    arrives: &dyn Fn(usize) -> bool,
    f: usize,
) -> Result<Vec<Called>, String> {
    let mut called = vec![];
    visit(lib, graph, component, at, gates, arrives, (f, Made::Itself), &mut called, &mut HashMap::new(), &mut vec![])?;
    Ok(called)
}

/// Which nodes made over a node's open functions: its own, or those made again as it ended
/// the frame before or as it arrived.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Made {
    Itself,
    Late,
    Arrived,
}

/// How the nodes made over open functions coming through edge `e` (index `j`) are made:
/// through a late edge (an asynchronous one within a program is late there), as the program
/// holds them for its source; through one arriving (`arrives`), as they arrived.
fn made_through(e: &EdgeSpec, j: usize, arrives: &dyn Fn(usize) -> bool) -> Made {
    match (e.asynchronous && arrives(j), e.late || e.asynchronous) {
        (true, _) => Made::Arrived,
        (false, true) => Made::Late,
        _ => Made::Itself,
    }
}

/// Appends `made` (a closure of its own) to `called`, each id renamed by `id`, the values it
/// reads each its own (`read`); returns the place of its first node.
fn append(called: &mut Vec<Called>, read: &mut Vec<Option<End>>, made: Vec<Called>, id: impl Fn(&str) -> String) -> usize {
    let (first, before) = (called.len(), read.len());
    read.extend(std::iter::repeat_n(None, values(&made).len()));
    called.extend(made.into_iter().map(|c| Called {
        id: id(&c.id),
        calls: c.calls.iter().map(|&(i, k, o)| (i, first + k, o)).collect(),
        reads: c.reads.iter().map(|&(i, v)| (i, before + v)).collect(),
        ..c
    }));
    first
}

/// Adds node `n.0` (made as `n.1` says) and every node its open functions call to `called`
/// (once each, `index`: per node and how it is made, its place there; `read`: per stored value
/// read so far, the output it comes from, or `None` for one read past a gate or late or as it
/// arrived); returns its place.
#[allow(clippy::too_many_arguments)]
fn visit(
    lib: &Library,
    graph: &Graph,
    component: &dyn Fn(&NodeSpec) -> Option<Component>,
    at: &dyn Fn(&End) -> Option<usize>,
    gates: &[Gate],
    arrives: &dyn Fn(usize) -> bool,
    (n, how): (usize, Made),
    called: &mut Vec<Called>,
    index: &mut HashMap<(usize, Made), usize>,
    read: &mut Vec<Option<End>>,
) -> Result<usize, String> {
    if let Some(&k) = index.get(&(n, how)) {
        return Ok(k);
    }
    let spec = &graph.nodes[n];
    if how != Made::Itself {
        // The nodes made again over what its program holds for it: the state it ended the
        // frame before with, or the state that arrived.
        let made = closure(lib, graph, component, at, gates, arrives, n)?;
        let first = match how {
            Made::Late => append(called, read, made, crate::compile::late_id),
            _ => append(called, read, made, crate::compile::arrived_id),
        };
        index.insert((n, how), first);
        return Ok(first);
    }
    if gates.iter().any(|g| g.node == spec.id) {
        // The nodes made again across the gate, over what crossed it: what reached it, made as
        // the edge into it says (an asynchronous one from another program: as they arrived).
        let (j, into) = graph.edges.iter().enumerate().find(|(_, e)| e.to.node == spec.id).ok_or(format!("nothing reaches {}", spec.id))?;
        let source = at(&into.from).ok_or(format!("no node `{}`", into.from.node))?;
        let through = made_through(into, j, arrives);
        let mut made = vec![];
        visit(lib, graph, component, at, gates, arrives, (source, through), &mut made, &mut HashMap::new(), &mut vec![])?;
        if through != Made::Itself {
            let (_, port) = source_of(graph, component, at, gates, &into.from)?;
            made[0].empties.push(port);
        }
        let first = append(called, read, made, |id| crate::gate::across(id, &spec.id));
        index.insert((n, how), first);
        return Ok(first);
    }
    let decl = component(spec).ok_or(format!("no component `{}` in the library", spec.component))?;
    let (decl, _) = crate::features::strip(decl, &graph.without(&spec.id));
    let k = called.len();
    index.insert((n, how), k);
    called.push(Called {
        id: spec.id.clone(),
        origin: spec.id.clone(),
        component: spec.component.clone(),
        knobs: spec.knobs.clone(),
        without: graph.without(&spec.id),
        calls: vec![],
        reads: vec![],
        empties: vec![],
        held: graph.held(&spec.id),
    });
    let mut calls: Vec<(usize, usize, usize)> = vec![];
    let mut reads: Vec<(usize, usize)> = vec![];
    for g in decl.functions.iter().filter(|g| g.domain == Domain::Open) {
        for r in &g.reads {
            let crate::Read::Input { input, how } = *r else { continue };
            let name = decl.inputs[input].name;
            let Some((j, e)) = graph.edges.iter().enumerate().find(|(_, e)| e.to.node == spec.id && e.to.port == name) else { continue };
            if how != crate::Access::Calls {
                // A stored value: its words cross beside the nodes', once however many read it.
                let port = &decl.inputs[input];
                if port.stored.is_none() {
                    return Err(format!(
                        "mismatched types: open functions handed between programs read {}, which has no stored form to hand beside their state ({}.{name})",
                        port.category_name(), spec.id
                    ));
                }
                if !reads.iter().any(|r| r.0 == input) {
                    let v = read.iter().position(|r| r.as_ref() == Some(&e.from)).unwrap_or_else(|| {
                        read.push(Some(e.from.clone()));
                        read.len() - 1
                    });
                    reads.push((input, v));
                }
                continue;
            }
            let Some(p) = at(&e.from) else { continue };
            // Across gates, the output called is their source's.
            let (_, port) = source_of(graph, component, at, gates, &e.from)?;
            let made = made_through(e, j, arrives);
            let to = visit(lib, graph, component, at, gates, arrives, (p, made), called, index, read)?;
            if made != Made::Itself && !called[to].empties.contains(&port) {
                called[to].empties.push(port);
            }
            if !calls.iter().any(|c| c.0 == input) {
                calls.push((input, to, port));
            }
        }
    }
    called[k].calls = calls;
    called[k].reads = reads;
    Ok(k)
}

/// What a source hands on per output: open functions as the state words of `closures`' nodes,
/// any other output as the program's output `name` gives it its port's name.
fn gifts(ports: &[Port], closures: &[Option<Closure>], name: impl Fn(&str) -> String) -> Vec<Gift> {
    ports
        .iter()
        .zip(closures)
        .map(|(p, c)| match c {
            Some(c) => c.gift(),
            None => Gift::Stored(name(p.name)),
        })
        .collect()
}

/// A producer's part of the graph, before its thread starts.
struct Part {
    /// Its graph: the sources of the producers it reads replaced by arriving nodes.
    graph: Graph,
    /// Per edge of it, its index in the graph split.
    edges: Vec<usize>,
    arrivals: Vec<Arrival>,
    sources: Vec<Given>,
    shared: Arc<Shared>,
    /// It checked in the gathering of the graph's refusals ([`Split::check_parts`]).
    checked: Option<Checked>,
}

/// A source node read asynchronously: its id, the outputs read so and how each is written,
/// and the parts reading it (each with how many values may wait for it and whether it is on a
/// cycle with the source's producer).
type Source = (String, Vec<Port>, Vec<Out>, Vec<(Reader, Option<u64>, bool)>, Vec<Option<Closure>>);

/// An asynchronous edge run: its index, the roots of its source's and its reader's parts, its
/// output port, how that output is written, how many values may wait on it, and for open
/// functions what they are made over.
type Crossing = (usize, usize, usize, Port, Option<Out>, Option<u64>, Option<Closure>);

/// Nodes that are one part's; by the name of the joining part joining what they make, if one does.
pub(crate) type Together = (Option<String>, Vec<String>);

/// A graph split at its asynchronous edges.
pub(crate) struct Split {
    /// The frame's graph: the sources of the producers it reads replaced by arriving nodes.
    pub(crate) frame: Graph,
    /// Per edge of it, its index in the graph split.
    pub(crate) edges: Vec<usize>,
    pub(crate) arrivals: Vec<Arrival>,
    /// What the frame gives the producers reading it, if any does.
    pub(crate) gives: Option<Gives>,
    parts: Vec<Part>,
    /// Every queue of the lines, on its line: made where it is not yet there.
    queues: Vec<(Arc<Shared>, (String, Reader), Queue)>,
}

fn invalid(at: impl ToString, reason: impl ToString) -> Invalid {
    Invalid::new(at, reason)
}

/// Splits `graph` at its asynchronous edges (see the module's documentation); a graph with
/// none is the frame's whole. The nodes of each set of `together` ([`crate::gate::Expanded::together`])
/// are one part's.
pub(crate) fn split(graph: &Graph, lib: &Library, gates: &[Gate], inputs: &[crate::input::Input], lines: &Lines, together: &[Together]) -> Result<Split, Vec<Invalid>> {
    let unsplit = || Split {
        frame: graph.clone(),
        edges: (0..graph.edges.len()).collect(),
        arrivals: vec![],
        gives: None,
        parts: vec![],
        queues: vec![],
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
    for (_, set) in together {
        let nodes: Vec<usize> = set.iter().filter_map(|n| index.get(n.as_str()).copied()).collect();
        for pair in nodes.windows(2) {
            let (a, b) = (root(&mut parent, pair[0]), root(&mut parent, pair[1]));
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
    // A node of an unknown component is refused by the program it falls in.
    let component = |n: &NodeSpec| match (gates.iter().find(|g| g.node == n.id), inputs.iter().find(|i| i.node == n.id)) {
        (Some(g), _) => Some(g.component(lib)),
        (_, Some(i)) => Some(i.component(lib)),
        _ => crate::parts::component(lib, graph, n),
    };
    // Observations are outputs of the frame, whatever part reads their edges: one name each.
    for (k, e) in graph.edges.iter().enumerate() {
        if let Some(name) = &e.observe
            && (graph.outputs.iter().any(|(n, _)| n == name) || graph.edges[..k].iter().any(|d| d.observe.as_ref() == Some(name)))
        {
            errors.push(invalid(graph.edge_said(e), format!("observed as `{name}`, a name another output has")));
        }
    }
    let mut taken: Vec<Crossing> = vec![];
    for (i, e) in graph.edges.iter().enumerate().filter(|(_, e)| e.asynchronous) {
        let shown = graph.edge_said(e);
        let (Some(f), Some(t)) = (at(&e.from), at(&e.to)) else {
            for end in [&e.from, &e.to] {
                if at(end).is_none() {
                    errors.push(invalid(end, format!("no node `{}`", end.node)));
                }
            }
            continue;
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
                graph.end_said(&e.from), out.category_name(), e.to, inp.category_name()
            ))
        } else if !inp.asynchronous {
            Some(format!(
                "mismatched types: {} does not take an asynchronous edge",
                e.to
            ))
        } else {
            crate::compile::carried_late(out, how == Some(Out::Callable)).map(|reason| format!("mismatched types: {} carries {reason}", graph.end_said(&e.from)))
        };
        match (refused, waiting(e)) {
            (Some(reason), _) | (None, Err(reason)) => errors.push(invalid(shown, reason)),
            (None, Ok(most)) => taken.push((i, rf, root(&mut parent, t), out.clone(), how, most, None)),
        }
    }
    // The producer parts (their roots), in the order first read: each part not joined to
    // the outputs whose asynchronous edges reach another part. The rest is the frame, the
    // producer of what it finishes.
    let mut roots: Vec<usize> = vec![];
    for &(_, rf, rt, ..) in &taken {
        if rf != rt && !framed.contains(&rf) && !roots.contains(&rf) {
            roots.push(rf);
        }
    }
    let reader = |rt: usize| roots.iter().position(|&r| r == rt);
    // The caller sets one input node at a time, so values it alone makes cannot be one group's.
    for (join, set) in together.iter().filter_map(|(j, set)| Some((j.as_ref()?, set))) {
        let Some(&first) = set.first().and_then(|n| index.get(n.as_str())) else { continue };
        let of = root(&mut parent, first);
        let input = |n: usize| inputs.iter().any(|i| i.node == graph.nodes[n].id);
        if roots.contains(&of) && (0..graph.nodes.len()).all(|n| root(&mut parent, n) != of || input(n)) {
            errors.push(invalid(join, "read asynchronously, and it joins input nodes alone, which the caller sets one at a time: its members cannot be known to arrive together"));
        }
    }
    // An edge whose source's program reads it is a late edge of that program, its value kept
    // across a change of size; it stays in the program's graph.
    taken.retain(|&(_, rf, rt, ..)| reader(rf) != reader(rt));
    // Open functions cross as the nodes they are made over: known once it is known which
    // asynchronous edges arrive from another program (the rest are late in theirs).
    let arriving: HashSet<usize> = taken.iter().map(|t| t.0).collect();
    let arrives = |j: usize| arriving.contains(&j);
    for t in &mut taken {
        if t.4 == Some(Out::Callable) {
            let e = &graph.edges[t.0];
            match closure_of(lib, graph, &component, &at, gates, &arrives, &e.from) {
                Ok(c) => t.6 = Some(c),
                Err(reason) => errors.push(invalid(graph.edge_said(e), reason)),
            }
        }
    }
    // A producer reaching back to itself through the producers reading it.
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
    if !errors.is_empty() {
        return Err(errors);
    }
    // Per producer, its sources: their ports, how each is written, the parts reading them;
    // last the frame's sources read by producers.
    let the_frame = roots.len();
    let mut producers: Vec<Vec<Source>> = (0..=the_frame).map(|_| vec![]).collect();
    for (i, rf, rt, out, how, most, called) in taken {
        let e = &graph.edges[i];
        let in_cycle = match (reader(rf), reader(rt)) {
            (Some(a), Some(b)) => reaches(b, a),
            _ => false,
        };
        let sources = &mut producers[reader(rf).unwrap_or(the_frame)];
        let s = match sources.iter().position(|(n, ..)| *n == e.from.node) {
            Some(s) => s,
            None => {
                sources.push((e.from.node.clone(), vec![], vec![], vec![], vec![]));
                sources.len() - 1
            }
        };
        let (_, ports, outs, readers, closures) = &mut sources[s];
        if !ports.iter().any(|p| p.name == out.name) {
            // A value handed on whole: emitted items stay emitted, open functions open,
            // anything else is one value.
            outs.push(match how {
                Some(o) if o.emits() => o,
                Some(Out::Callable) => Out::Callable,
                _ => Out::One,
            });
            ports.push(out);
            closures.push(called);
        }
        match readers.iter_mut().find(|(r, ..)| *r == reader(rt)) {
            // The edges share the values waiting: the smallest bound holds (`None`: none).
            Some((_, held, _)) => *held = [*held, most].into_iter().flatten().min(),
            None => readers.push((reader(rt), most, in_cycle)),
        }
    }
    let part_of: Vec<Reader> = (0..graph.nodes.len())
        .map(|n| reader(root(&mut parent, n)))
        .collect();
    let in_part = |e: &End| at(e).and_then(|n| part_of[n]);
    // A producer part made only of gates (the part of an asynchronous gated edge's gates).
    let gates_only = |k: usize| (0..graph.nodes.len()).filter(|&n| part_of[n] == Some(k)).all(|n| gates.iter().any(|g| g.node == graph.nodes[n].id));
    let mut frame = Graph {
        kernels: graph.kernels.clone(),
        outputs: graph.outputs.clone(),
        without: graph.without.clone(),
        held: graph.held.clone(),
        gated: graph.gated.clone(),
        ..Graph::default()
    };
    let mut frame_arrivals = vec![];
    let mut queues = vec![];
    let frame_shared: Arc<Shared> = lines.frame.clone().unwrap_or_default();
    let gives = (!producers[the_frame].is_empty()).then(|| Gives {
        shared: frame_shared.clone(),
        sources: producers[the_frame]
            .iter()
            .map(|(n, ports, _, readers, closures)| {
                (
                    n.clone(),
                    gifts(ports, closures, |p| given_name(n, p)),
                    readers.iter().map(|&(r, ..)| r).collect(),
                )
            })
            .collect(),
    });
    let mut parts: Vec<Part> = producers[..the_frame]
        .iter()
        .enumerate()
        .map(|(k, sources)| Part {
            graph: Graph {
                kernels: graph.kernels.clone(),
                without: graph.without.clone(),
                held: graph.held.clone(),
                gated: graph.gated.clone(),
                ..Graph::default()
            },
            edges: vec![],
            arrivals: vec![],
            checked: None,
            sources: sources
                .iter()
                .map(|(n, ports, _, readers, closures)| {
                    (
                        n.clone(),
                        gifts(ports, closures, |p| format!("{n}.{p}")),
                        readers.iter().map(|&(r, ..)| r).collect(),
                    )
                })
                .collect(),
            // A running program's line of the producer of the same nodes goes on.
            shared: {
                let own: HashSet<String> = (0..graph.nodes.len()).filter(|&n| part_of[n] == Some(k)).map(|n| graph.nodes[n].id.clone()).collect();
                lines.parts.iter().find(|(nodes, _)| *nodes == own).map_or_else(Arc::default, |(_, s)| s.clone())
            },
        })
        .collect();
    for (n, spec) in graph.nodes.iter().enumerate() {
        match part_of[n] {
            Some(k) => parts[k].graph.nodes.push(spec.clone()),
            None => frame.nodes.push(spec.clone()),
        }
    }
    for (k, sources) in producers.into_iter().enumerate() {
        let shared = if k == the_frame { frame_shared.clone() } else { parts[k].shared.clone() };
        for (node, ports, outs, readers, closures) in sources {
            for p in ports.iter().zip(&closures).filter(|(_, c)| c.is_none()).map(|(p, _)| p) {
                let end = End {
                    node: node.clone(),
                    port: p.name.into(),
                };
                if k == the_frame {
                    frame.outputs.push((given_name(&node, p.name), end));
                } else {
                    parts[k].graph.outputs.push((format!("{node}.{}", p.name), end));
                }
            }
            for (r, most, in_cycle) in readers {
                let queue = Queue {
                    values: VecDeque::new(),
                    carries: carries(&ports, &closures),
                    most,
                    taken: 0,
                    replaced: 0,
                    held: None,
                    in_cycle,
                    started: false,
                    observed: false,
                    shown: graph.gated.iter().find(|(g, _)| *g == node).map_or(node.clone(), |(_, t)| t.source.node.clone()),
                    to_gates: r.is_some_and(gates_only),
                };
                queues.push((shared.clone(), (node.clone(), r), queue));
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
                    opened: closures.clone(),
                    shared: shared.clone(),
                    reader: r,
                    observed: None,
                });
            }
        }
    }
    // An edge falls in the part of its source, an asynchronous one in the part reading it.
    // An observed edge a producer reads: the producer's program observes it, and each value
    // it finished reaches the frame as an asynchronous edge's does, through a node standing
    // for the observation (`observed NAME`), read by an output of that name; open functions
    // as the state words of the nodes they are made over, made again in the frame, whose
    // handle the observation hands out.
    let mut in_frame = vec![];
    for (i, e) in graph.edges.iter().enumerate() {
        let end = if e.asynchronous { &e.to } else { &e.from };
        let Some(k) = in_part(end) else {
            frame.edges.push(e.clone());
            in_frame.push(i);
            continue;
        };
        parts[k].graph.edges.push(e.clone());
        parts[k].edges.push(i);
        let Some(name) = &e.observe else { continue };
        let shown = graph.edge_said(e);
        let source = at(&e.from).and_then(|n| component(&graph.nodes[n]));
        let Some((c, o)) = source.and_then(|c| Some((c.clone(), c.outputs.iter().position(|p| p.name == e.from.port)?))) else {
            continue;
        };
        let port = c.outputs[o].clone();
        let node = format!("observed {name}");
        let (gift, out, opened) = if c.functions.iter().any(|f| f.writes.contains(&Write::Output { port: o, how: Out::Callable })) {
            match closure_of(lib, graph, &component, &at, gates, &arrives, &e.from) {
                Ok(over) => (over.gift(), Out::Callable, Some(over)),
                Err(reason) => {
                    errors.push(invalid(&shown, reason));
                    continue;
                }
            }
        } else if port.stored.is_none() {
            // Refused by the producer's program, which observes it.
            continue;
        } else {
            (Gift::Stored(name.clone()), Out::One, None)
        };
        parts[k].sources.push((node.clone(), vec![gift], vec![None]));
        let queue = Queue {
            values: VecDeque::new(),
            carries: carries(std::slice::from_ref(&port), std::slice::from_ref(&opened)),
            most: Some(1),
            taken: 0,
            replaced: 0,
            held: None,
            in_cycle: false,
            started: false,
            observed: true,
            shown: node.clone(),
            to_gates: false,
        };
        queues.push((parts[k].shared.clone(), (node.clone(), None), queue));
        frame.nodes.push(NodeSpec { id: node.clone(), component: String::new(), knobs: vec![], kernel: None, api: None, on: vec![] });
        if out == Out::One {
            frame.outputs.push((name.clone(), End { node: node.clone(), port: port.name.into() }));
        }
        let observed = Some(name.clone());
        frame_arrivals.push(Arrival { node, ports: vec![port], outs: vec![out], opened: vec![opened], shared: parts[k].shared.clone(), reader: None, observed });
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    Ok(Split {
        frame,
        edges: in_frame,
        arrivals: frame_arrivals,
        gives,
        parts,
        queues,
    })
}

impl Split {
    /// Makes every queue of the lines not there yet (on a running program's lines, those
    /// there go on as they are).
    pub(crate) fn install(&self) {
        for (shared, key, queue) in &self.queues {
            shared.lock().queues.entry(key.clone()).or_insert_with(|| queue.clone());
        }
    }

    /// Removes from the lines every queue this split has not (an observation no longer made).
    pub(crate) fn prune(&self) {
        let mut done: Vec<&Arc<Shared>> = vec![];
        for (shared, ..) in &self.queues {
            if done.iter().any(|d| Arc::ptr_eq(d, shared)) {
                continue;
            }
            done.push(shared);
            let keys: HashSet<&(String, Reader)> = self.queues.iter().filter(|(s, ..)| Arc::ptr_eq(s, shared)).map(|(_, k, _)| k).collect();
            shared.lock().queues.retain(|k, _| keys.contains(k));
        }
    }

    /// Each of `producers` (a running program's) compiled anew from its part here, where that
    /// observes other edges or ports hold other parts, taking over what runs on its thread;
    /// values waiting that are made of something else than the edges now carry are dropped.
    /// The producers wait until what is returned is dropped. Each is compiled anew and made ready
    /// first: nothing changed where one of them cannot be, or failed until then; then all take
    /// over, the queues not there yet made. Where observing changes how the graph falls into
    /// parts (an observed edge of a type of members holds every member, each its own edge
    /// joining its source to the reader), a part no producer ran is started, and a producer
    /// whose part is gone stops.
    pub(crate) fn remake(
        &mut self,
        producers: &mut Vec<Producer>,
        lib: &Library,
        gates: &[Gate],
        inputs: &[crate::input::Input],
    ) -> Result<Paused, Vec<Invalid>> {
        let paused = Paused::new(producers);
        let other = |(shared, key, queue): &&(Arc<Shared>, (String, Reader), Queue)| shared.lock().queues.get(key).is_some_and(|q| q.carries != queue.carries);
        let changed: Vec<_> = self.queues.iter().filter(other).cloned().collect();
        let mut anew = vec![];
        let mut refused = None;
        let mut gone = vec![];
        for (k, p) in producers.iter_mut().enumerate() {
            let Some(at) = self.parts.iter().position(|part| own_nodes(part) == p.nodes) else {
                gone.push(k);
                continue;
            };
            let sources = changed.iter().filter(|(s, ..)| Arc::ptr_eq(s, &p.shared)).map(|(_, (node, _), _)| node.clone()).collect();
            let engines = self.parts[at].checked.as_ref().map(|c| c.engines.clone());
            match p.remake(self.parts.swap_remove(at), gates, inputs, sources) {
                Ok(made) => {
                    if made.is_some() {
                        p.engines = engines.expect("checked in the gathering");
                    }
                    anew.extend(made.map(|made| (k, made)));
                }
                Err(e) => {
                    refused = Some(e);
                    break;
                }
            }
        }
        // The parts no producer ran, started (they wait for the frame to start them).
        let mut started = vec![];
        if refused.is_none() {
            for part in std::mem::take(&mut self.parts) {
                match start(part, lib.clone(), gates.to_vec(), inputs.to_vec()) {
                    Ok(p) => started.push(p),
                    Err(e) => {
                        refused = Some(e);
                        break;
                    }
                }
            }
        }
        // A run under way when they were made to wait may have failed since.
        let failed = || anew.iter().find_map(|&(k, _)| producers[k].shared.lock().failed.clone());
        if let Some(e) = refused.or_else(|| failed().map(|f| vec![invalid(&f.at, &f.reason)])) {
            for (k, _) in anew {
                let _ = producers[k].ask("a producer", Change::TakeOver(false));
            }
            return Err(e);
        }
        self.install();
        for (k, made) in anew {
            producers[k].take_over(made);
        }
        for k in gone.into_iter().rev() {
            producers.remove(k);
        }
        producers.extend(started);
        for (shared, key, queue) in changed {
            let mut line = shared.lock();
            let now = line.queues.get_mut(&key).expect("there");
            (now.carries, now.held) = (queue.carries, None);
            now.values.clear();
        }
        for p in producers {
            p.hold(inputs);
        }
        Ok(paused)
    }

    /// Every producer's part checked as the frame is ([`Program::checked`]), no code and no
    /// node object made: what makes each kept in its part, or every refusal found. A part a
    /// running producer of `producers` runs is checked on its engines, which its program
    /// compiled anew runs on.
    pub(crate) fn check_parts(
        &mut self,
        lib: &Library,
        options: Options,
        (gates, inputs): (&[Gate], &[crate::input::Input]),
        producers: &[Producer],
    ) -> Vec<Invalid> {
        let mut refused = vec![];
        for part in &mut self.parts {
            let own = own_nodes(part);
            let reuse = producers.iter().find(|p| p.nodes == own).map_or(&[][..], |p| &p.engines[..]);
            let given = (&part.arrivals[..], gates, inputs);
            let checked = plan_nodes(&part.graph, lib, given)
                .and_then(|planned| Program::checked(&part.graph, lib, options, given, reuse, &planned));
            match checked {
                Ok(checked) => part.checked = Some(checked),
                Err(e) => refused.extend(e),
            }
        }
        refused
    }

    /// Starts every producer on a thread of its own, its program compiled there; every
    /// problem any of them found if one did not compile.
    pub(crate) fn start(
        self,
        lib: &Library,
        gates: &[Gate],
        inputs: &[crate::input::Input],
    ) -> Result<Vec<Producer>, Vec<Invalid>> {
        self.install();
        let mut producers = vec![];
        let mut errors = vec![];
        for part in self.parts {
            match start(part, lib.clone(), gates.to_vec(), inputs.to_vec()) {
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
    gates: Vec<Gate>,
    inputs: Vec<crate::input::Input>,
) -> Result<Producer, Vec<Invalid>> {
    let Part {
        graph,
        edges,
        arrivals,
        sources,
        shared,
        checked,
    } = part;
    let Checked { engines, make } = checked.expect("checked in the gathering");
    // Its own nodes, not the arriving ones standing for the producers it reads.
    let nodes: HashSet<String> = graph
        .nodes
        .iter()
        .map(|n| n.id.clone())
        .filter(|id| !arrivals.iter().any(|a| a.node == *id))
        .collect();
    let called = arrivals.iter().flat_map(|a| a.opened.iter().flatten().flat_map(|c| &c.nodes)).map(|c| c.origin.clone()).collect();
    let arriving: HashSet<String> = arrivals.iter().map(|a| a.node.clone()).collect();
    // Made only of input nodes: nothing to run, the caller's values are its values.
    let fed: HashMap<String, (Port, Vec<u32>)> = match graph.nodes.iter().all(|n| inputs.iter().any(|i| i.node == n.id)) {
        true => inputs
            .iter()
            .filter(|i| nodes.contains(&i.node))
            .map(|i| (i.node.clone(), (i.port().clone(), i.given().cloned().unwrap_or_else(|| crate::input::empty(i.port())))))
            .collect(),
        false => HashMap::new(),
    };
    let runs = fed.is_empty();
    // Made only of gates (and the nodes standing for what they read): an asynchronous node,
    // run only on a value arriving, woken when one joins what it reads.
    let on_arrival = !arrivals.is_empty() && graph.nodes.iter().all(|n| arriving.contains(&n.id) || gates.iter().any(|g| g.node == n.id));
    if on_arrival {
        arrivals.iter().for_each(|a| a.shared.read_by(&shared));
    }
    let given_names: HashSet<String> = inputs.iter().filter(|i| i.given().is_some()).map(|i| i.node.clone()).collect();
    let given_sources = sources.clone();
    let seen = compiled(&graph);
    let name = format!(
        "producer of {}",
        sources
            .iter()
            .map(|(n, ..)| n.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );
    type Told = Result<(Vec<EdgeShown>, Vec<(String, InputElement)>, Vec<Stated>), Vec<Invalid>>;
    let (tell, told) = mpsc::channel::<Told>();
    let line = shared.clone();
    let links = Arc::new(crate::gate::Links::default());
    let opened = links.clone();
    let thread = std::thread::Builder::new()
        .name(name.clone())
        .spawn(move || {
            crate::gate::opened_into(opened);
            let made = catch_unwind(AssertUnwindSafe(|| {
                make(&graph, &lib, (&arrivals, &gates, &inputs))
            }))
            .unwrap_or_else(|panic| {
                Err(vec![invalid(
                    "the compiler",
                    format!("panicked: {}", panic_text(&*panic)),
                )])
            });
            let mut program = match made {
                Ok(p) if !runs => {
                    // Nothing to run: the caller gives its values.
                    let _ = tell.send(Ok((p.edges().to_vec(), p.input_elements(), p.stated())));
                    return;
                }
                Ok(p) => {
                    let _ = tell.send(Ok((p.edges().to_vec(), p.input_elements(), p.stated())));
                    p
                }
                Err(e) => {
                    let _ = tell.send(Err(e));
                    return;
                }
            };
            let remake = |program: &mut Program, remade: &mut Remade| {
                let make = remade.make.take().expect("made once");
                let made = catch_unwind(AssertUnwindSafe(|| {
                    program.anew(&remade.graph, &lib, (&remade.arrivals, &remade.gates, &remade.inputs), make)
                }));
                made.unwrap_or_else(|panic| Err(vec![invalid("the compiler", format!("panicked: {}", panic_text(&*panic)))]))
            };
            let run = catch_unwind(AssertUnwindSafe(|| produce(&mut program, &line, sources, &remake, on_arrival)));
            if let Err(panic) = run {
                let mut locked = line.lock();
                locked.failed = Some(Failure {
                    at: "the producer's thread".into(),
                    reason: format!("panicked: {}", panic_text(&*panic)),
                });
                // Asked since, never made: those asking are told the thread ended.
                locked.changes.clear();
                drop(locked);
                line.joined();
            }
        })
        .map_err(|e| vec![invalid(&name, format!("its thread could not start: {e}"))])?;
    match told.recv() {
        // Its own input nodes, not the arriving ones.
        Ok(Ok((shown, inputs, stated))) => {
            let mut producer = Producer {
                inputs: inputs.into_iter().filter(|(n, _)| !arriving.contains(n)).collect(),
                nodes,
                called,
                shared,
                thread: Some(thread),
                links,
                edges: edges.into_iter().zip(shown).collect(),
                stated,
                fed,
                sources: given_sources,
                compiled: seen,
                engines,
            };
            // A value the text gives is the first.
            let given: Vec<(String, Vec<u32>)> = producer.fed.iter().filter(|(n, _)| given_names.contains(n.as_str())).map(|(n, (_, w))| (n.clone(), w.clone())).collect();
            for (n, w) in given {
                producer.give(&n, &w).map_err(|e| vec![invalid(&n, e)])?;
            }
            Ok(producer)
        }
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

/// How a producer's thread compiles its program anew from a part ([`Change::Remake`]).
type Remake<'a> = dyn Fn(&mut Program, &mut Remade) -> Result<(Program, Mapping), Vec<Invalid>> + 'a;

/// The producer's loop: changes asked between runs; a run once its readers' size is known,
/// while fewer values than may wait do wait for each part reading it that is not on a cycle
/// with it, and nothing it finished waits to be given (`on_arrival`: and a value waits for it);
/// what it finished given once every part reading it has room; until told to stop or failed.
/// Its program reads the producers it takes values from as the frame does.
/// Compiled anew ([`Change::Remake`]), its program takes over what runs where told
/// ([`Change::TakeOver`]) and its sources are the new ones; what it finished and has not given
/// yet is given to the sources still there whose values are made of the same.
fn produce(program: &mut Program, shared: &Shared, mut sources: Vec<Given>, remake: &Remake, on_arrival: bool) {
    // What the last run finished, per source node, until given.
    let mut finished: Option<Vec<(String, Vec<Words>)>> = None;
    // Compiled anew, beside the program running.
    let mut anew: Option<((Program, Mapping), Remade)> = None;
    let mut line = shared.lock();
    loop {
        if let Some((change, tell)) = line.changes.pop_front() {
            drop(line);
            let _ = tell.send(match change {
                Change::Knob(node, knob, value) => program.set_knob(&node, &knob, value),
                Change::TryKnob(node, knob, value) => program.try_knob(&node, &knob, value),
                Change::Input(node, element, words) => program.give_input(&node, &element, words),
                Change::Field(node, field, value) => program.give_input_field(&node, &field, value),
                Change::Remake(mut remade, back) => {
                    let _ = back.send(remake(program, &mut remade).map(|made| {
                        let shown = made.0.edges().to_vec();
                        anew = Some((made, *remade));
                        shown
                    }));
                    Ok(())
                }
                Change::TakeOver(now) => {
                    if let Some((made, remade)) = anew.take().filter(|_| now) {
                        program.become_anew(made);
                        sources = remade.sources;
                        finished.iter_mut().for_each(|f| f.retain(|(node, _)| !remade.changed.contains(node)));
                    }
                    Ok(())
                }
            });
            line = shared.lock();
            continue;
        }
        if line.stop {
            return;
        }
        if line.paused {
            line = shared.sleep(line);
            continue;
        }
        if let Some(values) = &finished {
            if line.queues.values().all(Queue::takes) {
                for (node, _, readers) in &sources {
                    let Some((_, words)) = values.iter().find(|(n, _)| n == node) else { continue };
                    for r in readers {
                        let queue = line.queues.get_mut(&(node.clone(), *r)).expect("made with the producer");
                        if !queue.has_room() {
                            queue.values.pop_front();
                        }
                        queue.values.push_back(words.clone());
                    }
                }
                finished = None;
                drop(line);
                shared.joined();
                line = shared.lock();
            } else {
                line = shared.sleep(line);
            }
            continue;
        }
        let room = line.queues.values().all(|q| q.in_cycle || q.takes());
        // Run only on a value arriving: the producers it reads start once it is started.
        if on_arrival && line.started {
            program.start_producers();
        }
        if line.failed.is_some() || !line.started || !room || (on_arrival && !program.value_waits()) {
            line = shared.sleep(line);
            continue;
        }
        line.running = true;
        drop(line);
        let out = program.frame();
        line = shared.lock();
        line.running = false;
        match out {
            Ok(values) => {
                let words: Result<Vec<(String, Vec<Words>)>, Failure> = sources
                    .iter()
                    .map(|(node, gifts, _)| {
                        let words: Result<Vec<Words>, Failure> = gifts
                            .iter()
                            .map(|gift| match gift {
                                Gift::Stored(name) => Ok(values
                                    .iter()
                                    .find(|o| o.name == *name)
                                    .map(|o| (o.words.clone(), o.extent))
                                    .expect("every asynchronous output is stored")),
                                Gift::Open(ids, values, empties) => program.closure_words(ids, values, empties).map(|w| (w.into(), None)),
                            })
                            .collect();
                        Ok((node.clone(), words?))
                    })
                    .collect();
                match words {
                    Ok(w) => finished = Some(w),
                    Err(f) => line.failed = Some(f),
                }
            }
            Err(f) => line.failed = Some(f),
        }
        if line.failed.is_some() {
            // Readers run only on a value arriving take the failure.
            drop(line);
            shared.joined();
            line = shared.lock();
        }
    }
}
