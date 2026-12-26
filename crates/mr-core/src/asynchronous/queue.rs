//! What waits on an asynchronous edge: a producer's line and its queues, one per source node and
//! part reading it, and how values join and are taken.
use std::{
    any::TypeId,
    collections::{BTreeSet, HashMap, VecDeque},
    sync::Arc,
};

use crate::{Port, compile::{Failure, Since}, far::Lost, structure::EdgeSpec, input::InputSet, model::{KnobDecl, Spacing}};
use super::open::HandedClosure;

/// The knobs an asynchronous edge has.
pub(crate) const KNOBS: &[KnobDecl] = &[KnobDecl {
    name: "waiting",
    default: Some(1.0),
    doc: "how many finished values may wait on the edge (a whole number from 1, or inf)",
    range: Some((1.0, 64.0)),
    step: 1.0,
    spacing: Spacing::Logarithmic,
    ..KnobDecl::NONE
}];

/// How many finished values may wait on asynchronous edge `e` (`None`: any number), or why
/// what it says is no such number.
pub(crate) fn waiting(e: &EdgeSpec) -> Result<Option<u64>, String> {
    let v = e.knob("waiting").ok_or("not an asynchronous edge")?;
    if v == f64::INFINITY {
        Ok(None)
    } else if v >= 1.0 {
        Ok(Some(v as u64))
    } else {
        Err(format!(
            "knob `waiting` is how many finished values may wait: a whole number from 1, or inf, not {v}"
        ))
    }
}

/// A part of a split structure: the caller's, or the producer of that index.
pub(crate) type PartId = Option<usize>;

/// A part reading a source, as its queue is kept under: the caller's, or the producer of these
/// nodes, the same in every program compiled anew that has a producer of just them (its index
/// there may be another). One of other nodes is another reader: what waited for the one before
/// is not its.
pub(super) type Reader = Option<Arc<BTreeSet<String>>>;

/// What a producer and the parts reading it share.
#[derive(Default)]
pub(super) struct Line {
    /// Whether a part reading it ran; the producer runs only from then.
    pub(super) started: bool,
    /// Per source node and part reading it, what waits for that part.
    pub(super) queues: HashMap<(String, Reader), Queue>,
    pub(super) failed: Option<Failure>,
    /// It has a program to run ([`Shared::program`]): rousing it means something.
    pub(super) has_program: bool,
    /// How many changes wait for its program or are being made to it ([`Shared::change`]): it
    /// starts no run meanwhile.
    pub(super) asked: usize,
    /// Programs are being compiled anew: the producer runs nothing and gives nothing.
    pub(super) paused: bool,
    /// A run of the producer is under way.
    pub(super) in_run: bool,
    /// How many runs of the producer began.
    pub(super) begun: u64,
    /// Changes asked of the producer while a run of its was under way.
    pub(super) asked_in_runs: u64,
    /// What the caller set at its input nodes since its last run began: taken as the next
    /// begins, so a caller setting one never waits for a run under way.
    pub(super) set: Vec<InputSet>,
    /// The input nodes filling state its runs started over as a value arrived, not yet asked.
    pub(super) restarted: Vec<String>,
}

impl Line {
    /// The far machine lost that it failed by, where that names a fallback: the program holding
    /// the run sees to it ([`crate::compile`]).
    pub(super) fn lost(&self) -> Option<&Lost> {
        self.failed.as_ref()?.lost.as_deref().filter(|l| l.fallback.is_some())
    }

    /// The failure the parts reading it take: none of a machine lost that is seen to
    /// ([`Line::lost`]), of which they see no more than that nothing arrives.
    pub(super) fn fails(&self) -> Option<&Failure> {
        self.failed.as_ref().filter(|_| self.lost().is_none())
    }

    /// Whether the producer is to start nothing now: it stops with its program, a change waits
    /// for it, or programs are being compiled anew.
    pub(super) fn held(&self) -> bool {
        !self.has_program || self.asked > 0 || self.paused
    }
}

/// What a source's values are made of, per output read asynchronously: its type and, for open
/// functions, what the ports of the nodes they are made over hold ([`crate::parts`]).
type Carries = Vec<(TypeId, Vec<crate::parts::Held>)>;

/// Per output read asynchronously, where its type's values are changes ([`Port::changes`]), how
/// they join.
pub(super) fn changes(ports: &[Port], closures: &[Option<HandedClosure>]) -> Vec<Option<crate::ChangesJoin>> {
    ports.iter().zip(closures).map(|(p, c)| p.changes.filter(|_| c.is_none())).collect()
}

