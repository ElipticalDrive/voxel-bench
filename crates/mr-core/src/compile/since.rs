//! What a switch starts over in the sections reading what it made otherwise, however far on.
//!
//! What starts over inside a section is decided as its program takes over ([`super::take_over`]);
//! what is made otherwise there says so by what it gives: every value crossing an asynchronous
//! edge carries the switches it was made since ([`Since`]), each a number of its own. A section
//! taking a value made since a switch the one before was not starts over the state made of it, by
//! the same rule and just before the run that reads it, and what it gives from then on is made
//! since that switch too. So nothing waits: a value made before still goes to the state made
//! before, and the state that started over holds none. No section is told of another; one that runs nothing
//! as the switch is made, no output it makes asked for, learns it the same way once it is again.
//!
//! A section on a cycle with others reads back what it gave. As it starts over, the values
//! coming back that were made before are none any more: they are dropped until one made since
//! arrives, which starts nothing over again. So too where a section itself started over with the
//! switch, some of its nodes made otherwise, and reads values that are still to come made so:
//! those made before are dropped ([`Program::awaits`]). The same switch arriving by a second way,
//! once what it makes otherwise was given on, is said on as a change of its own, for those reading
//! it to start over again: what they took between held what the second way brought before.
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use crate::{asynchronous::Arrival, backend::Plan};
use super::Program;

/// The switches a value was made since, by number: it holds nothing made before any of them of
/// what they made otherwise.
pub(crate) type Since = Arc<BTreeSet<u64>>;

/// A number no switch had yet.
pub(crate) fn another() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}

/// What a section's program knows of the switches its values, and those it reads, were made since.
#[derive(Default)]
pub(crate) struct Known {
    /// Per node made otherwise by any, by id.
    made: HashMap<String, Since>,
    /// Per arriving node, by id, those the last value it took was made since; none before the first.
    took: HashMap<String, Since>,
    /// Per arriving node made of what this section gives, by id, those a value must be made
    /// since to be taken.
    awaited: HashMap<String, BTreeSet<u64>>,
    /// Per arriving node whose values some of what started over with a switch is made of, by id,
    /// that switch, which they are still to be made since: any made before it and every later one
    /// is not taken.
    coming: HashMap<String, u64>,
    /// The arriving nodes made of what this section gives: the node giving it, the arriving one.
    back: Vec<(usize, usize)>,
    /// Per arriving node, every node its values are made of, in any section ([`Arrival::behind`]).
    behind: HashMap<usize, Vec<String>>,
    /// Per arriving node, the input nodes of other sections its values are made of through nodes
    /// holding no state ([`Arrival::fills`]).
    fills: HashMap<usize, Vec<String>>,
    /// The arriving nodes whose values are made of those alone ([`Arrival::again`]).
    again: HashSet<usize>,
}

impl Known {
    /// Of the program of `plan`, `arrivals` what arrives there.
    pub(super) fn of(plan: &Plan, arrivals: &[Arrival]) -> Known {
        let at = |id: &str| plan.nodes.iter().position(|n| n.id == id);
        let mut known = Known::default();
        for a in arrivals {
            let Some(n) = at(&a.node) else { continue };
            known.back.extend(a.back.iter().filter_map(|s| Some((at(s)?, n))));
            known.fills.insert(n, a.fills.clone());
            known.behind.insert(n, a.behind.clone());
            known.again.extend(a.again.then_some(n));
        }
        known
    }

    /// The nodes giving what comes back, each with the arriving node it comes back at.
    pub(super) fn back(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.back.iter().copied()
    }

    /// Whether node `n` is an arriving one.
    pub(super) fn arrives(&self, n: usize) -> bool {
        self.fills.contains_key(&n)
    }

    /// The input nodes of other sections filling what is made of arriving node `n`; none where
    /// `n` is no such node.
    pub(super) fn fills(&self, n: usize) -> Option<&[String]> {
        self.fills.get(&n).map(Vec::as_slice)
    }

    /// Whether the input nodes filling what is made of arriving node `n`, given again, make again
    /// all its values.
    pub(super) fn given_again(&self, n: usize) -> bool {
        self.again.contains(&n)
    }

    /// The switches what node `id` gives now was made since.
    pub(crate) fn since(&self, id: &str) -> Since {
        self.took.get(id).or_else(|| self.made.get(id)).cloned().unwrap_or_default()
    }

    /// Whether a value of arriving node `id` made since `since` is taken: none made before what is
    /// made of it started over with a switch, or before what it comes back from did.
    pub(crate) fn takes(&self, id: &str, since: &Since) -> bool {
        self.awaited.get(id).is_none_or(|a| a.is_subset(since)) && self.coming.get(id).is_none_or(|c| since.last() >= Some(c))
    }

