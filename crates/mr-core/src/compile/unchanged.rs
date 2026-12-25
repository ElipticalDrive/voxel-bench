//! What need not run again: a pure function reading the same values and state as when it last
//! ran gives what it gave then, so it is not run and its outputs keep the last run's values.
//!
//! The system keeps a count per slot (its writer's runs) and per node (the runs of its
//! functions writing its state; an input node's value set to other words than it held). A
//! function's mark is what it reads: per input, one stating its grid's extent or a scatter's
//! among them, the count of the slot read (of a slot whose
//! writer runs only inside its callers, fused or open, that writer's own mark), and its node's
//! state count when it reads its state (a function states what it reads, its state included: one
//! that writes its state without reading it sets it from its other reads alone, and the checker
//! shows one that does not). A function is not run when it is pure, its mark equals the one it
//! had when it last ran, every output it writes holds the last run's value still and the state it
//! writes, if it does, is as it left it (no other function of the node wrote it since); nor when it
//! runs once per item of an input holding none and writes nothing but its state. So a function
//! reading its state, and what reads that, runs in every run it changes.
//!
//! An empty change changes nothing: a pure function folding changes into its state (it reads an
//! input of a type of changes, [`crate::Port::changes`], and the state it writes) is not run
//! either where every change it reads is empty and what else it reads is as its last run left
//! it, that run's own write of the state included. A change is known to be empty by its value,
//! whatever its writer ran. One written on a device in the batch the function would join is not
//! known yet, so the function runs: nothing is read back or waited for to know it. Left out is a
//! function an output of which is itself of changes: what that holds where it is not run is
//! stated nowhere, and the last run's would be a change given twice.
//! One that has to run regardless (it counts its runs, or reads its own last output over a late
//! edge that may stand still) states itself not pure.
//!
//! Everything runs where these counts do not reach: in rounds and what writes a value read in
//! them, while built code is compared with what it replaces, split across engines, through
//! gates, at late or copied slots, in nodes made again for others' state. Built code swapped in
//! and knobs set run everything once again.
//!
//! All of it is one feature of the system ([`SKIP_UNCHANGED`], [`crate::of_system`]), requested
//! or not as a run begins. Not requested, every function runs in every run, and nothing is
//! counted, marked, compared or kept for it. Requested while running, the counts begin with that
//! run, which finds no mark and so runs everything there is to run (a function run once per item
//! of nothing has none). No value rests on it: what must not happen twice (a change that arrived
//! handed on, [`crate::asynchronous`]) is its giver's to see to, in either setting.

use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
};

use crate::model::{Domain, Read, Write};
use super::Program;
use crate::of_system::SystemFeature;

/// The feature: work on what did not change is not done again.
pub const SKIP_UNCHANGED: SystemFeature = SystemFeature {
    name: "skip_unchanged",
    doc: "work on what did not change since the last run is not done again, its results kept; without it: every function runs in every run, and nothing is kept or compared for it",
    default: true,
};

/// What a run did of what it could leave, and what says so.
#[derive(Default)]
pub(super) struct Unchanged {
    /// The counts and marks, while the feature is requested ([`SKIP_UNCHANGED`]).
    kept: Option<Counts>,
    /// Whether every function runs now, whatever its mark (in rounds).
    pub(super) all: bool,
    /// The functions this run called, in order.
    pub(super) ran: Vec<(usize, usize)>,
}

/// The counts and marks of [`Program`]'s functions, kept across runs.
#[derive(Default)]
struct Counts {
    /// Per slot, its writer's runs.
    slot: HashMap<usize, u64>,
    /// Per node, the runs that changed its state.
    state: HashMap<usize, u64>,
    /// Counts the knobs set and builds swapped in: every mark changes with it.
    epoch: u64,
    /// Per function, its mark when it last ran.
    marks: HashMap<(usize, usize), Vec<u64>>,
    /// Per function folding changes, its mark without them as its last run left it.
    others: HashMap<(usize, usize), Vec<u64>>,
    /// Per function writing its node's state, that state's count as it left it.
    left: HashMap<(usize, usize), u64>,
    /// The slots given the last run's values again this run, their writer not run.
    kept_slots: Vec<usize>,
}

impl Counts {
    /// The runs of slot `s`'s writer.
    fn of(&self, s: usize) -> u64 {
        self.slot.get(&s).copied().unwrap_or(0)
    }
}

