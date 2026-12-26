//! Running on without a far machine that is lost.
//!
//! A machine may name a fallback, a unit of this machine ([`crate::Fallback`]). Where it does not
//! answer as the program is compiled, what stood on it is compiled for that unit instead
//! ([`crate::far::diverted`]), with a warning ([`Program::diverted`]). That it can run there was
//! judged before, as at every compile, the machine answering or not.
//!
//! A program runs without the machine from then on, and so does every one compiled anew from it (a
//! switch, a structure handed, an observation): it never goes back by itself, as the machine's state
//! is gone, and going back would start its nodes over once more, unasked. Compiled again from the
//! structure as given (a restart), the machine is tried first.
//!
//! Lost while the program runs (found by the run asking it, by a producer's, or before a run by
//! looking), what runs without it is compiled beside the program and takes over between two runs,
//! as a structure handed does ([`super::handed`]): waited for where this part itself runs nodes of
//! the machine, or builds are ([`Options::builds`](super::Options)), else in the background, the
//! runs going on meanwhile with nothing arriving from what is lost. What it was asked for is given
//! by a run made after that: the caller sees no failure. All of the machine's nodes go together.
//!
//! What the machine held is gone. Its nodes start as compiled, what is made of them starts over (as
//! of any node read in place of another), the input nodes filling such state are named
//! ([`Program::restarted`]), and what was on its way over an asynchronous edge from it is dropped.
//! Every other node keeps its object, its state and its values, those in a part with it too: that
//! part goes on with the nodes standing in ([`crate::asynchronous`]'s `stand_in`).
//!
//! A run the loss is found in is left ([`Program::leave_lost`]): what arrived for it is taken again,
//! and each value it did not get to is what it was before. A node that ran in it already, before it
//! asked the machine, has run once more than its readers saw: its state cannot be taken back. Most
//! losses are found before a run, and cost none.
//!
//! Where what is to run without it is refused, the program fails with the loss, as where the machine
//! names no fallback, and the refusal is said with it.
use std::sync::mpsc::TryRecvError;

use crate::{asynchronous::{Instead, stand_in, standing}, far::Lost};
use super::{Builds, Failure, Program, Source, handed::Compiling, program::Running};

/// What is compiled to run without far machines lost.
pub(super) struct Diverting {
    lost: Vec<Lost>,
    compiling: Compiling,
}

/// Adds `found` to `lost`, each machine once.
fn join(lost: &mut Vec<Lost>, found: impl IntoIterator<Item = Lost>) {
    for l in found {
        if !lost.iter().any(|m| m.machine == l.machine) {
            lost.push(l);
        }
    }
}

impl Program {
    /// Per far machine that is lost and that it runs without, a warning naming it, why, the unit
    /// its nodes run on instead, and what brings it back (module doc).
    pub fn diverted(&self) -> Vec<String> {
        self.diverted.iter().map(Lost::warning).collect()
    }

    /// Follows the far machines lost (module doc), `found` one of them: run without from now on
    /// where that is compiled, `now`: waited for in any case.
    pub(super) fn follow_lost(&mut self, found: Option<Lost>, now: bool) {
        let Source::BuiltStructure(source) = &self.source else { return };
        if source.topology.fallbacks.is_empty() {
            return;
        }
        let mut lost: Vec<Lost> = found.into_iter().collect();
        while self.failed.is_none() {
            self.join_lost(&mut lost);
            if lost.is_empty() {
                self.diverting = None;
                return;
            }
            let with = self.compiled_with();
            let going = self.diverting.take().filter(|d| d.lost == lost && d.compiling.with == with);
            let compiling = match going.map_or_else(|| self.compile_without(&lost), |d| Ok(d.compiling)) {
                Ok(compiling) => compiling,
                Err(why) => return self.not_diverted(&lost, &why),
            };
            let own = self.far_runs().any(|r| lost.iter().any(|l| l.machine == r.machine()));
            let arrived = match now || own || self.options.builds == Builds::Wait {
                true => compiling.arrive.recv().map_err(|_| TryRecvError::Disconnected),
                false => compiling.arrive.try_recv(),
            };
            let took = match arrived {
                Err(TryRecvError::Empty) => return self.diverting = Some(Diverting { lost, compiling }),
                Err(TryRecvError::Disconnected) => Err("the thread compiling it ended".into()),
                // A producer came or went meanwhile: compiled again beside those there now.
                Ok(Ok((made, _))) if !made.goes_on(&self.running()) => continue,
                Ok(Ok((made, set))) => {
                    let instead = self.instead_of(&lost);
                    let stood_in = stand_in(&mut self.producers, self.gives.as_mut().map(|g| &mut g.0), &instead);
                    let took = self.become_handed(made, set, &compiling.structure);
                    match took {
                        Ok(()) => drop(stood_in),
                        Err(_) => stood_in.refused(),
                    }
                    took
                }
                Ok(Err(e)) => Err(super::said(&e)),
            };
            match took {
                Ok(()) => lost.drain(..).for_each(|l| eprintln!("{}", l.warning())),
                Err(why) => {
                    // Another machine lost meanwhile may be why: without both, it may run.
                    let before = lost.len();
                    self.join_lost(&mut lost);
                    if lost.len() == before {
                        self.not_diverted(&lost, &why);
                    }
                }
            }
        }
    }

