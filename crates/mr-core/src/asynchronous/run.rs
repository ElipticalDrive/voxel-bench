//! Running a part: its program stepped by the scheduler, what its runs give the parts reading it,
//! and how that arrives in a reader's program.
use std::{
    collections::{HashMap, HashSet},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, Mutex, MutexGuard, TryLockError, Weak},
};

use crate::{
    Component, Domain, DynNode, FnDecl, Io, Library, Port, Stored,
    compile::{Failure, Known, Program, Since, panic_text},
    input::InputSet,
    model::{Out, Write},
    scheduler::{Scheduler, Step, Task, Work, waiting as waiting_for},
};
use super::{open::{Gift, HandedClosure}, queue::{Line, Queue, ReadBy, Reader, Words, changes}};

/// A part as the scheduler and the parts reading it see it: its line and what runs it.
pub(super) struct Shared {
    pub(super) line: Mutex<Line>,
    /// Its program and what goes with it, held for the length of a step or of a change; none
    /// where it runs nothing (made only of input nodes, or the caller's), after a crash past
    /// what its program contains, and once its producer is dropped. Locked before `line`.
    pub(super) program: Mutex<Option<PartProgram>>,
    pub(super) task: Task,
    pub(super) scheduler: Arc<Scheduler>,
    /// The lines of the producers reading it that run only on a value arriving: woken when a
    /// value joins its queues.
    pub(super) readers: Mutex<Vec<Weak<Shared>>>,
}

/// Why no change is made to a producer's program.
pub(super) enum Stopped {
    /// It had failed.
    Failed(Failure),
    /// It crashed past what its program contains, as the change waited or in it.
    Ended,
}

impl Stopped {
    /// Said of a change at `node`.
    pub(super) fn said(self, node: &str) -> String {
        match self {
            Stopped::Failed(f) => f.to_string(),
            Stopped::Ended => format!("{node}: its producer's thread ended"),
        }
    }
}

impl Shared {
    /// A part's, run on the group of cores `home` of `scheduler`.
    pub(super) fn new(scheduler: &Arc<Scheduler>, home: usize) -> Arc<Shared> {
        Arc::new(Shared {
            line: Mutex::default(),
            program: Mutex::default(),
            task: Task::on(home),
            scheduler: scheduler.clone(),
            readers: Mutex::default(),
        })
    }