    /// The nodes, by id, whose values are made otherwise by `switch`.
    pub(crate) fn made_by(&self, switch: u64) -> impl Iterator<Item = &String> {
        self.made.iter().filter(move |(_, since)| since.contains(&switch)).map(|(id, _)| id)
    }
}

impl Program {
    /// What it knows of the switches its values were made since.
    pub(crate) fn known(&self) -> &Known {
        &self.known
    }

    /// What `nodes` give from now on is made since `switches` too; of the arriving ones among
    /// them, only what is so is taken.
    fn made_since(&mut self, nodes: impl IntoIterator<Item = usize>, switches: &BTreeSet<u64>) {
        for n in nodes {
            let id = &self.plan.nodes[n].id;
            if self.known.arrives(n) {
                let took = self.known.took.get(id).cloned().unwrap_or_default();
                let more: Vec<u64> = switches.difference(&took).copied().collect();
                if !more.is_empty() {
                    self.known.awaited.entry(id.clone()).or_default().extend(more);
                }
            } else {
                Arc::make_mut(self.known.made.entry(id.clone()).or_default()).extend(switches);
            }
        }
    }

    /// Goes on knowing what `old`, the program it takes over from, did, `otherwise` its nodes
    /// made otherwise by `switch`, and those `old` had not.
    pub(super) fn knows_as(&mut self, old: &mut Program, otherwise: &[usize], switch: u64) {
        let had = std::mem::take(&mut old.known);
        let arrives = |id: &String| self.known.fills.keys().any(|&n| self.plan.nodes[n].id == *id);
        self.known.took = had.took.into_iter().filter(|(id, _)| arrives(id)).collect();
        self.known.coming = had.coming.into_iter().filter(|(id, _)| arrives(id)).collect();
        self.known.made = had.made;
        // Awaited still only where it still comes back.
        let mut awaited = had.awaited;
        awaited.retain(|id, switches| {
            let from = self.known.back.iter().filter(|(_, n)| self.plan.nodes[*n].id == *id);
            let given: BTreeSet<u64> = from.flat_map(|(s, _)| self.known.since(&self.plan.nodes[*s].id).iter().copied().collect::<Vec<_>>()).collect();
            switches.retain(|s| given.contains(s));
            !switches.is_empty()
        });
        self.known.awaited = awaited;
        let ids: HashSet<&str> = old.plan.nodes.iter().map(|n| n.id.as_str()).collect();
        let new = (0..self.plan.nodes.len()).filter(|n| !ids.contains(self.plan.nodes[*n].id.as_str()) && !self.known.arrives(*n));
        let nodes: Vec<usize> = otherwise.iter().copied().chain(new).collect();
        self.made_since(nodes, &BTreeSet::from([switch]));
        // A node now made of what arrived before is made since what that was.
        let took: Vec<(usize, Since)> =
            self.known.fills.keys().filter_map(|&n| Some((n, self.known.took.get(&self.plan.nodes[n].id)?.clone()))).collect();
        for (n, since) in took.into_iter().filter(|(_, since)| !since.is_empty()) {
            let of = self.made_of(&[n]);
            self.made_since(of, &since);
        }
    }

    /// A section started fresh by `switch`, its nodes others than any section's before: what it
    /// gives is made since what the same nodes of `old`, programs that ran them, gave was, and
    /// since `switch` where made otherwise than there.
    pub(crate) fn stands_for(&mut self, old: &Program) -> Vec<usize> {
        let mut nodes = vec![None; self.plan.nodes.len()];
        for (n, node) in self.plan.nodes.iter().enumerate().filter(|(n, _)| !self.known.arrives(*n)) {
            nodes[n] = old.plan.nodes.iter().position(|m| m.id == node.id).filter(|&m| !old.known.arrives(m));
        }
        for n in (0..nodes.len()).filter(|&n| nodes[n].is_some()) {
            let since = old.known.since(&self.plan.nodes[n].id);
            if !since.is_empty() {
                self.made_since([n], &since);
            }
        }
        let [_, changed] = self.changed(old, &nodes);
        changed.into_iter().map(|c| c.0).collect()
    }

    /// What is made of `changed` ([`Program::stands_for`]) is made since `switch`.
    pub(crate) fn stood(&mut self, changed: Vec<usize>, switch: u64) {
        let of = self.made_of(&changed);
        self.made_since(of.into_iter().chain(changed), &BTreeSet::from([switch]));
    }