fn carries(ports: &[Port], closures: &[Option<HandedClosure>]) -> Carries {
    let over = |c: &Option<HandedClosure>| c.iter().flat_map(|c| &c.nodes).map(|n| n.held.clone()).collect();
    ports.iter().zip(closures).map(|(p, c)| (p.ty, over(c))).collect()
}

/// One output of a source handed on: its stored form and, when its writer wrote it over a
/// grid, that grid's width and height.
pub(crate) type Words = (Arc<[u32]>, Option<[u32; 2]>);

/// What waits at one place of a queue: a value, or where values of changes joined a full queue
/// ([`Queue::put`]) several, oldest first, each its asynchronous outputs in their stored form.
#[derive(Clone)]
pub(super) struct Place {
    values: Vec<Vec<Words>>,
    /// The switches they were made since, one and all.
    since: Since,
    /// Where values pile here: the pile's words, and what they were after it was last joined (0:
    /// not yet).
    pile: Option<(usize, usize)>,
    /// How many values joined into one in the pile, besides that one.
    piled: u64,
}

impl Place {
    /// How many values the producer finished are in it.
    fn count(&self) -> u64 {
        self.values.len() as u64 + self.piled
    }
}

/// The values of a source node waiting for one part reading it.
#[derive(Clone)]
pub(super) struct Queue {
    /// The places waiting, oldest first: what the producer finished and the part has not taken.
    pub(super) values: VecDeque<Place>,
    /// What they are made of.
    pub(super) carries: Carries,
    /// Per output, where its type's values are changes, how they join: where one is, a run of
    /// the reader takes every value waiting ([`Queue::take`]).
    changes: Vec<Option<crate::ChangesJoin>>,
    /// The producer runs only while fewer values than this wait here.
    most: Option<u64>,
    /// How many the part took so far.
    pub(super) taken: u64,
    /// How many were never taken: replaced by a newer value (only where the caller's part gives
    /// them), or made before what would read them started over ([`Queue::take`]).
    pub(super) replaced: u64,
    /// The value the part took when its run started, until its arriving node hands it on.
    pub(super) held: Option<Vec<Words>>,
    /// Where the reader's run may be left ([`super::Feed::next`]): what it took as its run started,
    /// taken again by the next one after a run left.
    pub(super) kept: Option<(Vec<Words>, Since)>,
    pub(super) again: Option<(Vec<Words>, Since)>,
    /// The number of the producer's run last begun as what waited was emptied ([`Queue::empty`]):
    /// what that run and those before it finish later is emptied too.
    pub(super) emptied: Option<u64>,
    /// The part reading it started a run (on a cycle, its first run reads the empty value).
    pub(super) started: bool,
    /// Nothing that runs reads what waits here ([`super::producer::mark_read`]): no run of the
    /// part takes it, and it holds the producer back no further than the queues that are read.
    pub(super) unread: bool,
    pub(super) by: ReadBy,
    /// The node its values are reported under: the source of the edge as drawn (a gate's
    /// values: its edge's source, [`BuiltStructure::gated`]).
    pub(super) shown: String,
}

/// What reads the values of a queue.
#[derive(Clone, Copy)]
pub(super) enum ReadBy {
    /// The reader of an edge as drawn, whose values are reported per source node.
    Edge {
        /// A part made only of gates: what that part took has not yet arrived at the edge's
        /// reader, so is reported as no arrival.
        to_gates: bool,
        /// A producer the producer reaches back through asynchronous edges: the producer starts a
        /// run whatever waits here, and gives the value it finished once there is room (its
        /// reader takes one whenever it starts a run, never waiting for it).
        in_cycle: bool,
    },
    /// The caller, observing an edge: its values never hold the producer, the newest replacing
    /// the oldest where as many as may wait are waiting, and none joined: the last value made.
    Observation,
    /// The caller, taking an output a producer makes.
    Output,
}

impl Queue {
    /// One nothing waits in yet, for the values of `ports` (`closures`: what those of open
    /// functions are made over).
    pub(super) fn new(ports: &[Port], closures: &[Option<HandedClosure>], most: Option<u64>, shown: String, by: ReadBy) -> Queue {
        Queue {
            values: VecDeque::new(),
            carries: carries(ports, closures),
            changes: match by {
                ReadBy::Observation => vec![None; ports.len()],
                _ => changes(ports, closures),
            },
            most,
            taken: 0,
            replaced: 0,
            held: None,
            kept: None,
            again: None,
            emptied: None,
            started: false,
            unread: false,
            by,
            shown,
        }
    }

    /// Whether the part reading it is on a cycle with the producer.
    pub(super) fn in_cycle(&self) -> bool {
        matches!(self.by, ReadBy::Edge { in_cycle: true, .. })
    }

