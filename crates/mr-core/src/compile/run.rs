//! The caller asking for the next values of its outputs: one run of a part of the structure, the
//! schedule's functions in order, and what it gives. The scheduler runs a producer's part by
//! asking its program the same way ([`crate::scheduler`]); no part is run otherwise.

use std::{collections::HashMap, sync::Arc};

use crate::{Backend, Cells, DynNode, Io, Value, asynchronous, model::{Access, Combine, Domain, Out, Read, Write}, scheduler::{self, Placed}};
use super::{Program, Slot, Source, bind::written, failure::Failure, native::{give_adapted, io_of}, share::{Format, Shared}};

/// What a share of a split call wrote, in the order of the outputs, and by slot the keys of its
/// nearest-wins scatters.
type Share = (Vec<Value>, HashMap<usize, Vec<u32>>);

/// What a member's native call left in its [`Io`], per output: the values, and the keys handed.
type Left = (Vec<Option<Value>>, Vec<Option<Vec<u32>>>);

/// One output of a run: the output node's name, its type ([`crate::Port::category_name`]), its
/// value in its stored form and, when its writer wrote it over a grid, that grid's width and
/// height. The program outside decides how to show or save it. Its words are shared with the
/// program, which hands the same words out again while their slot is not written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    /// The output node's name.
    pub name: String,
    /// Its type's name ([`crate::Port::category_name`]).
    pub ty: String,
    /// The parts of its type it holds, by name ([`crate::parts::given`]): with `ty`, what tells
    /// its stored form ([`crate::Port::holding_parts`]).
    pub parts: Vec<String>,
    /// Its value in its stored form.
    pub words: Arc<[u32]>,
    /// The width and height of the grid it was written over, if it was.
    pub extent: Option<[u32; 2]>,
    /// Where it lives, when it is asked for there ([`Format::Here`]) and lives on a device: then
    /// not read back, and its `words` are empty.
    pub lives: Option<Lives>,
    /// The memory holding it for other processes, when it is asked for so ([`Format::Shared`])
    /// and its device gives it: then not read back, and its `words` are empty.
    pub shared: Option<Shared>,
    /// Why it is given as its words, where it is asked for otherwise ([`Program::give_as`]).
    pub instead: Option<String>,
}

/// An output where it lives: the device's buffer holding it in its type's stored form (its
/// first `words` words, `stored.words` per element, element after element as the grid's rows
/// run), for a reader sharing that device to bind. The handle keeps the buffer alive; what it
/// holds is the run's value until the program runs again (its next run, or a change that
/// runs its functions), which may write the same buffer.
#[derive(Clone)]
pub struct Lives {
    /// The name of the device it lives on ([`crate::Backend::device_name`]).
    pub device: String,
    /// The buffer, as its back end holds it (the type its back end's buffers have).
    pub buffer: crate::Buf,
    /// How many words of it the value fills.
    pub words: usize,
    /// Its type's stored form.
    pub stored: crate::Stored,
    /// The engine of the program holding it.
    pub(super) engine: usize,
}

impl std::fmt::Debug for Lives {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Lives {{ device: {:?}, words: {} }}", self.device, self.words)
    }
}

/// The same buffer, as much of it, on the same device.
impl PartialEq for Lives {
    fn eq(&self, o: &Lives) -> bool {
        Arc::ptr_eq(&self.buffer, &o.buffer) && (self.words, self.engine) == (o.words, o.engine)
    }
}

impl Eq for Lives {}

/// Why an output living on the host is given as its words.
pub(super) const ON_HOST: &str = "its value is on the host, in no memory of a device";

/// One output of a run as [`Program::next_stored`] gives it: its name, its words (shared as
/// [`Output::words`] are) and its type's stored form.
pub type StoredOutput = (String, Arc<[u32]>, crate::Stored);

impl Program {
    /// The next value of every output asked for ([`Output`]; all unless
    /// [`Program::want_outputs`] names fewer; one the running program does not compute yet is
    /// not given, [`Program::asking`]), made by one run of the caller's part on the thread
    /// asking, or why it failed. It waits for no other part: an asynchronous edge gives it the
    /// value that is there, and so does an output another part makes (outputs made apart,
    /// [`crate::asynchronous`]): the last value it finished (the empty value before the first).
    pub fn next_values(&mut self) -> Result<Vec<Output>, Failure> {
        let mut values = self.next_stated()?;
        // Open functions leaving a far machine's part of a program: the state they are made over.
        for (name, gift) in self.hands.clone() {
            let asynchronous::Gift::Open(ids, read, empties) = gift else { continue };
            let words = self.closure_words(&ids, &read, &empties)?.into();
            values.push(Output { name, ty: String::new(), parts: vec![], words, extent: None, lives: None, shared: None, instead: None });
        }
        Ok(values)
    }