impl Unchanged {
    /// Whether runs are counted: whether a value set anew differs matters only then.
    pub(super) fn counts(&self) -> bool {
        self.kept.is_some()
    }

    /// Every function runs in the next run, whatever its mark.
    pub(super) fn run_anew(&mut self) {
        self.kept.iter_mut().for_each(|c| c.epoch += 1);
    }
}

/// How deep marks follow writers compiled into their callers before taking a slot as changed.
const DEPTH: usize = 64;

impl Program {
    /// Does, from the run beginning now on, as the views request of the system.
    pub(super) fn follow_requests(&mut self) {
        self.unchanged.ran.clear();
        match (self.requests.ask(&SKIP_UNCHANGED), &mut self.unchanged.kept) {
            (true, Some(counts)) => counts.kept_slots.clear(),
            (true, none) => {
                *none = Some(Counts::default());
                // Read by counts begun before these.
                self.read.clear();
            }
            (false, kept) => *kept = None,
        }
    }

    /// The counts, while the feature is requested.
    fn counts(&mut self) -> &mut Counts {
        self.unchanged.kept.as_mut().expect("counted")
    }

    /// Whether function `f` of node `n` runs now. If not, its outputs take the last run's values
    /// again; if so, its run is counted (before it, so a later function reading what it writes
    /// sees it changed).
    pub(super) fn runs_now(&mut self, n: usize, f: usize) -> bool {
        if !self.unchanged.counts() {
            self.unchanged.ran.push((n, f));
            return true;
        }
        let decl = &self.plan.nodes[n].decl.functions[f];
        let free = decl.pure
            && !self.unchanged.all
            && self.checking.is_none()
            && self.exec[n].len() == 1
            && !self.over_gates.iter().any(|c| c.gate == n)
            && self.made_by_its_own_runs(n)
            && !self.read_in_rounds(n, f);
        if free && let Domain::Items { input } = decl.domain
            && decl.writes == [Write::State]
            && self.plan.nodes[n].bound[input].is_some_and(|s| self.holds_none(s))
        {
            return false;
        }
        let mark = self.mark(n, f, 0, true);
        let written = super::bind::written(&self.plan.nodes[n], f);
        let kept = written
            .iter()
            .all(|&s| self.last[s].native.is_some() || !self.last[s].held.is_empty());
        let folds = self.folds_changes(n, f);
        let writes_state = self.plan.nodes[n].decl.functions[f].writes_state();
        // The changes last: whether a value is empty may cost making its stored form.
        let counts = self.unchanged.kept.as_ref().expect("counted");
        let same = counts.marks.get(&(n, f)) == Some(&mark)
            || folds && counts.others.get(&(n, f)) == Some(&self.mark(n, f, 0, false)) && self.no_changes(n, f);
        let as_left = !writes_state || counts.left.get(&(n, f)) == Some(&self.state_count(n));
        if free && kept && same && as_left {
            for s in written {
                self.slots[s] = std::mem::take(&mut self.last[s]);
                self.counts().kept_slots.push(s);
            }
            return false;
        }
        self.counts().marks.insert((n, f), mark);
        for s in written {
            *self.counts().slot.entry(s).or_default() += 1;
        }
        if writes_state {
            *self.counts().state.entry(n).or_default() += 1;
            let left = self.state_count(n);
            self.counts().left.insert((n, f), left);
        }
        if folds {
            // After its own write is counted: only another's differs from it.
            let others = self.mark(n, f, 0, false);
            self.counts().others.insert((n, f), others);
        }
        self.unchanged.ran.push((n, f));
        true
    }

    /// Slot `s`'s writer's runs, if this run gave it the last run's value again (its writer
    /// not run): equal counts at two runs say no run wrote it between them.
    pub(super) fn unwritten(&self, s: usize) -> Option<u64> {
        self.unchanged.kept.as_ref().filter(|c| c.kept_slots.contains(&s)).map(|c| c.of(s))
    }

    /// Slot `s`'s writer's runs so far; 0 where they are not counted.
    pub(super) fn writes(&self, s: usize) -> u64 {
        self.unchanged.kept.as_ref().map_or(0, |c| c.of(s))
    }

    /// Whether the values of `slot` are changes.
    fn of_changes(&self, slot: usize) -> bool {
        self.plan.ports[slot].changes.is_some()
    }