    /// After every section took over at `switch`, `made` the nodes whose values it made otherwise,
    /// by id: where some of what started over here with it is made of an arriving node's values,
    /// themselves still to come made otherwise, those made before are not taken; and what is made
    /// of them is made since the switch only once they came.
    pub(crate) fn awaits(&mut self, made: &HashSet<String>, switch: u64) {
        let started: HashSet<usize> = (0..self.plan.nodes.len()).filter(|&n| self.known.made.get(&self.plan.nodes[n].id).is_some_and(|s| s.contains(&switch))).collect();
        let mut later = HashSet::new();
        for (&n, _) in self.known.behind.iter().filter(|(_, behind)| behind.iter().any(|id| made.contains(id))) {
            let id = &self.plan.nodes[n].id;
            // Come back from here, it is awaited already.
            if self.known.awaited.get(id).is_some_and(|a| a.contains(&switch)) {
                continue;
            }
            let of = self.made_of(&[n]);
            if !of.is_disjoint(&started) {
                self.known.coming.insert(id.clone(), switch);
                later.extend(of);
            }
        }
        for n in later {
            if let Some(since) = self.known.made.get_mut(&self.plan.nodes[n].id) {
                Arc::make_mut(since).remove(&switch);
            }
        }
    }

    /// What arrived for the run beginning, `taken`: per arriving node, the switches its value was
    /// made since. State made of one made since a switch the node's value before was not starts
    /// over; the arriving nodes whose values, taken too, were made before what they come back
    /// from started over: none any more. Refused where a far machine cannot start over what is
    /// made of them there.
    pub(super) fn arrived_since(&mut self, taken: Vec<(String, Since)>) -> Result<Vec<String>, String> {
        let mut news = vec![];
        for (id, since) in &taken {
            let was = self.known.took.get(id);
            if was.is_some_and(|w| Arc::ptr_eq(w, since) || w == since) {
                continue;
            }
            let was = self.known.took.insert(id.clone(), since.clone());
            let awaited = self.known.awaited.remove(id).unwrap_or_default();
            self.known.coming.remove(id);
            let known = |s: &u64| awaited.contains(s) || was.as_ref().is_some_and(|w| w.contains(s));
            let new: BTreeSet<u64> = since.iter().filter(|s| !known(s)).copied().collect();
            if !new.is_empty() {
                news.push((self.plan.nodes.iter().position(|n| n.id == *id).expect("an arriving node"), new, was.is_some()));
            }
        }
        if news.is_empty() {
            return Ok(vec![]);
        }
        let mut seeds = vec![];
        for (n, mut new, before) in news {
            let of = self.made_of(&[n]);
            if before {
                // Said on before, by another way: a change of its own to those told.
                let told = |&m: &usize| self.known.made.get(&self.plan.nodes[m].id).is_some_and(|s| new.is_subset(s));
                if of.iter().any(told) {
                    new.insert(another());
                }
                seeds.push(n);
            }
            self.made_since(of, &new);
        }
        if !seeds.is_empty() {
            self.start_over_of(&seeds)?;
        }
        let stale = |(id, _): &(String, Since)| self.known.awaited.contains_key(id);
        Ok(taken.into_iter().filter(stale).map(|(id, _)| id).collect())
    }

    /// Starts over the state made of arriving nodes `seeds`, however far on, as a switch in this
    /// section does what it makes otherwise.
    fn start_over_of(&mut self, seeds: &[usize]) -> Result<(), String> {
        let of = self.made_of(seeds);
        let mut told = Ok(());
        for n in 0..self.plan.nodes.len() {
            let Some(run) = self.far_run(n) else { continue };
            let bound = self.plan.nodes[n].bound.iter().enumerate();
            let other = |s: usize| self.plan.writer.get(&self.plan.late_source(s)).is_some_and(|w| of.contains(&w.0) || seeds.contains(&w.0));
            let inputs: Vec<usize> = bound.filter(|(_, s)| s.is_some_and(other)).map(|(k, _)| k).collect();
            if !inputs.is_empty() {
                told = told.and(run.tell(&inputs));
            }
        }
        // Never a gate, its state its link; what arrived is itself the state of a node made again
        // for it.
        let given = |n: &usize| self.arriving.iter().any(|a| a.shadows.contains(n) || a.carried.contains(n));
        let mut fresh: Vec<usize> = of.into_iter().filter(|n| !self.hands_on.contains(n) && !given(n)).collect();
        fresh.sort_unstable();
        for &n in &fresh {
            if super::take_over::stateful(&self.plan.nodes[n].decl) {
                self.object_anew(n);
            }
        }
        self.begin_again(&fresh);
        // What keeps histories of the outputs outside starts them over too.
        self.caller.switched = true;
        // What is here started over all the same: run without the machine, it is not asked again.
        told
    }
}