    /// [`Program::next_values`] of the outputs the structure states.
    fn next_stated(&mut self) -> Result<Vec<Output>, Failure> {
        self.next_as(|p, name, slot| {
            let (mut lives, mut shared, mut instead) = (None, None, None);
            match p.format(&name) {
                Format::Words => {}
                Format::Here => match p.where_it_lives(slot) {
                    Some(l) => lives = Some(l),
                    None => instead = Some(ON_HOST.into()),
                },
                Format::Shared => match p.share(&name, slot) {
                    Ok(s) => shared = Some(s),
                    Err(why) => instead = Some(why),
                },
            }
            let words = match lives.is_some() || shared.is_some() {
                true => Arc::from([]),
                false => p.output_words(slot),
            };
            let port = &p.plan.ports[slot];
            Output { name, ty: port.category_name(), parts: crate::parts::given(port), words, extent: p.slots[slot].extent, lives, shared, instead }
        })
    }

    /// The next value of every output asked for ([`Program::next_values`]) as its words (also of
    /// those asked for in another format) and its type's stored form (words of one element,
    /// measure).
    pub fn next_stored(&mut self) -> Result<Vec<StoredOutput>, Failure> {
        self.next_as(|p, name, slot| {
            let stored = p.plan.ports[slot].stored.expect("checked: an output is stored");
            (name, p.output_words(slot), stored)
        })
    }

    /// One run of its part: takes what arrived from the producers it reads, runs the schedule,
    /// gives the producers reading it theirs, and gives each output asked for as `of` says it
    /// (its name and slot). Where the schedule is deterministic, its producers run after it.
    ///
    /// A far machine naming a fallback lost before it or in it is run without from then on
    /// ([`super::diverted`]), and the run made again.
    fn next_as<T>(&mut self, mut of: impl FnMut(&mut Program, String, usize) -> T) -> Result<Vec<T>, Failure> {
        if matches!(self.source, Source::Part) {
            // Left, where a machine is lost, by the program holding the run.
            return self.run_as(&mut of);
        }
        let mut found = None;
        loop {
            self.follow_lost(found.take(), false);
            let out = self.run_as(&mut of);
            found = self.leave_lost();
            if found.is_none() {
                return out;
            }
        }
    }

    /// [`Program::next_as`], once.
    fn run_as<T>(&mut self, of: &mut impl FnMut(&mut Program, String, usize) -> T) -> Result<Vec<T>, Failure> {
        // The structure handed taking over where it is ready, then a program computing the
        // outputs asked for.
        self.follow_handed();
        self.follow_asked(false);
        if self.switch.is_some() && self.diverting.is_none() {
            // A switch waiting for its program, made between two runs; one refused is said
            // there (`Program::switching`) and the program runs on.
            let _ = self.switch_waiting();
        }
        self.producers_turn();
        crate::tally::time("run", None, || {
            self.parts.clear();
            self.part("feed the producers", Program::feed_producers);
            let out = self.contained(|p| {
                p.run();
                p.part("give to the producers", Program::give);
                let given = |o: &&(String, usize)| p.wants(&o.0) && p.computes(&o.0);
                let outputs: Vec<_> = p.outputs.iter().filter(given).cloned().collect();
                let out = p.part("read the outputs back", |p| outputs.into_iter().map(|(name, slot)| of(p, name, slot)).collect());
                p.changes_received();
                out
            })?;
            if self.options.deterministic && !self.producers.is_empty() {
                self.part("run the producers", |p| asynchronous::round(&p.producers));
            }
            Ok(out)
        })
    }

    /// Where slot `slot`'s value lives, if on a back end holding words and not on the host: where
    /// its writer made it, also once it was read back to the host as well.
    pub(super) fn where_it_lives(&self, slot: usize) -> Option<Lives> {
        let s = &self.slots[slot];
        let made_on = |e: usize| self.plan.writer.get(&slot).is_some_and(|w| self.exec[w.0].contains(&e));
        if s.native.is_some() && !s.held.first().is_some_and(|h| made_on(h.0)) {
            return None;
        }
        let stored = self.plan.ports[slot].stored.expect("checked: an output is stored");
        let (engine, buffer, count) = s.held.first().cloned().expect("a value was not produced");
        let device = self.engines[engine].backend.device_name();
        Some(Lives { device, buffer, words: count * stored.words, stored, engine })
    }

    /// The words `lives` holds, an output of this program handed out where it lives: read back
    /// to the host now (counted in [`Program::downloaded`]), for a reader not sharing its device;
    /// or why the program failed.
    pub fn read_lives(&mut self, lives: &Lives) -> Result<Vec<u32>, Failure> {
        self.contained(|p| p.download(lives.engine, &lives.buffer, lives.words))
    }

    /// Slot `slot`'s value in its stored form for an output or a producer: the words last read
    /// back from it again, shared, not copied, when they were read this run (after its run,
    /// for a producer and then an output), or this run gave it the last run's value (its writer
    /// not run) and no run of its writer wrote it since they were read; else read now into the
    /// slot's scratch memory and copied once into the shared words: into the memory of the words
    /// read last if nothing outside holds them and they are as long, else into new memory.
    fn output_words(&mut self, slot: usize) -> Arc<[u32]> {
        let (writes, run) = (self.unwritten(slot), self.counted.runs_begun);
        let last = self.read.remove(&slot);
        if let Some((w, f, words)) = &last && (*f == run || Some(*w) == writes) {
            let words = words.clone();
            self.read.insert(slot, last.expect("matched"));
            return words;
        }
        let mut read = std::mem::take(&mut self.scratch[slot]);
        self.read_words(slot, &mut read);
        self.outputs_read += 1;
        self.words_copied += read.len();
        let mut kept = last.map(|(_, _, k)| k).filter(|k| k.len() == read.len());
        let words = match kept.as_mut().and_then(Arc::get_mut) {
            Some(k) => {
                k.copy_from_slice(&read);
                kept.expect("matched")
            }
            None => Arc::from(&read[..]),
        };
        self.scratch[slot] = read;
        self.read.insert(slot, (self.writes(slot), run, words.clone()));
        words
    }