    pub(super) fn lock(&self) -> MutexGuard<'_, Line> {
        self.line.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// What runs it, once no other holds it: its holder may need a core to go on, so waiting
    /// for it holds none.
    pub(super) fn program(&self) -> MutexGuard<'_, Option<PartProgram>> {
        let locked = || self.program.lock().unwrap_or_else(|e| e.into_inner());
        match self.program.try_lock() {
            Ok(program) => program,
            Err(TryLockError::Poisoned(e)) => e.into_inner(),
            Err(TryLockError::WouldBlock) => waiting_for(locked),
        }
    }

    /// Something changed for the producer, `line` its line locked: the scheduler steps it.
    pub(super) fn rouse(self: &Arc<Self>, line: &Line) {
        if line.has_program {
            self.scheduler.rouse(self.clone());
        }
    }

    /// Makes `change` to its program between two of its runs, on the thread asking: a run under
    /// way ends first, and none starts meanwhile.
    pub(super) fn change<T>(self: &Arc<Self>, change: impl FnOnce(&mut PartProgram) -> T) -> Result<T, Stopped> {
        {
            let mut line = self.lock();
            if let Some(f) = &line.failed {
                return Err(Stopped::Failed(f.clone()));
            }
            line.asked += 1;
            line.asked_in_runs += u64::from(line.in_run);
        }
        let out = self.contained(&mut self.program(), |r| {
            // What was set before it, first.
            let set = std::mem::take(&mut self.lock().set);
            r.take(&set);
            change(r)
        });
        let mut line = self.lock();
        line.asked -= 1;
        self.rouse(&line);
        out.ok_or(Stopped::Ended)
    }

    /// `work` on what runs the part, if anything does; a crash in it (past what its program
    /// contains) fails the part, its program dropped.
    fn contained<T>(&self, program: &mut Option<PartProgram>, work: impl FnOnce(&mut PartProgram) -> T) -> Option<T> {
        let on = program.as_mut()?;
        let links = on.links.clone();
        let out = catch_unwind(AssertUnwindSafe(|| crate::gate::opening_into(&links, || work(on))));
        out.map_err(|panic| {
            let mut line = self.lock();
            line.in_run = false;
            line.has_program = false;
            line.failed = Some(Failure::new("the producer's thread", format!("panicked: {}", panic_text(&*panic))));
            drop(line);
            drop_contained(program.take());
            self.joined();
        })
        .ok()
    }

    /// `reader` is woken when a value joins this line's queues.
    pub(super) fn read_by(&self, reader: &Arc<Shared>) {
        let mut readers = self.readers.lock().unwrap_or_else(|e| e.into_inner());
        readers.retain(|r| r.strong_count() > 0);
        if !readers.iter().any(|r| std::ptr::eq(r.as_ptr(), Arc::as_ptr(reader))) {
            readers.push(Arc::downgrade(reader));
        }
    }

    /// A value joined its queues: wakes the producers reading it that wait for one. Called
    /// with its own line unlocked (a reader's step locks its line, then this one).
    pub(super) fn joined(&self) {
        let readers: Vec<Arc<Shared>> = self.readers.lock().unwrap_or_else(|e| e.into_inner()).iter().filter_map(Weak::upgrade).collect();
        for r in readers {
            r.rouse(&r.lock());
        }
    }

    /// Per source node as drawn, the values every part reading it took so far (a part made
    /// only of gates is not the edge's reader: its gates hand the values on; an observation is
    /// an output of the caller's part, no edge's queue).
    pub(super) fn arrived(&self) -> Vec<(String, u64)> {
        self.per_node(|q| (!matches!(q.by, ReadBy::Edge { to_gates: true, .. })).then_some(q.taken), u64::min)
    }

    /// Per source node as drawn ([`Queue::shown`]) with any queue of an edge `of` counts, `of`
    /// each such queue joined over the parts reading it by `join` (nodes at zero too: the
    /// program joins them over its producers, [`Program::arrived`]). The queue of an observation
    /// or of an output is left out: it holds an output of the caller's part, which no edge as
    /// drawn reads.
    pub(super) fn per_node(&self, of: impl Fn(&Queue) -> Option<u64>, join: impl Fn(u64, u64) -> u64) -> Vec<(String, u64)> {
        let line = self.lock();
        let mut per: HashMap<&str, u64> = HashMap::new();
        for queue in line.queues.values().filter(|q| matches!(q.by, ReadBy::Edge { .. })) {
            let Some(n) = of(queue) else { continue };
            let k = per.entry(&queue.shown).or_insert(n);
            *k = join(*k, n);
        }
        per.into_iter().map(|(n, k)| (n.to_string(), k)).collect()
    }
}

impl Work for Shared {
    fn task(&self) -> &Task {
        &self.task
    }

    fn step(&self) -> Step {
        self.contained(&mut self.program(), |r| r.step(self)).unwrap_or(Step::Waits)
    }
}

/// Drops `what`, a crash in that changing nothing.
pub(super) fn drop_contained<T>(what: T) {
    let _ = catch_unwind(AssertUnwindSafe(move || drop(what)));
}

/// What a run finished of a source node: the words it hands on, and the switches they were made
/// since.
pub(super) type Finished = (String, Vec<Words>, Since);

/// What runs a producer's part: its program and what its runs give.
pub(super) struct PartProgram {
    pub(super) program: Program,
    /// Its source nodes read by other parts.
    pub(super) sources: Vec<Given>,
    /// It is made only of gates: run only on a value arriving.
    pub(super) on_arrival: bool,
    /// What the last run finished, per source node, until given.
    pub(super) finished: Option<Vec<Finished>>,
    /// The links its gates opened.
    pub(super) links: Arc<crate::gate::Links>,
}