    /// Leaves the run that failed by a far machine lost that names a fallback, where one did: the
    /// program has not failed, and holds what it held before it (module doc).
    pub(crate) fn leave_lost(&mut self) -> Option<Lost> {
        let lost = self.failed.as_ref()?.lost.as_deref().filter(|l| l.fallback.is_some())?.clone();
        // A producer's is the one's to see to that holds the run.
        self.failed = None;
        self.leave_run();
        Some(lost)
    }

    /// Joins to `lost` the machines naming a fallback found lost by a run of a producer, or by
    /// looking, that it does not run without yet.
    fn join_lost(&self, lost: &mut Vec<Lost>) {
        join(lost, self.diverting.iter().flat_map(|d| d.lost.clone()));
        join(lost, self.far_runs().filter_map(crate::far::Running::lost));
        join(lost, self.producers.iter().filter_map(crate::asynchronous::Producer::lost));
        lost.retain(|l| !self.diverted.iter().any(|d| d.machine == l.machine));
    }

    /// Per run of the machines `lost` among its nodes or a producer's, the nodes standing in for it.
    fn instead_of(&self, lost: &[Lost]) -> Instead {
        let Source::BuiltStructure(source) = &self.source else { return Instead::new() };
        let there = crate::far::there(source, &self.lib).into_iter();
        let there = there.filter(|t| lost.iter().any(|l| l.machine == t.machine()));
        there.map(|t| (t.label().to_string(), t.nodes().to_vec())).collect()
    }

    /// Compiles what runs without the machines `lost` in the background, beside this program.
    fn compile_without(&self, lost: &[Lost]) -> Result<Compiling, String> {
        let Source::BuiltStructure(source) = &self.source else { return Err("a producer's program".into()) };
        let instead = self.instead_of(lost);
        let Running { mut producers, lines, .. } = self.running();
        producers.iter_mut().for_each(|p| p.0 = standing(&p.0, &instead));
        let diverted = self.diverted.iter().chain(lost).cloned().collect();
        let running = Running { producers, lines: lines.standing(&instead), computes: self.asked(), diverted, ..self.running() };
        self.compile_aside(self.as_switched(source), self.compiled_with(), running, false)
    }

    /// The program fails by the loss of `lost`: what runs without them is refused for `why`.
    fn not_diverted(&mut self, lost: &[Lost], why: &str) {
        let l = &lost[0];
        let unit = l.fallback.as_deref().unwrap_or("none");
        let reason = format!("lost: {l}; what stood on it cannot run on its fallback, unit `{unit}`: {why}");
        self.diverting = None;
        self.failed = Some(Failure { lost: Some(Box::new(Lost { fallback: None, ..l.clone() })), ..Failure::new("the program", reason) });
    }

    /// The run under way is left where it stands: what arrived for it is taken again by the next, a
    /// value it did not write is the one before, a late one carried back to what it is of.
    fn leave_run(&mut self) {
        self.feeds.iter().for_each(|f| f.left());
        for f in self.rounds.iter().flat_map(|r| &r.fed) {
            self.plan.nodes[f.input.0].bound[f.input.1] = Some(f.first);
        }
        self.round = 0;
        self.unchanged.all = false;
        let holds = |s: &super::Slot| s.native.is_some() || !s.held.is_empty();
        // From what is no late value on, so that each takes the value carried from it.
        let mut late: Vec<(usize, usize, usize)> = self.plan.late.iter().map(|(&l, &of)| {
            (std::iter::successors(Some(of), |s| self.plan.late.get(s).copied()).count(), l, of)
        }).collect();
        late.sort_unstable();
        for (_, l, of) in late {
            if self.starting.contains(&l) {
                self.slots[l] = super::Slot::default();
            } else if !holds(&self.slots[of]) {
                self.slots[of] = std::mem::take(&mut self.slots[l]);
            }
        }
        // Late open functions: the slot standing for them, of a node made again.
        let open: Vec<usize> = self.plan.empty.keys().copied().collect();
        for slot in open {
            let (s, _) = self.plan.writer[&slot];
            let of = self.plan.shadow[&s];
            let Some(port) = self.plan.nodes[s].slots.iter().position(|&x| x == slot).filter(|_| of != s) else { continue };
            let source = self.plan.nodes[of].slots[port];
            if !holds(&self.slots[source]) {
                self.slots[source] = std::mem::take(&mut self.slots[slot]);
                if self.empty_now.contains(&slot) {
                    self.empty_now.insert(source);
                }
            }
        }
        for (s, last) in self.slots.iter_mut().zip(&mut self.last) {
            if !holds(s) {
                *s = std::mem::take(last);
            }
        }
    }
}