    /// Runs `run`, part `name` of the run outside its functions: with
    /// `Options::time_functions` on, its wall time is added to the part's ([`Program::parts`]).
    /// Off, `run` alone.
    pub(crate) fn part<T>(&mut self, name: &'static str, run: impl FnOnce(&mut Program) -> T) -> T {
        if !self.options.time_functions {
            return run(self);
        }
        let start = std::time::Instant::now();
        let out = run(self);
        self.add_part(name, start.elapsed());
        out
    }

    /// Adds `took` to the time of part `name` of the last shot.
    pub(crate) fn add_part(&mut self, name: &'static str, took: std::time::Duration) {
        match self.parts.iter_mut().find(|(n, _)| *n == name) {
            Some((_, t)) => *t += took,
            None => self.parts.push((name, took)),
        }
    }

    /// With `Options::time_functions` on, each part of the last shot asking for values outside the
    /// functions it ran (setting knobs and inputs, feeding producers, taking builds, carrying
    /// values over, comparing built code, reading outputs back), by name in the order first
    /// run, and its wall time on the thread making the run. Off, empty.
    pub fn parts(&self) -> Vec<(String, std::time::Duration)> {
        self.parts.iter().map(|&(n, t)| (n.to_string(), t)).collect()
    }

    /// With `Options::time_functions` on, the wall time of the last shot asking for values: its
    /// functions' measured times and its parts ([`Program::parts`]) are inside it. Off, none.
    pub fn shot_time(&self) -> Option<std::time::Duration> {
        self.shot
    }

    /// Whether the times of a run's functions and parts are measured.
    pub(crate) fn timing(&self) -> bool {
        self.options.time_functions
    }

    /// Keeps `took`, the wall time of the last shot taking a run, if timing.
    pub(crate) fn shot_took(&mut self, took: std::time::Duration) {
        self.shot = self.timing().then_some(took);
    }

    /// After a run: what it gives the producers reading it joins what waits for them.
    fn give(&mut self) {
        let Some((gives, given)) = self.gives.take() else { return };
        let mut words: HashMap<&str, asynchronous::Words> = HashMap::new();
        for (name, slot) in &given {
            words.insert(name, (self.output_words(*slot), self.slots[*slot].extent));
        }
        let known = std::mem::take(&mut self.known);
        gives.give(&known, |g| match g {
            asynchronous::Gift::Stored(n) => words.remove(n.as_str()).expect("every given output is kept"),
            asynchronous::Gift::Open(ids, values, empties) => (self.closure_state(ids, values, empties).into(), None),
        });
        self.known = known;
        self.gives = Some((gives, given));
    }

    /// Per source node in the run read by a producer, or input node alone on its side of an
    /// asynchronous edge, the most values a part reading it never took because a newer value
    /// (the run's, the caller's) replaced them as they waited, or, of any source, because they
    /// were made before a switch what would read them started over with ([`super::since`]).
    /// Reported by the edge as drawn:
    /// under its source node, whatever gates stand on it.
    pub fn replaced(&self) -> Vec<(String, u64)> {
        let mut all = self.gives.as_ref().map_or(vec![], |(g, _)| g.replaced());
        all.extend(self.producers.iter().flat_map(|p| p.replaced()));
        per_source(all, u64::max)
    }

    /// Tells every producer this program reads that it runs; a producer that failed
    /// fails the program with its failure. The run and a producer reading producers alike.
    fn feed_producers(&mut self) {
        if self.failed.is_some() {
            return;
        }
        let mut taken = vec![];
        // One with no far machine to do without is made to its end, or fails.
        let kept = !self.feeds.is_empty() && self.far_runs().any(crate::far::Running::falls_back);
        self.failed = self.feeds.iter().find_map(|f| f.next(&self.known, &mut taken, kept));
        if self.failed.is_some() || taken.is_empty() {
            return;
        }
        // Made otherwise since the value before, what is made of it starts over.
        match self.contained(|p| p.arrived_since(taken)) {
            Ok(Ok(stale)) => self.feeds.iter().for_each(|f| f.forget(&stale)),
            Ok(Err(reason)) => {
                // Where a machine lost is why, it may be run without.
                let lost = self.far_runs().find_map(crate::far::Running::lost).map(Box::new);
                self.failed = Some(Failure { lost, ..Failure::new("what arrived made otherwise", reason) });
            }
            Err(_) => {}
        }
    }