impl PartProgram {
    /// One step of the part `shared`: gives what it finished once every part reading it has
    /// room; with nothing to give, a run, once its readers run, while fewer values than may
    /// wait do wait for each part reading it that is not on a cycle with it (`on_arrival`: and
    /// a value waits for it), what it finished given at once where there is room; no run while
    /// nothing that runs reads any of its queues ([`Queue::unread`]). Its program reads the
    /// producers it takes values from as the caller's does.
    fn step(&mut self, shared: &Shared) -> Step {
        let line = shared.lock();
        if line.held() {
            return Step::Waits;
        }
        if self.finished.is_some() {
            return if self.give(shared, line) { Step::Gave } else { Step::Waits };
        }
        if line.queues.values().all(|q| q.unread) {
            return Step::Waits;
        }
        let mut line = line;
        // Run only on a value arriving: the producers it reads start once it is started.
        if self.on_arrival && line.started {
            self.program.start_producers();
        }
        let room = line.queues.values().all(|q| q.in_cycle() || q.takes());
        if line.failed.is_some() || !line.started || !room || (self.on_arrival && !self.program.value_waits()) {
            return Step::Waits;
        }
        line.in_run = true;
        line.begun += 1;
        let set = std::mem::take(&mut line.set);
        drop(line);
        self.take(&set);
        let out = self.run();
        let restarted = self.program.restarted();
        let mut line = shared.lock();
        line.in_run = false;
        line.restarted.extend(restarted);
        match out {
            Ok(finished) => {
                self.finished = Some(finished);
                if !line.paused && line.has_program {
                    self.give(shared, line);
                }
            }
            Err(f) => {
                line.failed = Some(f);
                drop(line);
                // Readers run only on a value arriving take the failure.
                shared.joined();
            }
        }
        Step::Ran
    }

    /// Its input nodes take what the caller set at them ([`Line::set`]), each found a value of
    /// its node as it was set (of changes, all set since, joined; one of changes set nothing
    /// holds the empty value, as its program left it after its last run:
    /// [`crate::Program::next_values`]); those of a failed program nothing.
    fn take(&mut self, set: &[InputSet]) {
        if self.program.failure().is_some() {
            return;
        }
        for i in set {
            if let Some((element, words)) = &i.words {
                self.program.give_input(&i.name, element, words.one()).expect("checked where it was set");
            }
            for (field, v) in &i.fields {
                self.program.give_input_field(&i.name, field, *v).expect("checked where it was set");
            }
        }
    }

    /// One run of its program: per source node, what it hands on.
    fn run(&mut self) -> Result<Vec<Finished>, Failure> {
        let values = self.program.next_values()?;
        let program = &mut self.program;
        let mut words = |gift: &Gift| match gift {
            Gift::Stored(name) => {
                let of = values.iter().find(|o| o.name == *name).expect("every asynchronous output is stored");
                Ok((of.words.clone(), of.extent))
            }
            Gift::Open(ids, values, empties) => program.closure_words(ids, values, empties).map(|w| (w.into(), None)),
        };
        let mut all = vec![];
        for Given { node, gifts, .. } in &self.sources {
            all.push((node.clone(), gifts.iter().map(&mut words).collect::<Result<_, _>>()?));
        }
        let since = |of: &String| self.program.known().since(of);
        Ok(all.into_iter().zip(&self.sources).map(|((node, words), s)| (node, words, since(&s.of))).collect())
    }

    /// Gives what it finished to the parts reading it, `line` the line of `shared`, if each has
    /// room; whether it did.
    fn give(&mut self, shared: &Shared, mut line: MutexGuard<Line>) -> bool {
        if !line.queues.values().all(Queue::takes) {
            return false;
        }
        let values = self.finished.take().expect("finished");
        // The run that finished them: none begins before they are given.
        let run = line.begun;
        for Given { node, readers, .. } in &self.sources {
            let Some((_, words, since)) = values.iter().find(|(n, ..)| n == node) else { continue };
            for r in readers {
                let queue = line.queues.get_mut(&(node.clone(), r.clone())).expect("made with the producer");
                queue.put(queue.finished(words.clone(), run), since.clone(), false);
            }
        }
        drop(line);
        shared.joined();
        true
    }
}

