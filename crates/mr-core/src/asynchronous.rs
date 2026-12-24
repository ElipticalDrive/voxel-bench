//! Asynchronous edges: values arriving at times not known in advance, their reader never waiting.
//!
//! An edge marked `async` splits the graph into parts joined by the other edges, but for those from
//! an input node: an input node joins no parts by being read, every part reading it holding it and
//! reading the value the caller set (only what requires alignment with it, a group joining it, is
//! one part with it). Its producer is the part joined to its source; that part is a program of its
//! own, a task of the scheduler ([`crate::scheduler`]), which runs it again and again as long as
//! what it needs is there, each run finishing one value of every asynchronous output it has. The
//! rest (the part holding the graph's outputs where one does, and any part feeding no asynchronous
//! edge of another part) is the caller's part, run each time the caller asks for its outputs' next
//! values. Every part reading an asynchronous edge of another program, the caller's or a producer
//! alike, holds where the source node was a node of the system's own with the same id and outputs
//! ([`Arrival`]), whose one function hands on, once a run of that part's program, the value it took
//! when the run started: the oldest the producer finished and the part had not taken, in its stored
//! form, so each value in exactly one run of each reading part, oldest first; the empty value of
//! its type in a run in which none had arrived. An edge whose source the reading program runs
//! itself (the caller's part feeding itself, a producer feeding itself) is a late edge of that
//! program: each value its source finishes reaches the input in the program's next run, the empty
//! value in its first.
//!
//! Outputs made by different parts are asynchronous to each other: where two or more parts that
//! run something (not made only of input nodes) make the graph's outputs, each of them is a
//! producer, its outputs reaching the caller's part as an asynchronous edge's values do, through
//! a node standing for each output (`output NAME`); in a run in which none arrived the output
//! holds the last value that did (the empty value before the first). The producer runs one value
//! ahead, waiting until the caller took it. What makes outputs that
//! must arrive together is one part: they are one group's, whose makers are one part, or joined
//! by ordinary edges. The caller's part then holds those nodes and the rest.
//!
//! Two producers provably in lockstep are one: the asynchronous edges between them are ordinary
//! ones of one part, fused by the rules of fusion ([`crate::lockstep`]).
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
//! neither waits for the other. The caller's program owns every producer, and
//! dropping it stops them all. An input node in a producer's part is set by the caller as in its
//! own part, in every part holding it; the value reaches each one's next run, the last where
//! several were set since a run began, the caller never waiting for a run under way.
//!
//! Where the caller's part is the source and a producer the reader, the caller never waits: after
//! each run its value joins those waiting for the producer, and when as many as the edge's knob
//! lets wait are waiting untaken, the newest value replaces the oldest of them (of a type of
//! changes, it joins the newest of them); how many were replaced is counted ([`Program::replaced`]). With `waiting=inf` none is. A part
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
//! parts reading it (their programs fail, as for a crash in them), and so on to the caller's. A
//! knob of a producer's node, at any depth, is changed by the thread asking, between two
//! of its runs; the values already waiting still arrive, as they were made (open functions
//! with the knobs their nodes' state was made with, which cross beside it).
//!
//! A type may state that its values are changes and how two of them join ([`Port::changes`],
//! [`crate::ChangesJoin`]): then a run of a part reading it takes every value waiting, joined by
//! that join in one call ([`Queue::take`]), not only the oldest, so a reader slower than its writer holds its writer back no further than the edge's
//! knob says and loses none; an output another part makes holds no change twice (in a run in
//! which none arrived, the empty value); an input node of such a type in a producer's part,
//! set several times since a run began, takes them all, joined, and the empty value in a run
//! after one in which nothing was set; where as many wait as the knob lets and the writer is
//! not held back, a value of changes joins the newest waiting ([`Queue::put`]), none lost or
//! counted as replaced. That join is the only one. A value waiting stays on its
//! line, as the producer's state does, across a recompile or a feature switch keeping the
//! producer ([`Split::install`]). While it works a part may ask whether a newer value waits
//! for it ([`crate::Io::newer_waits`]); one that never asks pays nothing.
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
//! (over its source's state as the run before ended), through an asynchronous edge as they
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
    sync::{Arc, Mutex, MutexGuard, TryLockError, Weak},
};

use crate::input::InputSet;
use crate::{
    Component, Domain, DynNode, FnDecl, Io, Library, Port, Stored,
    check::Stated,
    compile::{Checked, EdgeShown, Engine, Failure, Invalid, Mapping, Merge, Options, Program, panic_text, plan_nodes},
    input::InputElement,
    gate::Gate,
    graph::{EdgeSpec, End, Graph, NodeSpec},
    lockstep::{self, Crossed},
    model::{KnobDecl, Out, Write},
    scheduler::{Scheduler, Step, Task, Work, waiting as waiting_for},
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

/// The producers of a program ([`Program::asked_in_runs`]).
pub struct AskedInRuns(Vec<Arc<Shared>>);

impl AskedInRuns {
    /// How many changes (a knob, a compiling anew) were asked of them so far while a
    /// run of theirs was under way: each counted once it waits for that run to end.
    pub fn count(&self) -> u64 {
        self.0.iter().map(|s| s.lock().asked_in_runs).sum()
    }
}

/// [`AskedInRuns`] of `producers`.
pub(crate) fn asked_in_runs(producers: &[Producer]) -> AskedInRuns {
    AskedInRuns(producers.iter().map(|p| p.shared.clone()).collect())
}

/// A part reading an asynchronous edge: the caller's part, or the producer of that index.
type Reader = Option<usize>;

/// What a producer and the parts reading it share.
#[derive(Default)]
struct Line {
    /// Whether a part reading it ran; the producer runs only from then.
    started: bool,
    /// Per source node and part reading it, what waits for that part.
    queues: HashMap<(String, Reader), Queue>,
    failed: Option<Failure>,
    /// It has a program to run ([`Shared::running`]): rousing it means something.
    runs: bool,
    /// How many changes wait for its program or are being made to it ([`Shared::change`]): it
    /// starts no run meanwhile.
    asked: usize,
    /// Programs are being compiled anew: the producer runs nothing and gives nothing.
    paused: bool,
    /// A run of the producer is under way.
    running: bool,
    /// How many runs of the producer began.
    begun: u64,
    /// Changes asked of the producer while a run of its was under way.
    asked_in_runs: u64,
    /// What the caller set at its input nodes since its last run began: taken as the next
    /// begins, so a caller setting one never waits for a run under way.
    set: Vec<InputSet>,
}

impl Line {
    /// Whether the producer is to start nothing now: it stops with its program, a change waits
    /// for it, or programs are being compiled anew.
    fn held(&self) -> bool {
        !self.runs || self.asked > 0 || self.paused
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
            s.rouse(&line);
        }
    }
}

/// What a source's values are made of, per output read asynchronously: its type and, for open
/// functions, what the ports of the nodes they are made over hold ([`crate::parts`]).
type Carries = Vec<(TypeId, Vec<crate::parts::Held>)>;