    /// Tells every producer this program reads that it runs, taking nothing: a program run only
    /// on a value arriving lets them start before its first run. A producer that failed fails
    /// the program with its failure, which its next run gives.
    pub(crate) fn start_producers(&mut self) {
        if self.failed.is_none() {
            self.failed = self.feeds.iter().find_map(asynchronous::Feed::start);
        }
    }

    /// Whether a value waits for this program in a queue of any producer it reads.
    pub(crate) fn value_waits(&self) -> bool {
        self.feeds.iter().any(asynchronous::Feed::waiting)
    }

    /// Per source node of an asynchronous edge, how many of its values have arrived in runs
    /// so far (each in one run; a run in which none arrived holds the empty value). Reported
    /// by the edge as drawn: under its source node, the values its reader took, whatever gates
    /// stand on it (their part taking a value is no arrival).
    pub fn arrived(&self) -> Vec<(String, u64)> {
        let mut all: Vec<(String, u64)> = self.producers.iter().flat_map(|p| p.arrived()).collect();
        all.extend(self.gives.iter().flat_map(|(g, _)| g.arrived()));
        per_source(all, u64::min)
    }

    /// How many tasks its scheduler runs: its producers, those made only of input nodes (which
    /// run nothing) left out. Parts in lockstep are one.
    pub fn tasks(&self) -> usize {
        self.producers.iter().filter(|p| p.is_task()).count()
    }

    /// What ran on the cores of each of its units so far: its nodes', each call where the program
    /// placed its node. What the caller's thread ran itself (the caller's part, but for nodes
    /// placed on other cores than the default unit's) is on none. Producers may be running: what
    /// they do meanwhile may be counted or not.
    pub fn ran_on(&self) -> Vec<crate::RanOn> {
        self.scheduler.ran_on()
    }

    /// Where its units together own more cores than the machine has: the cores they own, and
    /// those it has. They run all the same, sharing the machine's as the operating system does.
    pub fn cores_over(&self) -> Option<(usize, usize)> {
        let (owned, there) = self.scheduler.owned();
        (owned > there).then_some((owned, there))
    }

    /// What the relays of its gates did so far, its producers' and those of the programs it
    /// was compiled from included: shared, so read while it runs.
    pub fn traffic(&self) -> std::sync::Arc<crate::gate::Traffic> {
        self.counted.traffic.clone()
    }

    /// The count of calls through open values' dynamic forms that its nodes' values make: shared,
    /// kept by a program compiled from it.
    pub fn open_calls(&self) -> std::sync::Arc<crate::OpenCalls> {
        self.counted.open_calls.clone()
    }

    /// Its producers as they are now, to count the changes asked of them while they ran:
    /// shared, so read while it runs.
    pub fn asked_in_runs(&self) -> crate::AskedInRuns {
        asynchronous::asked_in_runs(&self.producers)
    }

    /// Whether every producer it owns runs nothing until something changes for it (the caller
    /// asks for values or sets something): each waits, seen at one moment, and none roused
    /// another. What the producers did so far is then all they do.
    pub fn settled(&self) -> bool {
        self.producers_turn();
        asynchronous::settled(&self.producers)
    }

    /// Asked from work holding a core (a check), its producers may need that core: they have a
    /// turn on it.
    fn producers_turn(&self) {
        if !self.producers.is_empty() && !self.options.deterministic {
            scheduler::turn();
        }
    }

    /// Runs one run: every function of the schedule.
    fn run(&mut self) {
        self.part("take finished builds", |p| p.take_builds(false));
        // The last run's values stay in `last` while this run goes: a late edge gives them, a
        // writer not run gives them again, and a new value may take their memory.
        for (s, l) in self.slots.iter_mut().zip(&mut self.last) {
            *l = std::mem::take(s);
        }
        self.waits = 0;
        self.uploaded = 0;
        self.downloaded = 0;
        self.rounds_run = 0;
        self.follow_requests();
        self.outputs_read = 0;
        self.words_copied = 0;
        self.batches_run = 0;
        self.times.clear();
        self.part("carry values over", |p| {
            p.carry_late();
            p.carry_open();
            p.carry_arrived();
        });
        let len = self.schedule.len();
        let in_rounds = |p: &Program, i: usize| p.rounds.iter().position(|r| r.body.contains(&p.schedule[i]));
        let mut i = 0;
        while i < len {
            let start = i;
            match in_rounds(self, i) {
                Some(k) => {
                    while i < len && in_rounds(self, i) == Some(k) {
                        i += 1;
                    }
                    self.unchanged.all = true;
                    self.run_rounds(k, start..i);
                    self.unchanged.all = false;
                }
                None => {
                    while i < len && in_rounds(self, i).is_none() {
                        i += 1;
                    }
                    self.run_span(start..i);
                }
            }
        }
        if self.checking.is_some() {
            self.part("compare built code", Program::check_built);
        }
    }