/// The caller's part as the producer of the producers reading it: what its runs give them.
pub(crate) struct Gives {
    pub(super) shared: Arc<Shared>,
    /// Its source nodes read by producers.
    pub(super) sources: Vec<Given>,
}

impl Gives {
    /// Whether `node` is one of its sources.
    pub(crate) fn gives(&self, node: &str) -> bool {
        self.sources.iter().any(|s| s.node == node)
    }

    /// The names of the caller's outputs it gives.
    pub(crate) fn names(&self) -> impl Iterator<Item = &String> {
        self.gifts().filter_map(Gift::stored)
    }

    /// What it gives.
    pub(crate) fn gifts(&self) -> impl Iterator<Item = &Gift> {
        self.sources.iter().flat_map(|s| &s.gifts)
    }

    /// After a run: per source, the words of each output it gives ([`Gift`]) join the values
    /// waiting for each producer reading it; where as many as may wait are waiting, they
    /// replace the oldest, counted. The caller never waits. `known`: the switches they were made
    /// since.
    pub(crate) fn give(&self, known: &Known, mut words: impl FnMut(&Gift) -> Words) {
        let values: Vec<Vec<Words>> = self
            .sources
            .iter()
            .map(|s| s.gifts.iter().map(&mut words).collect())
            .collect();
        let mut line = self.shared.lock();
        for (Given { node, of, readers, .. }, value) in self.sources.iter().zip(values) {
            for r in readers {
                let queue = line.queues.get_mut(&(node.clone(), r.clone())).expect("made with the caller's gives");
                queue.put(value.clone(), known.since(of), true);
            }
        }
        self.shared.rouse(&line);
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
#[derive(Clone)]
pub(crate) struct Feed(pub(super) Arc<Shared>, pub(super) Vec<(String, Reader)>);

impl Feed {
    /// At the start of a run of its reader: tells the producer its reader runs and takes the
    /// oldest value waiting in each of the reader's queues (of changes, every one:
    /// [`Queue::take`]), of those made since what the reader awaits (`known`); per arriving node a
    /// value was taken for, the switches it was made since, in `taken`; the producer's failure, if
    /// it failed. `kept`: the run may be left, what it took to be taken again ([`Feed::left`]).
    pub(crate) fn next(&self, known: &Known, taken: &mut Vec<(String, Since)>, kept: bool) -> Option<Failure> {
        let mut line = self.0.lock();
        line.started = true;
        for key in &self.1 {
            let queue = line.queues.get_mut(key).expect("made with the arriving node");
            let first = !std::mem::replace(&mut queue.started, true);
            let takes = |since: &Since| known.takes(&key.0, since);
            let took = match queue.again.take().filter(|(_, since)| takes(since)) {
                None if first && queue.in_cycle() => None,
                None => queue.take(takes),
                again => again,
            };
            queue.kept = took.clone().filter(|_| kept);
            queue.held = took.map(|(words, since)| {
                taken.push((key.0.clone(), since));
                words
            });
        }
        self.0.rouse(&line);
        line.fails().cloned()
    }

    /// The run of its reader is left: the next takes what it took.
    pub(crate) fn left(&self) {
        let mut line = self.0.lock();
        for key in &self.1 {
            let queue = line.queues.get_mut(key).expect("made with the arriving node");
            queue.again = queue.kept.take();
        }
    }

    /// What was taken for the arriving nodes `nodes` is none any more: never handed on.
    pub(crate) fn forget(&self, nodes: &[String]) {
        if nodes.is_empty() {
            return;
        }
        let mut line = self.0.lock();
        for key in self.1.iter().filter(|k| nodes.contains(&k.0)) {
            line.queues.get_mut(key).expect("made with the arriving node").held = None;
        }
    }

    /// The changes waiting for arriving node `node`, or being made for it, change nothing
    /// ([`Queue::empty`]).
    pub(crate) fn empty(&self, node: &str) {
        let mut line = self.0.lock();
        let begun = line.begun;
        for key in self.1.iter().filter(|k| k.0 == node) {
            if let Some(queue) = line.queues.get_mut(key) {
                queue.empty(begun);
            }
        }
    }

    /// Before a run of a reader run only on a value arriving: tells the producer its reader
    /// runs, taking nothing; the producer's failure, if it failed.
    pub(crate) fn start(&self) -> Option<Failure> {
        let mut line = self.0.lock();
        if !line.started {
            line.started = true;
            self.0.rouse(&line);
        }
        line.fails().cloned()
    }

    /// Whether a value waits in any of its reader's queues, or the producer failed (its reader
    /// runs to take the failure).
    pub(crate) fn waiting(&self) -> bool {
        let line = self.0.lock();
        line.fails().is_some() || self.1.iter().map(|key| &line.queues[key]).any(|q| q.again.is_some() || !q.values.is_empty())
    }
}

/// The producers a program holding these arriving nodes reads, each once: of those arriving
/// nodes something in it reads (`read`, by name).
pub(crate) fn feeds(arrivals: &[Arrival], read: &HashSet<String>) -> Vec<Feed> {
    let mut feeds: Vec<Feed> = vec![];
    for a in arrivals.iter().filter(|a| read.contains(&a.node)) {
        let key = (a.node.clone(), a.reader.clone());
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
    pub(super) ports: Vec<Port>,
    pub(super) outs: Vec<Out>,
    /// Per output, for open functions, what they are made over: the reading program
    /// makes them again ([`Arrival::opened`]); the arriving node writes no such output.
    pub(super) opened: Vec<Option<HandedClosure>>,
    pub(super) shared: Arc<Shared>,
    pub(super) reader: Reader,
    /// For an observed edge a producer reads: the observation's name.
    pub(crate) observed: Option<String>,
    /// An output another part makes: in a run in which nothing arrived it holds the last value
    /// that did (the empty value before the first), not the empty value; of a type whose
    /// values are changes, the empty value (no change twice).
    pub(super) holds: bool,
    /// The nodes of the reading part whose values, given to other parts, its values are made of:
    /// it is what comes back of them.
    pub(crate) back: Vec<String>,
    /// Every node its values are made of, of whatever parts.
    pub(crate) behind: Vec<String>,
    /// The input nodes its values are made of through nodes holding no state, of whatever parts:
    /// given again, they fill again the state made of it.
    pub(crate) fills: Vec<String>,
    /// Its values are made of those input nodes alone: given again, they make again all of them.
    pub(crate) again: bool,
}

/// Made only by the system, from an [`Arrival`].
fn made_by_the_system(_: &crate::Knobs) -> Box<dyn DynNode> {
    unreachable!("an arriving node is made by the system")
}

impl Arrival {
    /// Its declaration: one function, once a run, writing every output, with no code of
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
            pure: false,
            ..FnDecl::new("arrive", Domain::Once)
        }];
        // Open functions arriving are those of the nodes the reading program makes again
        // ([`Arrival::opened`]); the arriving node's own stands for them and is never called.
        if self.outs.contains(&Out::Callable) {
            functions.push(FnDecl { writes: writes(true), apis, ..FnDecl::new("arrived", Domain::Open) });
        }
        Component {
            outputs: self.ports.iter().cloned().map(Port::handed_on).collect(),
            functions,
            ..Component::new(
                "Hands on what an asynchronous producer finished.",
                crate::node_maker(made_by_the_system),
            )
        }
    }