    /// Whether one more value may wait: unread, the newest alone.
    fn has_room(&self) -> bool {
        match self.unread {
            true => self.values.is_empty(),
            false => self.most.is_none_or(|most| (self.values.len() as u64) < most),
        }
    }

    /// Whether the producer may give its next value here: there is room, or the queue never
    /// holds it.
    pub(super) fn takes(&self) -> bool {
        self.unread || matches!(self.by, ReadBy::Observation) || self.has_room()
    }

    /// Whether an output's type states that its values are changes.
    fn of_changes(&self) -> bool {
        self.changes.iter().any(Option::is_some)
    }

    /// `value`, made since the switches `since`, joins those waiting. Where as many wait as may
    /// and its writer is not held back: of changes it joins the newest waiting, taken with it,
    /// none lost; any other value replaces the oldest, counted where `counted` and the queue is
    /// read. Changes made since a switch the newest was not never join it: they wait at a place
    /// more, one a switch.
    ///
    /// The values piled on the newest are joined into one once their words reach twice what
    /// they were after the last such joining, and at least twice [`crate::PILE_FLOOR`]: what
    /// waits stays within twice the joined size (a join keeping each cell's last change: the
    /// cells changed), and joining costs a constant times the words that arrived.
    pub(super) fn put(&mut self, value: Vec<Words>, since: Since, counted: bool) {
        let alike = self.values.back().is_some_and(|p| p.since == since);
        if !self.has_room() && (alike || !self.of_changes()) {
            if self.of_changes()
                && let Some(Place { values: newest, pile, piled, .. }) = self.values.back_mut()
            {
                let (words, joined) = pile.get_or_insert_with(|| (newest.iter().map(|v| words_of(v)).sum(), 0));
                *words += words_of(&value);
                newest.push(value);
                if *words >= 2 * (*joined).max(crate::PILE_FLOOR) {
                    let all = std::mem::take(newest);
                    *piled += all.len() as u64 - 1;
                    let one = join_all(&self.changes, all).expect("values piled");
                    (*words, *joined) = (words_of(&one), words_of(&one));
                    newest.push(one);
                }
                return;
            }
            self.values.pop_front();
            self.replaced += u64::from(counted && !self.unread);
        }
        self.values.push_back(Place { values: vec![value], since, pile: None, piled: 0 });
    }

    /// What a run of the part reading it takes: the oldest value waiting; where an output's
    /// type states that its values are changes, every value waiting (but for those made since a
    /// switch the oldest was not, the next run's), an output of such a type
    /// holding theirs joined by the type's join in one call, oldest first (the cost of the sum
    /// of their sizes), and any other the newest's; with it, the switches it was made since.
    /// Those before the first that `takes` takes by that are dropped, counted as replaced.
    pub(super) fn take(&mut self, takes: impl Fn(&Since) -> bool) -> Option<(Vec<Words>, Since)> {
        while let Some(stale) = self.values.pop_front_if(|p| !takes(&p.since)) {
            self.replaced += stale.count();
        }
        let first = self.values.pop_front()?;
        let since = first.since.clone();
        self.taken += first.count();
        let mut all = first.values;
        while self.of_changes()
            && let Some(next) = self.values.pop_front_if(|p| p.since == since)
        {
            self.taken += next.count();
            all.extend(next.values);
        }
        Some((join_all(&self.changes, all)?, since))
    }

    /// The changes that wait change nothing, nor will those of the producer's runs up to number
    /// `begun`, finished later: they are given again whole, what reads them having started over.
    /// Outputs of any other type, and how many values wait, are as they were.
    pub(super) fn empty(&mut self, begun: u64) {
        self.emptied = Some(begun);
        for place in &mut self.values {
            place.values.iter_mut().for_each(|v| no_change(&self.changes, v));
            place.pile = None;
        }
        for (value, _) in self.kept.iter_mut().chain(&mut self.again) {
            no_change(&self.changes, value);
        }
    }

    /// `value`, finished by the producer's run number `run`, as it is to wait here
    /// ([`Queue::empty`]).
    pub(super) fn finished(&self, mut value: Vec<Words>, run: u64) -> Vec<Words> {
        if self.emptied.is_some_and(|e| run <= e) {
            no_change(&self.changes, &mut value);
        }
        value
    }

    /// No value waits.
    pub(super) fn clear(&mut self) {
        self.values.clear();
        (self.kept, self.again) = (None, None);
    }
}

/// Each output of `value` of a type of changes (`changes`) changes nothing.
fn no_change(changes: &[Option<crate::ChangesJoin>], value: &mut [Words]) {
    value.iter_mut().zip(changes).filter(|(_, c)| c.is_some()).for_each(|(w, _)| *w = (Arc::from([]), None));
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