    /// Runs the functions of `span` of the schedule once, in order.
    pub(super) fn run_span(&mut self, span: std::ops::Range<usize>) {
        let mut i = span.start;
        while i < span.end {
            let (n, f) = self.schedule[i];
            i += 1;
            if let Some(e) = self.batch_engine(n, f) {
                // An open function no native caller reads does nothing here (it is compiled
                // into its callers), so it does not end the batch.
                let mut calls = vec![(n, f)];
                while i < span.end {
                    let (m, g) = self.schedule[i];
                    if self.batch_engine(m, g) == Some(e) && self.runs_beside(&calls, m) && !self.starts_by(&calls, m, g) {
                        calls.push((m, g));
                    } else if !self.compiled_in(m, g) {
                        break;
                    }
                    i += 1;
                }
                calls.retain(|&(m, g)| self.runs_now(m, g));
                if calls.is_empty() {
                    continue;
                }
                for &(m, g) in &calls {
                    self.fit_late(m, g);
                }
                self.keep_starts(&calls);
                self.running = calls.clone();
                self.placed(self.lead(&calls), calls.len(), |p| p.batch(e, &calls, None));
                if self.options.time_functions {
                    // Run on a device: the host's wait for a batch is no function's time.
                    calls.iter().for_each(|&c| self.add_time(c, None));
                }
            } else if self.plan.nodes[n].decl.functions[f].domain == Domain::Open {
                self.open_call(n, f, true);
            } else if let [e] = self.exec[n][..]
                && !(0..self.plan.nodes[n].bound.len()).any(|i| self.of_split_type(n, i) || self.given_pieces(n, i).is_some())
            {
                if !self.runs_now(n, f) {
                    continue;
                }
                self.fit_late(n, f);
                self.keep_starts(&[(n, f)]);
                self.running = vec![(n, f)];
                let native = self.engines[e].facts.native;
                self.placed(n, 1, |p| p.timed((n, f), native, |p| match p.over_gates.iter().position(|c| c.gate == n) {
                    Some(k) => p.cross_closure(k, f, e),
                    None => {
                        // What it gave last is let go first: a node keeping it may patch it in place.
                        written(&p.plan.nodes[n], f).into_iter().for_each(|s| p.last[s].native = None);
                        match p.far_open.iter().position(|o| o.node == n) {
                            Some(k) => p.cross_far(k, f, e),
                            None => p.run_on(n, f, e, None),
                        }
                    }
                }));
            } else {
                self.runs_now(n, f);
                self.fit_late(n, f);
                self.running = vec![(n, f)];
                let native = self.exec[n].iter().all(|&e| self.engines[e].facts.native);
                let run = |p: &mut Program| p.timed((n, f), native, |p| p.split_call(n, f));
                // On a work group, each member's share runs on its own cores.
                if self.members[n].is_empty() { self.placed(n, 1, run) } else { run(self) }
            }
            self.running.clear();
        }
    }

    /// Runs `run`, `calls` calls of node `n` (and of those beside it), on a core of its unit; of
    /// a node of the system's own, where the part runs.
    fn placed(&mut self, n: usize, calls: usize, run: impl FnOnce(&mut Program)) {
        match self.places[n].clone() {
            Some(place) => place.run(calls, || run(self)),
            None => run(self),
        }
    }

    /// The node of `calls` that says where they run: the first the program placed.
    fn lead(&self, calls: &[(usize, usize)]) -> usize {
        calls.iter().find(|c| self.places[c.0].is_some()).unwrap_or(&calls[0]).0
    }

    /// Whether the calls of node `m` run where `calls` do.
    fn runs_beside(&self, calls: &[(usize, usize)], m: usize) -> bool {
        match (&self.places[self.lead(calls)], &self.places[m]) {
            (Some(a), Some(b)) => a.beside(b),
            _ => true,
        }
    }

    /// Whether function `f` of node `n` is an open function only compiled into its callers.
    fn compiled_in(&self, n: usize, f: usize) -> bool {
        self.plan.nodes[n].decl.functions[f].domain == Domain::Open
            && !self.native_open.contains_key(&(n, f))
    }

    /// The engine function `f` of node `n` runs on as part of a batch: one engine holding words
    /// (not split, not an open function).
    fn batch_engine(&self, n: usize, f: usize) -> Option<usize> {
        if self.plan.nodes[n].decl.functions[f].domain == Domain::Open {
            return None;
        }
        match self.exec[n][..] {
            [e] if !self.engines[e].facts.native => Some(e),
            _ => None,
        }
    }

    /// Makes the value of open function `f` of node `n` for its native callers, if one reads it
    /// at run time: holding its type's empty value (or made for what arrived, none having
    /// arrived), it is not called.
    pub(super) fn open_call(&mut self, n: usize, f: usize, kept: bool) {
        let empty = self.arrived_root.get(&n).is_some_and(|r| self.empty_now.contains(r))
            || self.plan.nodes[n].slots.iter().any(|s| self.empty_now.contains(s));
        if let Some(&caller) = self.native_open.get(&(n, f)).filter(|_| !empty)
            && (!kept || self.runs_now(n, f))
        {
            self.running = vec![(n, f)];
            self.take_back(n);
            // Called from the run's schedule (`kept`), not from a swap check's second run.
            self.timed((n, f), kept, |p| p.native_call(n, f, caller, None));
        }
    }