    /// Per output carrying open functions: its index, what they are made over, and where their
    /// state words arrive.
    pub(crate) fn opened(&self) -> Vec<(usize, HandedClosure, Tap)> {
        self.opened
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                let tap = Tap::Queue(Waiting { shared: self.shared.clone(), key: (self.node.clone(), self.reader.clone()), at: i });
                Some((i, c.clone()?, tap))
            })
            .collect()
    }

    pub(crate) fn receiver(&self) -> Box<dyn DynNode> {
        Box::new(Receiver {
            node: self.node.clone(),
            reader: self.reader.clone(),
            stored: self
                .ports
                .iter()
                .zip(&self.outs)
                .map(|(p, &how)| (how != Out::Callable).then(|| p.stored.expect("checked: stored")))
                .collect(),
            shared: self.shared.clone(),
            extents: vec![],
            last: self.holds.then_some(None),
            changes: changes(&self.ports, &self.opened).iter().map(Option::is_some).collect(),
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
    /// Where it holds the last value that arrived ([`Arrival::holds`]): that value, if one did.
    last: Option<Option<Vec<Words>>>,
    /// Per output, whether its type's values are changes: one held is not handed on again.
    changes: Vec<bool>,
}

/// `old`, a node object a program takes over, hands on what arrives where `new`, the one made for
/// that program, does, if it hands on such: its producer may be another one, started since.
pub(crate) fn arrive_as(old: &mut dyn DynNode, new: &dyn DynNode) {
    if let (Some(old), Some(new)) = (old.as_any_mut().downcast_mut::<Receiver>(), new.as_any().downcast_ref::<Receiver>()) {
        (old.shared, old.reader) = (new.shared.clone(), new.reader.clone());
    }
}

impl DynNode for Receiver {
    fn call(&mut self, _: usize, io: &mut Io) {
        let arrived = {
            let mut line = self.shared.lock();
            let queue = line
                .queues
                .get_mut(&(self.node.clone(), self.reader.clone()))
                .expect("made with the arriving node");
            queue.held.take()
        };
        let fresh = arrived.is_some();
        let arrived = match &mut self.last {
            Some(last) if arrived.is_none() => last.clone(),
            Some(last) => {
                last.clone_from(&arrived);
                arrived
            }
            None => arrived,
        };
        self.extents.clear();
        for (i, stored) in self.stored.iter().enumerate() {
            let (words, extent) = match &arrived {
                Some(a) if fresh || !self.changes[i] => (&a[i].0[..], a[i].1),
                _ => (&[][..], None),
            };
            let Some(stored) = stored else {
                self.extents.push(None);
                continue;
            };
            if !io.wants(i) {
                self.extents.push(None);
                continue;
            }
            io.outputs[i] = Some((stored.download)(words, None, stored.held));
            self.extents.push(extent);
        }
    }

    fn extents(&self) -> Vec<Option<[u32; 2]>> {
        self.extents.clone()
    }
}

/// A source node read asynchronously as its producer gives it.
#[derive(Clone)]
pub(super) struct Given {
    pub(super) node: String,
    /// The node making it: itself, but where `node` stands for an output or an observation.
    pub(super) of: String,
    /// What it hands on per output read so.
    pub(super) gifts: Vec<Gift>,
    /// The parts reading it.
    pub(super) readers: Vec<Reader>,
}

/// Where a reading program takes the state words of open functions that arrived.
pub(crate) enum Tap {
    /// The value its part took this run of a producer's line, at one output.
    Queue(Waiting),
    /// What its input node of this name was given last: they are made over nodes of another
    /// machine's part of the program, their words given as any value entering ([`crate::far`]).
    Input(String),
    /// What the run of a far machine, the node of this id, gave as it ended, within the run: the
    /// open function of this number among those it gives.
    Run(String, usize),
}

/// Where a value waits on a producer's line: the queue of one reader, and the output.
pub(crate) struct Waiting {
    shared: Arc<Shared>,
    key: (String, Reader),
    at: usize,
}

impl Tap {
    /// The arriving node whose queue it takes from, if it does.
    pub(crate) fn arriving(&self) -> Option<&str> {
        match self {
            Tap::Queue(w) => Some(&w.key.0),
            Tap::Input(_) | Tap::Run(..) => None,
        }
    }

    /// Of a producer's line: the words that arrived this run, if any did (taken: once a run).
    pub(crate) fn take(&self) -> Option<Arc<[u32]>> {
        let Tap::Queue(Waiting { shared, key, at }) = self else { return None };
        let mut line = shared.lock();
        let queue = line.queues.get_mut(key).expect("made with the arriving node");
        queue.held.as_mut().map(|held| std::mem::take(&mut held[*at].0))
    }
}