/// Per output read asynchronously, where its type's values are changes ([`Port::changes`]), how
/// they join.
fn changes(ports: &[Port], closures: &[Option<Closure>]) -> Vec<Option<crate::ChangesJoin>> {
    ports.iter().zip(closures).map(|(p, c)| p.changes.filter(|_| c.is_none())).collect()
}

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
    /// Per place waiting, oldest first, the values the producer finished there and the part has
    /// not taken (more than one only where values of changes joined a full queue,
    /// [`Queue::put`]), each its asynchronous outputs in their stored form.
    values: VecDeque<Vec<Vec<Words>>>,
    /// What they are made of.
    carries: Carries,
    /// Per output, where its type's values are changes, how they join: where one is, a run of
    /// the reader takes every value waiting ([`Queue::take`]).
    changes: Vec<Option<crate::ChangesJoin>>,
    /// The producer runs only while fewer values than this wait here.
    most: Option<u64>,
    /// Where values of changes pile on the newest waiting ([`Queue::put`]): the pile's words, and
    /// what they were after it was last joined (0: not yet).
    pile: Option<(usize, usize)>,
    /// How many values joined into one in the pile, besides that one, since the last take.
    piled: u64,
    /// How many the part took so far.
    taken: u64,
    /// How many were replaced untaken by a newer value (only where the caller's part gives them).
    replaced: u64,
    /// The value the part took when its run started, until its arriving node hands it on.
    held: Option<Vec<Words>>,
    /// The part reading it is a producer the producer reaches back through asynchronous edges:
    /// the producer starts a run whatever waits here, and gives the value it finished once
    /// there is room (its reader takes one whenever it starts a run, never waiting for it).
    in_cycle: bool,
    /// The part reading it started a run (on a cycle, its first run reads the empty value).
    started: bool,
    /// An observed edge's values for the caller: they never hold the producer, the
    /// newest replacing the oldest where as many as may wait are waiting.
    observed: bool,
    /// Its values cross an edge as drawn, so are reported per source node: not those of an
    /// observation or of an output made by a producer, which reach the caller.
    drawn: bool,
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

    /// Whether an output's type states that its values are changes.
    fn of_changes(&self) -> bool {
        self.changes.iter().any(Option::is_some)
    }

    /// `value` joins those waiting. Where as many wait as may and its writer is not held back:
    /// of changes it joins the newest waiting, taken with it, none lost; any other value
    /// replaces the oldest, counted where `counted`.
    ///
    /// The values piled on the newest are joined into one once their words reach twice what
    /// they were after the last such joining, and at least twice [`crate::PILE_FLOOR`]: what
    /// waits stays within twice the joined size (a join keeping each cell's last change: the
    /// cells changed), and joining costs a constant times the words that arrived.
    fn put(&mut self, value: Vec<Words>, counted: bool) {
        if !self.has_room() {
            if self.of_changes()
                && let Some(newest) = self.values.back_mut()
            {
                let (words, joined) = self.pile.get_or_insert_with(|| (newest.iter().map(|v| words_of(v)).sum(), 0));
                *words += words_of(&value);
                newest.push(value);
                if *words >= 2 * (*joined).max(crate::PILE_FLOOR) {
                    let all = std::mem::take(newest);
                    self.piled += all.len() as u64 - 1;
                    let one = join_all(&self.changes, all).expect("values piled");
                    (*words, *joined) = (words_of(&one), words_of(&one));
                    newest.push(one);
                }
                return;
            }
            self.values.pop_front();
            self.replaced += u64::from(counted);
        }
        self.values.push_back(vec![value]);
    }

    /// What a run of the part reading it takes: the oldest value waiting; where an output's
    /// type states that its values are changes, every value waiting, an output of such a type
    /// holding theirs joined by the type's join in one call, oldest first (the cost of the sum
    /// of their sizes), and any other the newest's.
    fn take(&mut self) -> Option<Vec<Words>> {
        let all: Vec<Vec<Words>> = match self.of_changes() {
            true => self.values.drain(..).flatten().collect(),
            false => self.values.pop_front().into_iter().flatten().collect(),
        };
        self.pile = None;
        self.taken += all.len() as u64 + std::mem::take(&mut self.piled);
        join_all(&self.changes, all)
    }

    /// No value waits.
    fn clear(&mut self) {
        self.values.clear();
        (self.pile, self.piled) = (None, 0);
    }
}

/// The words of a value: its outputs' together.
fn words_of(value: &[Words]) -> usize {
    value.iter().map(|w| w.0.len()).sum()
}

/// `all`, values made one after another, as one: per output of a type of changes (`changes`),
/// theirs joined by its join in one call; any other output the newest's. None of none.
fn join_all(changes: &[Option<crate::ChangesJoin>], all: Vec<Vec<Words>>) -> Option<Vec<Words>> {
    let mut newest = all.last()?.clone();
    if all.len() > 1 {
        for (i, words) in newest.iter_mut().enumerate() {
            let Some(join) = changes[i] else { continue };
            let values: Vec<&[u32]> = all.iter().map(|v| &v[i].0[..]).collect();
            *words = (crate::model::joined(join, &values), None);
        }
    }
    Some(newest)
}

impl Queue {

    /// Whether the producer may give its next value here: there is room, or the queue never
    /// holds it.
    fn takes(&self) -> bool {
        self.observed || self.has_room()
    }
}

/// A part as the scheduler and the parts reading it see it: its line and what runs it.
struct Shared {
    line: Mutex<Line>,
    /// Its program and what goes with it, held for the length of a step or of a change; none
    /// where it runs nothing (made only of input nodes, or the caller's), after a crash past
    /// what its program contains, and once its producer is dropped. Locked before `line`.
    running: Mutex<Option<Running>>,
    task: Task,
    scheduler: Arc<Scheduler>,
    /// The lines of the producers reading it that run only on a value arriving: woken when a
    /// value joins its queues.
    readers: Mutex<Vec<Weak<Shared>>>,
}

/// Why no change is made to a producer's program.
enum Unchanged {
    /// It had failed.
    Failed(Failure),
    /// It crashed past what its program contains, as the change waited or in it.
    Ended,
}

impl Unchanged {
    /// Said of a change at `node`.
    fn said(self, node: &str) -> String {
        match self {
            Unchanged::Failed(f) => f.to_string(),
            Unchanged::Ended => format!("{node}: its producer's thread ended"),
        }
    }
}