    /// Runs `run`, function `call` of the run: with `Options::time_functions` on, its wall
    /// time on this thread is added to the function's when `measured` (it runs in the process's
    /// own code; threads it starts are inside that time, not summed), else the function is
    /// said not measured. Off, `run` alone.
    fn timed(&mut self, call: (usize, usize), measured: bool, run: impl FnOnce(&mut Program)) {
        if !self.options.time_functions {
            return run(self);
        }
        let start = measured.then(std::time::Instant::now);
        run(self);
        self.add_time(call, start.map(|s| s.elapsed()));
    }

    /// Adds `took` to the time of function `call` this run: not measured once, not measured.
    fn add_time(&mut self, call: (usize, usize), took: Option<std::time::Duration>) {
        match self.times.iter_mut().find(|(c, _)| *c == call) {
            Some((_, t)) => *t = t.zip(took).map(|(a, b)| a + b),
            None => self.times.push((call, took)),
        }
    }

    /// Runs function `f` of node `n` (not an open function) on engine `e`, over `cells` of its
    /// grid if it is a function over a grid (none: all of it).
    pub(super) fn run_on(&mut self, n: usize, f: usize, e: usize, cells: Option<&Cells>) {
        if !self.engines[e].facts.native {
            return self.batch(e, &[(n, f)], cells);
        }
        if self.built.contains_key(&(n, f, e)) {
            self.group_call(n, f, e);
            return self.mark_extents(n, f);
        }
        self.bring_read(n, f);
        self.native_call(n, f, e, cells);
        self.mark_extents(n, f);
    }

    /// The values function `f` of node `n` reads stored brought to the host as Rust values.
    fn bring_read(&mut self, n: usize, f: usize) {
        for r in self.plan.nodes[n].decl.functions[f].reads.clone() {
            if let Read::Input { input, how } = r
                && how != Access::Calls
                && let Some(slot) = self.plan.nodes[n].bound[input]
                && self.given_pieces(n, input).is_none()
            {
                self.bring_native(slot);
            }
        }
    }

    /// Runs function `f` of node `n` split across its engines, one per device it names or per
    /// member of its work group: each runs its share, as the type written divides
    /// ([`crate::Splitting`]), and the shares are joined into the whole value as each output's
    /// type joins them; a grid each share scatters into whole, by the scatter's combine
    /// ([`Program::joined_by_combine`]). The members of a work group run theirs at once, each on
    /// its own cores, where all are native.
    fn split_call(&mut self, n: usize, f: usize) {
        let (engines, members) = (self.exec[n].clone(), self.members[n].clone());
        let outs = written(&self.plan.nodes[n], f);
        let decl = &self.plan.nodes[n].decl;
        let items = match decl.functions[f].domain {
            Domain::Items { input } => Some(input),
            _ => None,
        };
        // Over a set, as its own type divides; over the pieces its members wrote, those; over a
        // grid, as the split it reads the pieces of divides, else as the first value it writes at
        // its own index does, read or not, else evenly.
        let scattered = self.scatters(n, f);
        let how = |p: usize| decl.functions[f].how_written(p);
        let own = (0..decl.outputs.len()).find(|&p| how(p).is_some_and(|how| !matches!(how, Out::Scatter(..))));
        let given = items.and_then(|input| self.given_pieces(n, input));
        let given = given.map(|pieces| pieces.iter().map(|p| p.0.clone()).collect::<Vec<Cells>>());
        let by = match (items, own) {
            _ if given.is_some() => None,
            (Some(input), _) => Some(self.splitting(n, input).clone()),
            (None, _) if self.divided_by(n, f).is_some() => self.divided_by(n, f).cloned(),
            (None, Some(port)) => Some(self.joined_by(self.plan.nodes[n].slots[port]).expect("checked: what is split says how")),
            (None, None) if decl.functions[f].writes.is_empty() => return,
            (None, None) => None,
        };
        let extent = match items {
            Some(input) => {
                self.bring_read(n, f);
                [self.read_by(n, input).zip(by.as_ref()).map_or(0, |(v, by)| by.count(v) as u32), 1]
            }
            None => self.known_extent(n, f),
        };
        let shares = match (given, by) {
            (Some(given), _) => given,
            (None, Some(by)) => by.shares(extent, engines.len()).unwrap_or_else(|why| super::refuse(why)),
            (None, None) => Cells::even(extent, engines.len()),
        };
        let mut pieces: Vec<Share> = vec![];
        if !members.is_empty() && engines.iter().all(|&e| self.engines[e].facts.native) {
            pieces = self.at_once(n, f, &shares, &members);
        } else {
            for (k, (&e, share)) in engines.iter().zip(&shares).enumerate() {
                match members.get(k) {
                    Some(member) => member.run(1, || self.run_on(n, f, e, Some(share))),
                    None => self.run_on(n, f, e, Some(share)),
                }
                let piece = |&slot: &usize| {
                    self.bring_native(slot);
                    std::mem::take(&mut self.slots[slot]).native.expect("a share was not produced")
                };
                let values = outs.iter().map(piece).collect();
                // Before the next share's take their place.
                let asked = scattered.iter().map(|s| s.0).filter(|&s| self.keyed(s)).collect::<Vec<_>>();
                pieces.push((values, asked.into_iter().map(|s| (s, self.host_keys(s))).collect()));
            }
        }
        let (pieces, mut keys): (Vec<_>, Vec<_>) = pieces.into_iter().unzip();
        let mut pieces: Vec<_> = pieces.into_iter().map(Vec::into_iter).collect();
        for slot in outs {
            let own = pieces.iter_mut().map(|p| p.next().expect("a piece of every output"));
            self.slots[slot] = Slot::default();
            // Each share's grid whole, joined by the scatter's combine; of a type stating no
            // split, nothing but the join the bundle carries joins them.
            if let Some(&(_, combine)) = scattered.iter().find(|(s, _)| *s == slot) {
                let keys = keys.iter_mut().map(|k| k.remove(&slot).unwrap_or_default());
                self.joined_by_combine(slot, combine, own.zip(keys).collect());
            } else if self.joined_by_a_part(slot) || self.plan.ports[slot].splittings.is_empty() {
                self.pieces.insert(slot, shares.iter().cloned().zip(own).collect());
            } else {
                self.slots[slot].native = Some(self.joined(slot, shares.iter().cloned().zip(own).collect()));
            }
        }
        self.mark_extents(n, f);
    }