    /// The slots of changes function `f` of node `n` reads.
    fn changes_read(&self, n: usize, f: usize) -> impl Iterator<Item = usize> + '_ {
        let node = &self.plan.nodes[n];
        let read = node.bound.iter().enumerate().filter(move |(input, _)| node.decl.functions[f].reads_input(*input));
        read.filter_map(|(_, slot)| *slot).filter(move |&s| self.of_changes(s))
    }

    /// Whether function `f` of node `n` folds changes into its state and gives none.
    fn folds_changes(&self, n: usize, f: usize) -> bool {
        let decl = &self.plan.nodes[n].decl.functions[f];
        decl.writes_state()
            && decl.reads.contains(&Read::State)
            && self.changes_read(n, f).next().is_some()
            && !super::bind::written(&self.plan.nodes[n], f).into_iter().any(|s| self.of_changes(s))
    }

    /// Whether every change function `f` of node `n` reads is empty now (unknown: no).
    fn no_changes(&self, n: usize, f: usize) -> bool {
        self.changes_read(n, f).all(|s| self.holds_none(s))
    }

    /// What function `f` of node `n` reads, as counts (see the module's documentation); its
    /// inputs of changes too, or not (`changes`).
    fn mark(&self, n: usize, f: usize, depth: usize, changes: bool) -> Vec<u64> {
        let decl = &self.plan.nodes[n].decl.functions[f];
        let mut mark = vec![self.unchanged.kept.as_ref().map_or(0, |c| c.epoch)];
        for (input, slot) in self.plan.nodes[n].bound.iter().enumerate() {
            if decl.reads_input(input) && (changes || !slot.is_some_and(|s| self.of_changes(s))) {
                mark.push(slot.map_or(0, |s| self.slot_count(s, depth)));
            }
        }
        if decl.reads.contains(&Read::State) {
            mark.push(self.state_count(n));
        }
        mark
    }

    /// The count of `slot` (see the module's documentation); one changing every run where
    /// counts do not reach.
    fn slot_count(&self, slot: usize, depth: usize) -> u64 {
        let always = u64::MAX - self.counted.runs_begun;
        let plan = &self.plan;
        if depth > DEPTH
            || plan.late.contains_key(&slot)
            || plan.copies.contains_key(&slot)
            || plan.empty.contains_key(&slot)
        {
            return always;
        }
        let Some(&(p, g)) = plan.writer.get(&slot) else { return always };
        let scheduled = plan.nodes[p].decl.functions[g].domain != Domain::Open
            && self.schedule.contains(&(p, g));
        if scheduled {
            return self.writes(slot);
        }
        if !self.made_by_its_own_runs(p) {
            return always;
        }
        let mut h = DefaultHasher::new();
        self.mark(p, g, depth + 1, true).hash(&mut h);
        h.finish()
    }

    /// The count of node `n`'s state: the runs that changed it.
    fn state_count(&self, n: usize) -> u64 {
        if !self.made_by_its_own_runs(n) {
            return u64::MAX - self.counted.runs_begun;
        }
        self.unchanged.kept.as_ref().and_then(|c| c.state.get(&n)).copied().unwrap_or(0)
    }

    /// After input node `name`'s value was set: if `changed`, its state counts once more.
    pub(super) fn input_changed(&mut self, name: &str, changed: bool) {
        if changed && self.unchanged.counts() && let Some(n) = self.plan.nodes.iter().position(|p| p.id == name) {
            *self.counts().state.entry(n).or_default() += 1;
        }
    }

    /// Whether node `n`'s state changes only by its own functions' runs (not a node made again
    /// with another's state).
    fn made_by_its_own_runs(&self, n: usize) -> bool {
        !self.plan.shadow.contains_key(&n)
            && !self.kept_nodes.contains(&n)
            && !self.given.contains_key(&n)
            && !self.arrived_root.contains_key(&n)
    }

    /// Whether function `f` of node `n` writes a value a function run in rounds reads (the
    /// rounds may write over it).
    fn read_in_rounds(&self, n: usize, f: usize) -> bool {
        let written = super::bind::written(&self.plan.nodes[n], f);
        self.rounds
            .iter()
            .flat_map(|r| &r.body)
            .any(|&(m, _)| self.plan.nodes[m].bound.iter().flatten().any(|s| written.contains(s)))
    }

    /// Whether `slot` holds no items now (unknown: no).
    fn holds_none(&self, slot: usize) -> bool {
        let s = &self.slots[slot];
        (s.native.is_some() || !s.held.is_empty()) && self.is_empty(slot)
    }
}