impl Shared {
    /// A part's, run on the group of cores `home` of `scheduler`.
    fn new(scheduler: &Arc<Scheduler>, home: usize) -> Arc<Shared> {
        Arc::new(Shared {
            line: Mutex::default(),
            running: Mutex::default(),
            task: Task::on(home),
            scheduler: scheduler.clone(),
            readers: Mutex::default(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Line> {
        self.line.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// What runs it, once no other holds it: its holder may need a core to go on, so waiting
    /// for it holds none.
    fn running(&self) -> MutexGuard<'_, Option<Running>> {
        let locked = || self.running.lock().unwrap_or_else(|e| e.into_inner());
        match self.running.try_lock() {
            Ok(running) => running,
            Err(TryLockError::Poisoned(e)) => e.into_inner(),
            Err(TryLockError::WouldBlock) => waiting_for(locked),
        }
    }

    /// Something changed for the producer, `line` its line locked: the scheduler steps it.
    fn rouse(self: &Arc<Self>, line: &Line) {
        if line.runs {
            self.scheduler.rouse(self.clone());
        }
    }

    /// Makes `change` to its program between two of its runs, on the thread asking: a run under
    /// way ends first, and none starts meanwhile.
    fn change<T>(self: &Arc<Self>, change: impl FnOnce(&mut Running) -> T) -> Result<T, Unchanged> {
        {
            let mut line = self.lock();
            if let Some(f) = &line.failed {
                return Err(Unchanged::Failed(f.clone()));
            }
            line.asked += 1;
            line.asked_in_runs += u64::from(line.running);
        }
        let out = self.contained(&mut self.running(), |r| {
            // What was set before it, first.
            let set = std::mem::take(&mut self.lock().set);
            r.take(&set);
            change(r)
        });
        let mut line = self.lock();
        line.asked -= 1;
        self.rouse(&line);
        out.ok_or(Unchanged::Ended)
    }

    /// `work` on what runs the part, if anything does; a crash in it (past what its program
    /// contains) fails the part, its program dropped.
    fn contained<T>(&self, running: &mut Option<Running>, work: impl FnOnce(&mut Running) -> T) -> Option<T> {
        let on = running.as_mut()?;
        let links = on.links.clone();
        let out = catch_unwind(AssertUnwindSafe(|| crate::gate::opening_into(&links, || work(on))));
        out.map_err(|panic| {
            let mut line = self.lock();
            line.running = false;
            line.runs = false;
            line.failed = Some(Failure {
                at: "the producer's thread".into(),
                reason: format!("panicked: {}", panic_text(&*panic)),
            });
            drop(line);
            drop_contained(running.take());
            self.joined();
        })
        .ok()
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
    /// with its own line unlocked (a reader's step locks its line, then this one).
    fn joined(&self) {
        let readers: Vec<Arc<Shared>> = self.readers.lock().unwrap_or_else(|e| e.into_inner()).iter().filter_map(Weak::upgrade).collect();
        for r in readers {
            r.rouse(&r.lock());
        }
    }

    /// Per source node as drawn, the values every part reading it took so far (a part made
    /// only of gates is not the edge's reader: its gates hand the values on; an observation is
    /// an output of the caller's part, no edge's queue).
    fn arrived(&self) -> Vec<(String, u64)> {
        self.per_node(|q| (!q.to_gates).then_some(q.taken), u64::min)
    }

    /// Per source node as drawn ([`Queue::shown`]) with any queue of an edge `of` counts, `of`
    /// each such queue joined over the parts reading it by `join` (nodes at zero too: the
    /// program joins them over its producers, [`Program::arrived`]). The queue of an observation
    /// or of an output is left out: it holds an output of the caller's part, which no edge as
    /// drawn reads.
    fn per_node(&self, of: impl Fn(&Queue) -> Option<u64>, join: impl Fn(u64, u64) -> u64) -> Vec<(String, u64)> {
        let line = self.lock();
        let mut per: HashMap<&str, u64> = HashMap::new();
        for queue in line.queues.values().filter(|q| q.drawn) {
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
        self.contained(&mut self.running(), |r| r.step(self)).unwrap_or(Step::Waits)
    }
}

/// Drops `what`, a crash in that changing nothing.
fn drop_contained<T>(what: T) {
    let _ = catch_unwind(AssertUnwindSafe(move || drop(what)));
}

/// What runs a producer's part: its program and what its runs give.
struct Running {
    program: Program,
    /// Its source nodes read by other parts.
    sources: Vec<Given>,
    /// It is made only of gates: run only on a value arriving.
    on_arrival: bool,
    /// What the last run finished, per source node, until given.
    finished: Option<Vec<(String, Vec<Words>)>>,
    /// The links its gates opened.
    links: Arc<crate::gate::Links>,
    /// Its input nodes of a type of changes, with what each holds: one set nothing since a run
    /// began holds no change in the next (none taken twice).
    changing: Vec<(String, InputElement)>,
}

impl Running {
    /// One step of the part `shared`: gives what it finished once every part reading it has
    /// room; with nothing to give, a run, once its readers run, while fewer values than may
    /// wait do wait for each part reading it that is not on a cycle with it (`on_arrival`: and
    /// a value waits for it), what it finished given at once where there is room. Its program
    /// reads the producers it takes values from as the caller's does.
    fn step(&mut self, shared: &Shared) -> Step {
        let line = shared.lock();
        if line.held() {
            return Step::Waits;
        }
        if self.finished.is_some() {
            return if self.give(shared, line) { Step::Gave } else { Step::Waits };
        }
        let mut line = line;
        // Run only on a value arriving: the producers it reads start once it is started.
        if self.on_arrival && line.started {
            self.program.start_producers();
        }
        let room = line.queues.values().all(|q| q.in_cycle || q.takes());
        if line.failed.is_some() || !line.started || !room || (self.on_arrival && !self.program.value_waits()) {
            return Step::Waits;
        }
        line.running = true;
        line.begun += 1;
        let set = std::mem::take(&mut line.set);
        drop(line);
        self.take(&set);
        let out = self.run();
        let mut line = shared.lock();
        line.running = false;
        match out {
            Ok(finished) => {
                self.finished = Some(finished);
                if !line.paused && line.runs {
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
    /// its node as it was set (of changes, all set since, joined; one of changes set nothing, the
    /// empty value); those of a failed program nothing.
    fn take(&mut self, set: &[InputSet]) {
        if self.program.failure().is_some() {
            return;
        }
        for (name, element) in &self.changing {
            if !set.iter().any(|i| i.name == *name && i.words.is_some()) {
                self.program.give_input(name, element, Arc::from([])).expect("its own input node");
            }
        }
        for i in set {
            if let Some((element, words)) = &i.words {
                let words = match &i.later {
                    Some((join, later)) => {
                        let values: Vec<&[u32]> = std::iter::once(words).chain(later).map(|w| &w[..]).collect();
                        crate::model::joined(*join, &values)
                    }
                    None => words.clone(),
                };
                self.program.give_input(&i.name, element, words).expect("checked where it was set");
            }
            for (field, v) in &i.fields {
                self.program.give_input_field(&i.name, field, *v).expect("checked where it was set");
            }
        }
    }

    /// One run of its program: per source node, the words it hands on.
    fn run(&mut self) -> Result<Vec<(String, Vec<Words>)>, Failure> {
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
        for (node, gifts, _) in &self.sources {
            all.push((node.clone(), gifts.iter().map(&mut words).collect::<Result<_, _>>()?));
        }
        Ok(all)
    }

    /// Gives what it finished to the parts reading it, `line` the line of `shared`, if each has
    /// room; whether it did.
    fn give(&mut self, shared: &Shared, mut line: MutexGuard<Line>) -> bool {
        if !line.queues.values().all(Queue::takes) {
            return false;
        }
        let values = self.finished.take().expect("finished");
        for (node, _, readers) in &self.sources {
            let Some((_, words)) = values.iter().find(|(n, _)| n == node) else { continue };
            for r in readers {
                let queue = line.queues.get_mut(&(node.clone(), *r)).expect("made with the producer");
                queue.put(words.clone(), false);
            }
        }
        drop(line);
        shared.joined();
        true
    }
}

/// The caller's part as the producer of the producers reading it: what its runs give them.
pub(crate) struct Gives {
    shared: Arc<Shared>,
    /// Its source nodes read by producers: id, what it hands on per output read so (stored:
    /// the name among the caller's outputs, [`given_name`]), the producers reading it.
    sources: Vec<Given>,
}

/// The name under which the caller's program keeps output `port` of `node` that a producer
/// reads: no name of the graph's outputs, which are words.
pub(crate) fn given_name(node: &str, port: &str) -> String {
    format!("given {node}.{port}")
}

impl Gives {
    /// Whether `node` is one of its sources.
    pub(crate) fn gives(&self, node: &str) -> bool {
        self.sources.iter().any(|(n, ..)| n == node)
    }

    /// The names of the caller's outputs it gives.
    pub(crate) fn names(&self) -> impl Iterator<Item = &String> {
        self.sources.iter().flat_map(|(_, gifts, _)| gifts).filter_map(|g| match g {
            Gift::Stored(name) => Some(name),
            Gift::Open(..) => None,
        })
    }

    /// After a run: per source, the words of each output it gives ([`Gift`]) join the values
    /// waiting for each producer reading it; where as many as may wait are waiting, they
    /// replace the oldest, counted. The caller never waits.
    pub(crate) fn give(&self, mut words: impl FnMut(&Gift) -> Words) {
        let values: Vec<Vec<Words>> = self
            .sources
            .iter()
            .map(|(_, gifts, _)| gifts.iter().map(&mut words).collect())
            .collect();
        let mut line = self.shared.lock();
        for ((node, _, readers), value) in self.sources.iter().zip(values) {
            for r in readers {
                let queue = line.queues.get_mut(&(node.clone(), *r)).expect("made with the caller's gives");
                queue.put(value.clone(), true);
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
pub(crate) struct Feed(Arc<Shared>, Vec<(String, Reader)>);

impl Feed {
    /// At the start of a run of its reader: tells the producer its reader runs and takes the
    /// oldest value waiting in each of the reader's queues (of changes, every one:
    /// [`Queue::take`]); the producer's failure, if it failed.
    pub(crate) fn next(&self) -> Option<Failure> {
        let mut line = self.0.lock();
        line.started = true;
        for key in &self.1 {
            let queue = line.queues.get_mut(key).expect("made with the arriving node");
            let first = !std::mem::replace(&mut queue.started, true);
            queue.held = if first && queue.in_cycle { None } else { queue.take() };
        }
        self.0.rouse(&line);
        line.failed.clone()
    }

    /// Before a run of a reader run only on a value arriving: tells the producer its reader
    /// runs, taking nothing; the producer's failure, if it failed.
    pub(crate) fn start(&self) -> Option<Failure> {
        let mut line = self.0.lock();
        if !line.started {
            line.started = true;
            self.0.rouse(&line);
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
    /// An output another part makes: in a run in which nothing arrived it holds the last value
    /// that did (the empty value before the first), not the empty value; of a type whose
    /// values are changes, the empty value (no change twice).
    holds: bool,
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
            io.outputs[i] = Some((stored.download)(words, None, stored.held));
            self.extents.push(extent);
        }
    }

    fn extents(&self) -> Vec<Option<[u32; 2]>> {
        self.extents.clone()
    }
}

/// A part of the graph run by the scheduler, producing values for asynchronous edges.
pub(crate) struct Producer {
    nodes: HashSet<String>,
    /// The nodes of other programs its open functions arriving are made over.
    called: HashSet<String>,
    shared: Arc<Shared>,
    /// The gates' links its program opened: closed when it is dropped, so a value
    /// crossing holds no drop.
    links: Arc<crate::gate::Links>,
    /// Its edges, as its program compiled them, each with its index in the graph split.
    pub(crate) edges: Vec<(usize, EdgeShown)>,
    /// The modes its nodes keep of corner cases ([`Program::stated`]).
    pub(crate) stated: Vec<Stated>,
    /// Its input nodes: name and what each holds.
    pub(crate) inputs: Vec<(String, InputElement)>,
    /// Their ports, by name.
    ports: HashMap<String, Port>,
    /// Its input nodes filling its nodes' state ([`Program::state_inputs`]).
    pub(crate) state_inputs: Vec<String>,
    /// A part made only of input nodes runs nothing: the caller's values are its values. Per
    /// such input node, its type's port and its value now.
    fed: HashMap<String, (Port, Vec<u32>)>,
    sources: Vec<Given>,
    /// Its nodes read asynchronously within it, in lockstep.
    inside: Vec<String>,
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

/// A producer's program compiled anew ([`Producer::remake`]), ready to take over what runs.
struct Anew {
    made: (Program, Mapping),
    /// Its edges, its sources and what it was compiled for.
    edges: Vec<(usize, EdgeShown)>,
    sources: Vec<Given>,
    seen: Compiled,
    /// The sources whose values hold other parts than before.
    changed: HashSet<String>,
}

/// The lines a program's parts run on: those of a running program's producers and of the
/// caller's part as their producer, for a program compiled anew from the same graph (other
/// observations) to go on with them, and the scheduler of them all.
pub(crate) struct Lines {
    parts: Vec<(HashSet<String>, Arc<Shared>)>,
    callers: Option<Arc<Shared>>,
    scheduler: Arc<Scheduler>,
}

impl Lines {
    /// Those `producers` and `gives` run on, and those to come, on `scheduler`.
    pub(crate) fn of(producers: &[Producer], gives: Option<&Gives>, scheduler: Arc<Scheduler>) -> Lines {
        let parts = producers.iter().map(|p| (p.nodes.clone(), p.shared.clone())).collect();
        Lines { parts, callers: gives.map(|g| g.shared.clone()), scheduler }
    }

    pub(crate) fn scheduler(&self) -> &Arc<Scheduler> {
        &self.scheduler
    }
}

/// Whether every one of `producers` runs nothing until something changes for it: each waits
/// (for room, a value, a reader's run, a failure taken), seen at one moment.
pub(crate) fn settled(producers: &[Producer]) -> bool {
    producers.first().is_none_or(|p| p.shared.scheduler.settled(producers.iter().map(|p| &p.shared.task)))
}

/// Deterministic, runs each of `producers` once at most ([`Scheduler::round`]).
pub(crate) fn round(producers: &[Producer]) {
    if let Some(p) = producers.first() {
        p.shared.scheduler.round(producers.iter().map(|p| &*p.shared as &dyn Work).collect());
    }
}

impl Producer {
    /// Whether `node` is one of its nodes or input nodes.
    pub(crate) fn has(&self, node: &str) -> bool {
        self.nodes.contains(node) || self.inputs.iter().any(|(n, _)| n == node)
    }

    /// Per source node, the values every part reading it took so far; of one read in lockstep
    /// within it, one a run.
    pub(crate) fn arrived(&self) -> Vec<(String, u64)> {
        let begun = self.shared.lock().begun;
        let inside = self.inside.iter().map(|n| (n.clone(), begun));
        self.shared.arrived().into_iter().chain(inside).collect()
    }

    /// Whether the scheduler runs it: not a part made only of input nodes.
    pub(crate) fn is_task(&self) -> bool {
        self.fed.is_empty()
    }

    /// Changes a knob of one of its nodes, between two of its runs; the input nodes whose
    /// readers' state started over ([`Program::restarted`]).
    pub(crate) fn set_knob(&self, node: &str, knob: &str, value: f64) -> Result<Vec<String>, String> {
        self.change(node, |p| p.set_knob(node, knob, value).map(|()| p.restarted()))
    }

    /// Refuses a knob of another program's node with a value its code calling open functions
    /// over that node as they arrived does not build with ([`Program::try_knob`]), between two
    /// of its runs.
    pub(crate) fn try_knob(&self, node: &str, knob: &str, value: f64) -> Result<(), String> {
        match self.called.contains(node) {
            true => self.change(node, |p| p.try_knob(node, knob, value)),
            false => Ok(()),
        }
    }

    /// `words`, a value of `element`, as its input node `node` takes it, or why it is none.
    pub(crate) fn takes(&self, node: &str, element: &InputElement, words: &Arc<[u32]>) -> Result<Arc<[u32]>, String> {
        let (port, held) = self.input(node)?;
        crate::input::taken(port, held, node, element, words)
    }

    /// The port of its input node `node` and what it holds.
    fn input(&self, node: &str) -> Result<(&Port, &InputElement), String> {
        let held = self.inputs.iter().find(|(n, _)| n == node).map(|(_, e)| e);
        self.ports.get(node).zip(held).ok_or(format!("no input node `{node}`"))
    }

    /// Sets one of its input nodes to `words` ([`Producer::takes`]) from its next run on, never
    /// waiting for a run under way.
    pub(crate) fn set_input(&mut self, node: &str, words: Arc<[u32]>) -> Result<(), String> {
        if self.fed.contains_key(node) {
            return self.give(node, &words);
        }
        let (port, element) = self.input(node)?;
        let (join, element) = (port.changes, element.clone());
        self.set(node, |set| {
            // Changes join those set since its last run began, as its run takes them.
            let before = set.iter_mut().find(|i| i.name == node && i.words.as_ref().is_some_and(|(e, _)| *e == element));
            match (join, before) {
                (Some(join), Some(before)) => before.later.get_or_insert((join, vec![])).1.push(words),
                _ => crate::input::set_whole(set, node, &element, words),
            }
        })
    }

    /// `set` joins what the caller set for its next run ([`Line::set`]).
    fn set(&self, node: &str, set: impl FnOnce(&mut Vec<InputSet>)) -> Result<(), String> {
        let mut line = self.shared.lock();
        match &line.failed {
            Some(f) => Err(f.to_string()),
            None if !line.runs => Err(Unchanged::Ended.said(node)),
            None => {
                set(&mut line.set);
                Ok(())
            }
        }
    }

    /// A value the caller set at input node `node` of a part made only of input nodes: it joins
    /// the values waiting for each part reading it, the caller never waiting; where as many as
    /// may wait are waiting, it replaces the oldest, counted (as the caller's part's are).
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
                queue.put(vec![(Arc::from(words), None)], true);
            }
        }
        self.shared.rouse(&line);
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
        // Refused here, so that its run takes it.
        crate::input::with_fields(self.input(node)?.0, None, &[(field.to_string(), value)])?;
        self.set(node, |set| crate::input::set_field(set, node, field, value))
    }

    /// Makes `change` to its program, between two of its runs.
    fn change<T>(&self, node: &str, change: impl FnOnce(&mut Program) -> Result<T, String>) -> Result<T, String> {
        self.shared.change(|r| change(&mut r.program)).unwrap_or_else(|e| Err(e.said(node)))
    }

    /// Its program compiled anew from `part`, between two of its runs, where `part` observes
    /// other edges than its program does or its ports hold other parts; ready to take over what
    /// runs (its nodes' state, slots, what it finished) where told ([`Producer::take_over`]).
    /// `changed`: the sources whose values hold other parts than before.
    fn remake(&self, part: Part, lib: &Library, gates: &[Gate], inputs: &[crate::input::Input], changed: HashSet<String>) -> Result<Option<Anew>, Vec<Invalid>> {
        let seen = compiled(&part.graph);
        // A part made only of input nodes runs nothing.
        if seen == self.compiled || !self.fed.is_empty() {
            return Ok(None);
        }
        let Part { graph, edges, arrivals, sources, checked, .. } = part;
        let make = checked.expect("checked in the gathering").make;
        let made = self.shared.change(|r| {
            contained_compiler(|| r.program.anew(&graph, lib, (&arrivals, gates, inputs), make))
        });
        let made = made.unwrap_or_else(|e| {
            Err(vec![match e {
                Unchanged::Failed(f) => invalid(&f.at, &f.reason),
                Unchanged::Ended => invalid("a producer", "its thread ended"),
            }])
        })?;
        let edges = edges.into_iter().zip(made.0.edges().to_vec()).collect();
        Ok(Some(Anew { made, edges, sources, seen, changed }))
    }

    /// Its program compiled anew takes over what runs; what it finished and has not given yet
    /// is given to the sources still there whose values are made of the same. A crash there
    /// (what it ran before dropped) is its failure, as one in a run.
    fn take_over(&mut self, anew: Anew) {
        let Anew { made, edges, sources, seen, changed } = anew;
        let _ = self.shared.change(|r| {
            r.sources = sources.clone();
            r.finished.iter_mut().for_each(|f| f.retain(|(node, _)| !changed.contains(node)));
            r.program.become_anew(made);
        });
        (self.edges, self.sources, self.compiled) = (edges, sources, seen);
    }

    /// Its input nodes as `inputs` now hold; one of them the caller is the producer of, whose
    /// value holds other parts than before, has the value the text gives.
    fn hold(&mut self, inputs: &[crate::input::Input]) {
        let own = || inputs.iter().filter(|i| self.nodes.contains(&i.node));
        self.inputs = own().map(|i| (i.node.clone(), i.element().clone())).collect();
        self.ports = own().map(|i| (i.node.clone(), i.port().clone())).collect();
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

/// `make`, a crash in it a refusal of the compiler's.
fn contained_compiler<T>(make: impl FnOnce() -> Result<T, Vec<Invalid>>) -> Result<T, Vec<Invalid>> {
    let made = catch_unwind(AssertUnwindSafe(make));
    made.unwrap_or_else(|panic| Err(vec![invalid("the compiler", format!("panicked: {}", panic_text(&*panic)))]))
}

impl Drop for Producer {
    /// Its part stops: a run under way ends (at once where it waits at a gate), none follows.
    fn drop(&mut self) {
        self.shared.lock().runs = false;
        self.links.close();
        let running = self.shared.running().take();
        drop_contained(running);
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

/// Why open functions (`how`: carried or handed so, `to`: crossing or handed so) cannot read
/// input `port` of node `id`, whose words cross beside their state: it has no stored form.
pub(crate) fn stored_beside(port: &Port, id: &str, (how, to): (&str, &str)) -> Result<(), String> {
    port.stored.map(|_| ()).ok_or_else(|| format!(
        "mismatched types: open functions {how} read {}, which has no stored form to {to} beside their state ({id}.{})",
        port.category_name(), port.name
    ))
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
/// a late edge are made over the nodes made again as their source's ended the run before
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
/// the run before or as it arrived.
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
        // run before with, or the state that arrived.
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
    let (decl, ..) = crate::features::strip(decl, &graph.without(&spec.id));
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
            let into = |e: &EdgeSpec| e.to.node == spec.id && e.to.port == name && !graph.refused.contains(&e.to);
            let Some((j, e)) = graph.edges.iter().enumerate().find(|(_, e)| into(e)) else { continue };
            if how != crate::Access::Calls {
                // A stored value: its words cross beside the nodes', once however many read it.
                stored_beside(&decl.inputs[input], &spec.id, ("handed between programs", "hand"))?;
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

/// A producer's part of the graph, before it is started.
struct Part {
    /// Its graph: the sources of the producers it reads replaced by arriving nodes.
    graph: Graph,
    /// Per edge of it, its index in the graph split.
    edges: Vec<usize>,
    arrivals: Vec<Arrival>,
    sources: Vec<Given>,
    /// Its nodes read asynchronously within it ([`Producer::inside`]).
    inside: Vec<String>,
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
    /// The graph of the caller's part: the sources of the producers it reads replaced by
    /// arriving nodes.
    pub(crate) callers: Graph,
    /// Per edge of it, its index in the graph split.
    pub(crate) edges: Vec<usize>,
    pub(crate) arrivals: Vec<Arrival>,
    /// What the caller's part gives the producers reading it, if any does.
    pub(crate) gives: Option<Gives>,
    /// Per edge of the graph split, where it is asynchronous between two parts: collapsed, its two
    /// parts run as one, or why not ([`lockstep::apart`]).
    pub(crate) lockstep: Vec<Option<Result<(), String>>>,
    parts: Vec<Part>,
    /// Every queue of the lines, on its line: made where it is not yet there.
    queues: Vec<(Arc<Shared>, (String, Reader), Queue)>,
}

fn invalid(at: impl ToString, reason: impl ToString) -> Invalid {
    Invalid::new(at, reason)
}

/// Splits `graph` at its asynchronous edges (see the module's documentation); a graph with
/// none is the caller's part whole. The nodes of each set of `together`
/// ([`crate::gate::Expanded::together`]) are one part's. And what is refused, the checks after it
/// going on: an asynchronous edge refused crosses to no part, its input marked in every one
/// ([`Graph::refused`](field@Graph::refused)).
pub(crate) fn split(
    graph: &Graph,
    lib: &Library,
    gates: &[Gate],
    inputs: &[crate::input::Input],
    lines: &Lines,
    together: &[Together],
    merge: Merge,
) -> (Split, Vec<Invalid>) {
    let unsplit = || Split {
        callers: graph.clone(),
        edges: (0..graph.edges.len()).collect(),
        arrivals: vec![],
        gives: None,
        lockstep: vec![None; graph.edges.len()],
        parts: vec![],
        queues: vec![],
    };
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
    let is_input = |n: usize| inputs.iter().any(|i| i.node == graph.nodes[n].id);
    let is_gate = |n: usize| gates.iter().any(|g| g.node == graph.nodes[n].id);
    // An input node joins no parts by being read: whoever reads it, at whatever time, reads the
    // value the caller set (the gates of its edge are that edge, so its part).
    let joins = |a: usize, b: usize| !is_input(a) || is_gate(b);
    for e in graph.edges.iter().filter(|e| !e.asynchronous) {
        if let (Some(a), Some(b)) = (at(&e.from), at(&e.to))
            && joins(a, b)
        {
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
    let asked_for: HashSet<usize> = graph
        .outputs
        .iter()
        .filter_map(|(_, e)| at(e))
        .map(|n| root(&mut parent, n))
        .collect();
    // Outputs made by different parts are asynchronous to each other: where two or more parts
    // that run something make outputs, each is a producer of its own and the caller's part takes
    // what each finished. Outputs that must arrive together are one group's, whose makers are
    // one part. A part made only of input nodes runs nothing: the caller sets its values.
    let runs: HashSet<usize> = (0..graph.nodes.len()).filter(|&n| !is_input(n)).map(|n| root(&mut parent, n)).collect();
    let mut apart: Vec<usize> = vec![];
    for n in graph.outputs.iter().filter_map(|(_, e)| at(e)) {
        let r = root(&mut parent, n);
        if runs.contains(&r) && !apart.contains(&r) {
            apart.push(r);
        }
    }
    if apart.len() < 2 {
        apart.clear();
    }
    if !graph.edges.iter().any(|e| e.asynchronous) && apart.is_empty() {
        return (unsplit(), vec![]);
    }
    let mut errors = vec![];
    // A node of an unknown component is refused by the program it falls in.
    let component = |n: &NodeSpec| match (gates.iter().find(|g| g.node == n.id), inputs.iter().find(|i| i.node == n.id)) {
        (Some(g), _) => Some(g.component(lib)),
        (_, Some(i)) => Some(i.component(lib)),
        _ => crate::parts::component(lib, graph, n),
    };
    // Observations are outputs of the caller's part, whatever part reads their edges: one name
    // each. One refused here is made by no part, which would say so again.
    let mut unobserved: HashSet<usize> = HashSet::new();
    for (k, e) in graph.edges.iter().enumerate() {
        if let Some(name) = &e.observe
            && (graph.outputs.iter().any(|(n, _)| n == name) || graph.edges[..k].iter().any(|d| d.observe.as_ref() == Some(name)))
        {
            unobserved.insert(k);
            errors.push(invalid(graph.edge_said(e), format!("observed as `{name}`, a name another output has")));
        }
    }
    let mut taken: Vec<Crossing> = vec![];
    let mut refused_inputs = graph.refused.clone();
    for (i, e) in graph.edges.iter().enumerate().filter(|(_, e)| e.asynchronous && !graph.refused.contains(&e.to)) {
        let shown = graph.edge_said(e);
        let (Some(f), Some(t)) = (at(&e.from), at(&e.to)) else {
            for end in [&e.from, &e.to] {
                if at(end).is_none() {
                    errors.push(invalid(end, format!("no node `{}`", end.node)));
                }
            }
            refused_inputs.push(e.to.clone());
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
            refused_inputs.push(e.to.clone());
            continue;
        };
        let out = &fc.outputs[out_i];
        let how = fc.functions.iter().find_map(|g| {
            g.writes.iter().find_map(|w| match w {
                Write::Output { port, how } if *port == out_i => Some(*how),
                _ => None,
            })
        });
        let (rf, rt) = (root(&mut parent, f), root(&mut parent, t));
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
            (Some(reason), _) | (None, Err(reason)) => {
                errors.push(invalid(shown, reason));
                refused_inputs.push(e.to.clone());
            }
            (None, Ok(most)) => taken.push((i, rf, rt, out.clone(), how, most, None)),
        }
    }
    // The producer parts (their roots): those making outputs apart, then in the order first
    // read each part not joined to the outputs whose asynchronous edges reach another part. The
    // rest is the caller's part, the producer of what it finishes.
    let mut roots: Vec<usize> = apart;
    for &(_, rf, rt, ..) in &taken {
        if rf != rt && !asked_for.contains(&rf) && !roots.contains(&rf) {
            roots.push(rf);
        }
    }
    let reader = |rt: usize| roots.iter().position(|&r| r == rt);
    // The caller sets one input node at a time, so values it alone makes cannot be one group's.
    for (join, set) in together.iter().filter_map(|(j, set)| Some((j.as_ref()?, set))) {
        let Some(&first) = set.first().and_then(|n| index.get(n.as_str())) else { continue };
        let of = root(&mut parent, first);
        if roots.contains(&of) && (0..graph.nodes.len()).all(|n| root(&mut parent, n) != of || is_input(n)) {
            errors.push(invalid(join, "read asynchronously, and it joins input nodes alone, which the caller sets one at a time: its members cannot be known to arrive together"));
        }
    }
    // An edge whose source's program reads it is a late edge of that program, its value kept
    // across a change of size; it stays in the program's graph.
    taken.retain(|&(_, rf, rt, ..)| reader(rf) != reader(rt));
    let part_of: Vec<Reader> = (0..graph.nodes.len()).map(|n| reader(root(&mut parent, n))).collect();
    // Per node, the parts holding it: its own; an input node read by ordinary edges also every
    // part reading it so, and its own only where it is not alone there (joined, a producer of
    // input nodes) or an output reads it.
    let roots_of: Vec<usize> = (0..graph.nodes.len()).map(|n| root(&mut parent, n)).collect();
    let mut sizes: HashMap<usize, usize> = HashMap::new();
    roots_of.iter().for_each(|&r| *sizes.entry(r).or_default() += 1);
    let mut held_by: Vec<Vec<Reader>> = part_of.iter().map(|&k| vec![k]).collect();
    for e in graph.edges.iter().filter(|e| !e.asynchronous) {
        if let (Some(a), Some(b)) = (at(&e.from), at(&e.to))
            && !joins(a, b)
        {
            held_by[a].push(part_of[b]);
        }
    }
    for (n, by) in held_by.iter_mut().enumerate().filter(|(n, by)| is_input(*n) && by.len() > 1) {
        let alone = sizes[&roots_of[n]] == 1;
        let output = graph.outputs.iter().any(|(_, e)| at(e) == Some(n));
        if alone && !output && !roots.contains(&roots_of[n]) {
            by.remove(0);
        }
        let mut seen = HashSet::new();
        by.retain(|k| seen.insert(*k));
    }
    // An input node a part reads asynchronously and holds, reading it by an ordinary edge too:
    // there its program runs its source itself, so the edge is late in it.
    taken.retain(|t| at(&graph.edges[t.0].from).is_none_or(|f| !(is_input(f) && held_by[f].contains(&reader(t.2)))));
    let crossed: Vec<Crossed> =
        taken.iter().map(|t| Crossed { edge: t.0, from: reader(t.1), to: reader(t.2), waiting: t.5 }).collect();
    // The cores a part runs on: those of its first node that is the program's.
    let home = |k: usize| {
        let mut own = (0..graph.nodes.len()).filter(|&n| part_of[n] == Some(k) && !is_gate(n) && !is_input(n));
        lines.scheduler.group(own.next().and_then(|n| graph.nodes[n].unit.as_deref()))
    };
    let judged = lockstep::Parts {
        graph,
        of: &part_of,
        crossed: &crossed,
        component: &|n| component(&graph.nodes[n]),
        is_gate: &is_gate,
        is_input: &is_input,
        home: &home,
        joined: &|node| together.iter().find_map(|(j, set)| j.clone().filter(|_| set.iter().any(|n| n == node))),
        merge,
    };
    let mut lockstep = vec![None; graph.edges.len()];
    for c in &crossed {
        lockstep[c.edge] = Some(lockstep::apart(&judged, c).map_or(Ok(()), Err));
    }
    // Whether parts are in lockstep needs every asynchronous edge known: with one refused, the
    // parts are checked apart. Any other refusal is found again in the graph collapsed.
    let known = !graph.edges.iter().any(|e| e.asynchronous && refused_inputs.contains(&e.to));
    if known && lockstep.contains(&Some(Ok(()))) {
        return collapsed(graph, lib, gates, inputs, (lines, together), merge, &lockstep);
    }
    // Open functions cross as the nodes they are made over: known once it is known which
    // asynchronous edges arrive from another program (the rest are late in theirs).
    let arriving: HashSet<usize> = taken.iter().map(|t| t.0).collect();
    let arrives = |j: usize| arriving.contains(&j);
    for t in &mut taken {
        if t.4 == Some(Out::Callable) {
            let e = &graph.edges[t.0];
            match closure_of(lib, graph, &component, &at, gates, &arrives, &e.from) {
                Ok(c) => t.6 = Some(c),
                Err(reason) => {
                    errors.push(invalid(graph.edge_said(e), reason));
                    refused_inputs.push(e.to.clone());
                }
            }
        }
    }
    taken.retain(|t| t.4 != Some(Out::Callable) || t.6.is_some());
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
    // Per producer, its sources: their ports, how each is written, the parts reading them;
    // last the caller's sources read by producers.
    let the_callers = roots.len();
    let mut producers: Vec<Vec<Source>> = (0..=the_callers).map(|_| vec![]).collect();
    for (i, rf, rt, out, how, most, called) in taken {
        let e = &graph.edges[i];
        let in_cycle = match (reader(rf), reader(rt)) {
            (Some(a), Some(b)) => reaches(b, a),
            _ => false,
        };
        let sources = &mut producers[reader(rf).unwrap_or(the_callers)];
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
    let in_part = |e: &End| at(e).and_then(|n| part_of[n]);
    // A producer part made only of gates (the part of an asynchronous gated edge's gates).
    let gates_only = |k: usize| (0..graph.nodes.len()).filter(|&n| part_of[n] == Some(k)).all(is_gate);
    let mut callers = Graph {
        topology: graph.topology.clone(),
        outputs: graph.outputs.clone(),
        without: graph.without.clone(),
        held: graph.held.clone(),
        gated: graph.gated.clone(),
        refused: refused_inputs.clone(),
        ..Graph::default()
    };
    let mut callers_arrivals = vec![];
    let mut queues = vec![];
    let callers_shared = lines.callers.clone().unwrap_or_else(|| Shared::new(&lines.scheduler, lines.scheduler.group(None)));
    let gives = (!producers[the_callers].is_empty()).then(|| Gives {
        shared: callers_shared.clone(),
        sources: producers[the_callers]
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
    let mut parts: Vec<Part> = producers[..the_callers]
        .iter()
        .enumerate()
        .map(|(k, sources)| Part {
            graph: Graph {
                topology: graph.topology.clone(),
                without: graph.without.clone(),
                held: graph.held.clone(),
                gated: graph.gated.clone(),
                refused: refused_inputs.clone(),
                ..Graph::default()
            },
            edges: vec![],
            arrivals: vec![],
            checked: None,
            inside: vec![],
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
                lines.parts.iter().find(|(nodes, _)| *nodes == own).map_or_else(|| Shared::new(&lines.scheduler, home(k)), |(_, s)| s.clone())
            },
        })
        .collect();
    for (n, spec) in graph.nodes.iter().enumerate() {
        for k in &held_by[n] {
            match k {
                Some(k) => parts[*k].graph.nodes.push(spec.clone()),
                None => callers.nodes.push(spec.clone()),
            }
        }
    }
    for (k, sources) in producers.into_iter().enumerate() {
        let shared = if k == the_callers { callers_shared.clone() } else { parts[k].shared.clone() };
        for (node, ports, outs, readers, closures) in sources {
            for p in ports.iter().zip(&closures).filter(|(_, c)| c.is_none()).map(|(p, _)| p) {
                let end = End {
                    node: node.clone(),
                    port: p.name.into(),
                };
                if k == the_callers {
                    callers.outputs.push((given_name(&node, p.name), end));
                } else {
                    parts[k].graph.outputs.push((format!("{node}.{}", p.name), end));
                }
            }
            for (r, most, in_cycle) in readers {
                let queue = Queue {
                    values: VecDeque::new(),
                    carries: carries(&ports, &closures),
                    changes: changes(&ports, &closures),
                    most,
                    taken: 0,
                    replaced: 0,
            pile: None,
            piled: 0,
                    held: None,
                    in_cycle,
                    started: false,
                    observed: false,
                    drawn: true,
                    shown: graph.gated.iter().find(|(g, _)| *g == node).map_or(node.clone(), |(_, t)| t.source.node.clone()),
                    to_gates: r.is_some_and(gates_only),
                };
                queues.push((shared.clone(), (node.clone(), r), queue));
                let (into, arrivals) = match r {
                    Some(j) => {
                        let part = &mut parts[j];
                        (&mut part.graph, &mut part.arrivals)
                    }
                    None => (&mut callers, &mut callers_arrivals),
                };
                into.nodes.push(NodeSpec {
                    id: node.clone(),
                    component: String::new(),
                    knobs: vec![],
                    unit: None,
                    api: None,
                    on: vec![],
                    places: Default::default(),
                });
                arrivals.push(Arrival {
                    node: node.clone(),
                    ports: ports.clone(),
                    outs: outs.clone(),
                    opened: closures.clone(),
                    shared: shared.clone(),
                    reader: r,
                    observed: None,
                    holds: false,
                });
            }
        }
    }
    // An edge falls in the part of its source, an asynchronous one in the part reading it.
    // An observed edge a producer reads: the producer's program observes it, and each value
    // it finished reaches the caller's part as an asynchronous edge's does, through a node standing
    // for the observation (`observed NAME`), read by an output of that name; open functions
    // as the state words of the nodes they are made over, made again in the caller's part, whose
    // handle the observation hands out.
    let mut in_callers = vec![];
    for (i, e) in graph.edges.iter().enumerate() {
        let e = &EdgeSpec { observe: e.observe.clone().filter(|_| !unobserved.contains(&i)), ..e.clone() };
        // An ordinary edge from an input node falls in the part reading it.
        let from_input = at(&e.from).is_some_and(|a| at(&e.to).is_some_and(|b| !joins(a, b)));
        let end = if e.asynchronous || from_input { &e.to } else { &e.from };
        let Some(k) = in_part(end) else {
            callers.edges.push(e.clone());
            in_callers.push(i);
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
            // The caller's view: the last value made.
            changes: vec![None],
            most: Some(1),
            taken: 0,
            replaced: 0,
            pile: None,
            piled: 0,
            held: None,
            in_cycle: false,
            started: false,
            observed: true,
            drawn: false,
            shown: node.clone(),
            to_gates: false,
        };
        queues.push((parts[k].shared.clone(), (node.clone(), None), queue));
        callers.nodes.push(NodeSpec { id: node.clone(), component: String::new(), knobs: vec![], unit: None, api: None, on: vec![], places: Default::default() });
        if out == Out::One {
            callers.outputs.push((name.clone(), End { node: node.clone(), port: port.name.into() }));
        }
        let observed = Some(name.clone());
        callers_arrivals.push(Arrival { node, ports: vec![port], outs: vec![out], opened: vec![opened], shared: parts[k].shared.clone(), reader: None, observed, holds: false });
    }
    // An output a producer makes: its program makes it, and each value it finished reaches the
    // caller's part as an asynchronous edge's does, through a node standing for the output
    // (`output NAME`) that the caller's output of that name reads, holding the last value that
    // arrived in a run in which none did. The producer runs one value ahead, waiting until the
    // caller took it.
    let mut unmade = vec![];
    for (o, (name, end)) in callers.outputs.iter_mut().enumerate() {
        let Some(k) = in_part(end) else { continue };
        parts[k].graph.outputs.push((name.clone(), end.clone()));
        let made = at(end).and_then(|n| component(&graph.nodes[n])).and_then(|c| c.outputs.into_iter().find(|p| p.name == end.port));
        // Refused by the producer's program, which makes it.
        let Some(port) = made.filter(|p| p.stored.is_some()) else {
            unmade.push(o);
            continue;
        };
        let node = format!("output {name}");
        parts[k].sources.push((node.clone(), vec![Gift::Stored(name.clone())], vec![None]));
        let queue = Queue {
            values: VecDeque::new(),
            carries: carries(std::slice::from_ref(&port), &[None]),
            changes: changes(std::slice::from_ref(&port), &[None]),
            most: Some(1),
            taken: 0,
            replaced: 0,
            pile: None,
            piled: 0,
            held: None,
            in_cycle: false,
            started: false,
            observed: false,
            drawn: false,
            shown: node.clone(),
            to_gates: false,
        };
        queues.push((parts[k].shared.clone(), (node.clone(), None), queue));
        callers.nodes.push(NodeSpec { id: node.clone(), component: String::new(), knobs: vec![], unit: None, api: None, on: vec![], places: Default::default() });
        *end = End { node: node.clone(), port: port.name.into() };
        let ports = vec![port];
        callers_arrivals.push(Arrival { node, ports, outs: vec![Out::One], opened: vec![None], shared: parts[k].shared.clone(), reader: None, observed: None, holds: true });
    }
    let mut o = 0;
    callers.outputs.retain(|_| {
        o += 1;
        !unmade.contains(&(o - 1))
    });
    let split = Split {
        callers,
        edges: in_callers,
        arrivals: callers_arrivals,
        gives,
        lockstep,
        parts,
        queues,
    };
    (split, errors)
}

/// `graph` split with the edges `lockstep` lets go made ordinary ones, their parts one.
fn collapsed(
    graph: &Graph,
    lib: &Library,
    gates: &[Gate],
    inputs: &[crate::input::Input],
    (lines, together): (&Lines, &[Together]),
    merge: Merge,
    lockstep: &[Option<Result<(), String>>],
) -> (Split, Vec<Invalid>) {
    let gone: Vec<usize> = (0..lockstep.len()).filter(|&k| lockstep[k] == Some(Ok(()))).collect();
    let mut one = graph.clone();
    for &k in &gone {
        one.edges[k].asynchronous = false;
        // The knobs of an asynchronous edge: an ordinary one has none.
        one.edges[k].knobs.clear();
    }
    let (mut split, refused) = split(&one, lib, gates, inputs, lines, together, merge);
    for k in gone {
        split.lockstep[k] = Some(Ok(()));
        let node = &graph.edges[k].from.node;
        let part = split.parts.iter_mut().find(|p| own_nodes(p).contains(node)).expect("a producer's still");
        if !part.inside.contains(node) {
            part.inside.push(node.clone());
        }
    }
    (split, refused)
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
    /// observes other edges or ports hold other parts, taking over what it runs;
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
            match p.remake(self.parts.swap_remove(at), lib, gates, inputs, sources) {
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
        // The parts no producer ran, started (they wait for a part reading them to run).
        let mut started = vec![];
        if refused.is_none() {
            for part in std::mem::take(&mut self.parts) {
                match start(part, lib, gates, inputs) {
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
            now.clear();
        }
        for p in producers {
            p.hold(inputs);
        }
        Ok(paused)
    }

    /// Every producer's part checked as the caller's part is ([`Program::checked`]), no code
    /// made: what makes each kept in its part, or every refusal found. A part a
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
            let (planned, wrong) = plan_nodes(&part.graph, lib, given);
            refused.extend(wrong);
            match Program::checked(&part.graph, lib, options, given, reuse, &planned, (&part.shared.scheduler, false)) {
                Ok(checked) => part.checked = Some(checked),
                Err(e) => refused.extend(e),
            }
        }
        refused
    }

    /// Compiles every producer's program and hands it to the scheduler; every problem any of
    /// them found if one did not compile.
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
            match start(part, lib, gates, inputs) {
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

/// Starts one producer: its program compiled and handed to the scheduler, which runs it once a
/// part reading it runs.
fn start(part: Part, lib: &Library, gates: &[Gate], inputs: &[crate::input::Input]) -> Result<Producer, Vec<Invalid>> {
    // Its own nodes, not the arriving ones standing for the producers it reads.
    let nodes = own_nodes(&part);
    let Part { graph, edges, arrivals, sources, inside, shared, checked } = part;
    let Checked { engines, make } = checked.expect("checked in the gathering");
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
    // Made only of gates (and the nodes standing for what they read): an asynchronous node,
    // run only on a value arriving, roused when one joins what it reads.
    let on_arrival = !arrivals.is_empty() && graph.nodes.iter().all(|n| arriving.contains(&n.id) || gates.iter().any(|g| g.node == n.id));
    let links = Arc::new(crate::gate::Links::default());
    let program = contained_compiler(|| {
        crate::gate::opening_into(&links, || make(&graph, lib, (&arrivals, gates, inputs)))
    })?;
    let mut producer = Producer {
        inputs: program.input_elements().into_iter().filter(|(n, _)| !arriving.contains(n)).collect(),
        ports: inputs.iter().filter(|i| nodes.contains(&i.node)).map(|i| (i.node.clone(), i.port().clone())).collect(),
        state_inputs: program.state_inputs(),
        nodes,
        called,
        links: links.clone(),
        edges: edges.into_iter().zip(program.edges().to_vec()).collect(),
        stated: program.stated(),
        fed,
        sources: sources.clone(),
        inside,
        compiled: compiled(&graph),
        engines,
        shared,
    };
    if producer.fed.is_empty() {
        let shared = &producer.shared;
        // The machine giving no thread: a failure of the start, no fault of the graph.
        shared.scheduler.staffed(&shared.task).map_err(|e| vec![invalid("a producer", e)])?;
        if on_arrival {
            arrivals.iter().for_each(|a| a.shared.read_by(shared));
        }
        let of_changes = |n: &String| producer.ports.get(n).is_some_and(|p| p.changes.is_some());
        let changing = producer.inputs.iter().filter(|(n, _)| of_changes(n)).cloned().collect();
        *shared.running() = Some(Running { program, sources, on_arrival, finished: None, links, changing });
        let mut line = shared.lock();
        line.runs = true;
        shared.rouse(&line);
    }
    // A value the text gives is the first: whole elements, as made of its fields; refused only
    // where the producer failed already, at run time.
    let own = inputs.iter().filter(|i| producer.fed.contains_key(&i.node));
    let given: Vec<_> = own.filter_map(|i| Some((&i.node, i.given()?))).collect();
    for (node, words) in given {
        producer.give(node, words).map_err(|e| vec![invalid(node, e)])?;
    }
    Ok(producer)
}