    /// The slots function `f` of node `n` scatters into, each with its combine.
    pub(super) fn scatters(&self, n: usize, f: usize) -> Vec<(usize, Combine)> {
        let node = &self.plan.nodes[n];
        let into = |w: &Write| match *w {
            Write::Output { port, how: Out::Scatter(c, _) } => Some((node.slots[port], c)),
            _ => None,
        };
        node.decl.functions[f].writes.iter().filter_map(into).collect()
    }

    /// The value of `slot` whose pieces, each with the cells it holds, are `pieces`.
    pub(super) fn joined(&mut self, slot: usize, pieces: Vec<(Cells, Value)>) -> Value {
        let reuse = self.last[slot].native.take();
        self.joined_by(slot).expect("checked: what is split says how").join(pieces, reuse)
    }

    /// The split whose join joins the pieces of `slot`: the one its joining part joins by (the
    /// bundle's, or a program's in its place), else that of the type written.
    fn joined_by(&self, slot: usize) -> Option<crate::Splitting> {
        let reader = (0..self.plan.nodes.len()).filter(|&m| self.plan.nodes[m].bound.contains(&Some(slot)));
        let carried = reader.filter_map(|m| self.dynamic[m].joins()).next();
        carried.or(self.plan.ports[slot].splitting()).cloned()
    }

    /// Whether nothing but joining parts of this run reads `slot`: they join its pieces.
    fn joined_by_a_part(&self, slot: usize) -> bool {
        let mut readers = (0..self.plan.nodes.len()).filter(|&m| self.plan.nodes[m].bound.contains(&Some(slot))).peekable();
        readers.peek().is_some()
            && readers.all(|m| self.dynamic[m].hands_on())
            && !self.outputs.iter().any(|o| o.1 == slot)
            && !self.plan.late.values().chain(self.plan.copies.values()).any(|&s| s == slot)
    }

    /// The pieces on input `input` of node `n`, one per member of its work group, each with the
    /// cells it holds, where they are those the members of a group of the same members wrote:
    /// member k reads piece k.
    fn given_pieces(&self, n: usize, input: usize) -> Option<&[(Cells, Value)]> {
        let pieces = self.pieces.get(&self.plan.nodes[n].bound[input]?)?;
        (!self.members[n].is_empty() && pieces.len() == self.members[n].len()).then_some(&pieces[..])
    }

    /// How the value on input `input` of node `n` splits: as what is bound says (the pieces of a
    /// split, by the way it divides), else as the type taken does.
    fn splitting(&self, n: usize, input: usize) -> &crate::Splitting {
        let bound = self.plan.nodes[n].bound[input].and_then(|s| self.plan.ports[s].splitting());
        let taken = self.plan.nodes[n].decl.inputs[input].splitting();
        bound.or(taken).expect("checked: what is read in pieces says how")
    }

    /// The split whose pieces function `f` of node `n` reads at its own index, the edge between
    /// them of whatever timing and gates; of several, all divide by one algorithm
    /// ([`crate::split`]). None: it reads none's.
    fn divided_by(&self, n: usize, f: usize) -> Option<&crate::Splitting> {
        let node = &self.plan.nodes[n];
        node.decl.functions[f].reads.iter().find_map(|r| {
            let Read::Input { input, how: Access::AtOwn } = *r else { return None };
            let mut slot = node.bound[input]?;
            loop {
                let &(w, _) = self.plan.writer.get(&slot)?;
                let (writer, gives) = (&self.plan.nodes[w], &self.dynamic[w]);
                match gives.splits() {
                    None if self.hands_on.contains(&w) && gives.joins().is_none() => slot = writer.bound[0]?,
                    split => return split,
                }
            }
        })
    }

    /// Whether input `input` of node `n` is given a bundle of a split type of its own: then each
    /// member is given its own piece.
    fn of_split_type(&self, n: usize, input: usize) -> bool {
        let Some(slot) = self.plan.nodes[n].bound[input] else { return false };
        let port = &self.plan.ports[slot];
        port.splitting().is_some_and(|s| s.piece_type() == Some(port.ty))
    }

    /// The Rust value on input `input` of node `n`.
    fn read_by(&self, n: usize, input: usize) -> Option<&Value> {
        self.slots[self.plan.nodes[n].bound[input]?].native.as_ref()
    }

    /// Function `f` of node `n`, on a work group whose members all run native code: each member's
    /// call over its share of `shares`, all at once, each with an object of its own on a core of
    /// its own (`members`); deterministic, one after the other. Per member, what it wrote.
    fn at_once(&mut self, n: usize, f: usize, shares: &[Cells], members: &[Placed]) -> Vec<Share> {
        self.bring_read(n, f);
        let extent = self.known_extent(n, f);
        let fitted = self.fitted(n, f, extent);
        let decl = &self.plan.nodes[n].decl.functions[f];
        // Over items, what is read at a call's own index is given as the member's piece of it;
        // a bundle of a split type of its own, however it is read.
        let own = decl.reads.iter().filter_map(|r| match *r {
            Read::Input { input, how: Access::AtOwn } if matches!(decl.domain, Domain::Items { .. }) => Some(input),
            Read::Input { input, .. } if self.of_split_type(n, input) => Some(input),
            _ => None,
        });
        let mut own: Vec<usize> = own.filter(|&i| self.given_pieces(n, i).is_none()).collect();
        own.sort_unstable();
        own.dedup();
        let cut = |share: &Cells| -> Vec<(usize, Value)> {
            own.iter().filter_map(|&i| Some((i, self.splitting(n, i).piece(self.read_by(n, i)?, share)))).collect()
        };
        let cut: Vec<Vec<(usize, Value)>> = shares.iter().map(cut).collect();
        let node = &self.plan.nodes[n];
        let mut mates = self.mates.remove(&n).unwrap_or_else(|| members.iter().map(|_| (node.decl.new)(&node.knobs)).collect());
        let function = self.own_fn.get(&(n, f)).copied().unwrap_or(f);
        // The shares hold together each item of the set once.
        let items = shares.iter().map(Cells::len).sum::<usize>() as u32;
        let wanted = self.keys_wanted((n, f));
        let mut ios = vec![];
        for k in 0..members.len() {
            let given = if own.is_empty() { &fitted } else { &cut[k] };
            let cells = matches!(decl.domain, Domain::Grid(_)).then(|| &shares[k]);
            let mut io = io_of(&self.plan, &self.slots, (n, f), (extent, cells), given, (&self.counted.open_calls, &self.feeds));
            io.share = matches!(decl.domain, Domain::Items { .. }).then(|| (shares[k].clone(), items));
            io.keys_wanted = wanted.clone();
            for (i, slot) in node.bound.iter().enumerate() {
                let piece = slot.and_then(|s| self.pieces.get(&s)).filter(|p| p.len() == members.len());
                if let Some(piece) = piece.map(|p| &p[k].1) {
                    io.inputs[i] = Some(piece);
                }
            }
            ios.push(io);
        }
        // Around what each member is given: the whole value or its piece.
        let adapted: Vec<Vec<(usize, Value)>> = ios.iter().map(|io| self.adapted((n, f), io)).collect();
        let mut calls = vec![];
        for (k, ((mate, member), mut io)) in mates.iter_mut().zip(members).zip(ios).enumerate() {
            give_adapted(&mut io, node, &adapted[k]);
            calls.push((member.share().clone(), (member, &*self.engines[self.exec[n][k]].backend, mate, io)));
        }
        let run = |(member, backend, mate, mut io): (&Placed, &dyn Backend, &mut Box<dyn DynNode>, Io)| {
            member.run(1, || backend.call(mate.as_mut(), function, &mut io));
            (io.outputs, io.keys)
        };
        let gave: Vec<Left> = scheduler::at_once(calls, usize::MAX, run);
        self.mates.insert(n, mates);
        let own = |(k, (gave, keys)): (usize, Left)| {
            let read = |p: usize| !self.plan.nodes[n].decl.functions[f].leaves_unread(p);
            let gave = gave.into_iter().enumerate().filter(|g| read(g.0)).filter_map(|(p, v)| Some(self.checked_output((n, f), self.exec[n][k], p, v?)));
            (gave.collect(), self.handed(n, &wanted, keys))
        };
        gave.into_iter().enumerate().map(own).collect()
    }
}

/// Counts per source node as drawn, those of one node given by several producers (a gated
/// edge's source and its gates) joined by `join`, sorted; nodes at zero left out.
fn per_source(all: Vec<(String, u64)>, join: impl Fn(u64, u64) -> u64) -> Vec<(String, u64)> {
    let mut per: Vec<(String, u64)> = vec![];
    for (n, k) in all {
        match per.iter_mut().find(|(m, _)| *m == n) {
            Some((_, j)) => *j = join(*j, k),
            None => per.push((n, k)),
        }
    }
    per.retain(|&(_, k)| k > 0);
    per.sort();
    per
}
