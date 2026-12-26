//! A program compiled anew from a running one (an edge observed, or no longer; another structure
//! handed to it: [`super::handed`]), taking over what runs.

use std::{
    collections::{HashMap, HashSet},
    panic::{AssertUnwindSafe, catch_unwind},
};

use crate::{Component, DynNode, Library, Port, backend::{Plan, PlanNode}, structure::BuiltStructure, input::InputElement};
use super::{NodeState, Program, Source, engines::Engine, failure::{Invalid, invalid, panic_text}};

/// Per node and per slot of a program compiled anew, the same one of the running program it
/// takes over from ([`Program::mapping`]).
pub(crate) struct Mapping {
    nodes: Vec<Option<usize>>,
    slots: Vec<Option<usize>>,
    /// The nodes of both whose ports carry other types or hold other parts than before
    /// ([`crate::parts`]), or whose code chooses otherwise (by a feature, say): their objects are
    /// made anew, given their state.
    anew: Vec<usize>,
    /// The nodes starting over, made of something now made otherwise ([`Program::otherwise`]):
    /// their values and declared state start as compiled; other objects are kept, but of a node
    /// that is of another component now.
    fresh: Vec<usize>,
    /// The nodes made otherwise, and all made of them, gates and arriving nodes too.
    otherwise: Vec<usize>,
    /// Per far machine's run of both, its inputs (by index) whose values are made otherwise: told
    /// it as this program is made ready ([`crate::far`]).
    crossing: Vec<(usize, Vec<usize>)>,
    /// What each input node of the running program held.
    pub(super) held: Vec<(String, InputElement)>,
}

/// Whether ports `a` and `b` (one port, compiled twice) carry the same: one type, holding the
/// same parts (which one Rust type may hold any set of). What an input node states is a request,
/// no part of the value ([`crate::parts::given_bits`]): who chooses by it is found by its choice.
fn carries_alike(a: &Port, b: &Port) -> bool {
    let given = crate::parts::given_bits;
    a.ty == b.ty && given(a) == given(b)
}

/// Whether an object made for `a` is one made for `b` (a node, compiled twice): their ports carry
/// the same and their code chooses the same.
fn made_alike(a: &PlanNode, b: &PlanNode) -> bool {
    let alike = |(a, b): (&Port, &Port)| a.name == b.name && carries_alike(a, b);
    let ports = |a: &[Port], b: &[Port]| a.len() == b.len() && a.iter().zip(b).all(alike);
    ports(&a.decl.inputs, &b.decl.inputs) && ports(&a.decl.outputs, &b.decl.outputs) && a.knobs.choose_alike(&b.knobs)
}

/// Whether a node so declared has a state.
pub(super) fn stateful(decl: &Component) -> bool {
    decl.functions.iter().any(|f| f.writes_state())
}

impl Program {
    /// What slot `s` holds, by names another program of the same nodes has too: the id of the
    /// node writing it, the output, and from how many runs before.
    fn wired(&self, s: usize) -> Option<(&str, &str, usize)> {
        let (mut at, mut before) = (s, 0);
        while let Some(&from) = self.plan.late.get(&at).or(self.plan.copies.get(&at)) {
            before += usize::from(self.plan.late.contains_key(&at));
            at = from;
        }
        let node = &self.plan.nodes[self.plan.writer.get(&at)?.0];
        let port = node.slots.iter().position(|&o| o == at)?;
        Some((&node.id, node.decl.outputs[port].name, before))
    }

    /// The inputs (by index) node `n` reads something else on than node `m` of `old`, the same
    /// one, does on its input of that name.
    fn rewired(&self, n: usize, old: &Program, m: usize) -> Vec<usize> {
        let (new, was) = (&self.plan.nodes[n], &old.plan.nodes[m]);
        let other = |&k: &usize| {
            let named = |p: &Port| p.name == new.decl.inputs[k].name;
            let Some(i) = was.decl.inputs.iter().position(named) else { return false };
            new.bound[k].and_then(|s| self.wired(s)) != was.bound[i].and_then(|s| old.wired(s))
        };
        (0..new.bound.len()).filter(other).collect()
    }

    /// The nodes whose value, over the edge a node reads it by (late ones too), node `n` is
    /// made of.
    fn sources_of(&self, n: usize) -> impl Iterator<Item = usize> + '_ {
        let bound = self.plan.nodes[n].bound.iter().flatten();
        bound.filter_map(|&s| Some(self.plan.writer.get(&self.plan.late_source(s))?.0))
    }

    /// The nodes made of one of `seeds`, directly or through others, over late edges too, past
    /// gates and through other sections, and in the state a node is made again with; a seed only
    /// where it is itself so.
    pub(super) fn made_of(&self, seeds: &[usize]) -> HashSet<usize> {
        let mut readers: HashMap<usize, Vec<usize>> = HashMap::new();
        for n in 0..self.plan.nodes.len() {
            self.sources_of(n).for_each(|w| readers.entry(w).or_default().push(n));
        }
        // What a shadow is of, itself made of what its original is.
        let shadows = self.plan.shadow.iter().map(|(&shadow, &of)| (shadow, of));
        let past = self.over_gates.iter().flat_map(|c| c.shadows.iter().copied().zip(c.closure.iter().copied()));
        // What this section gives comes back through others at an arriving node.
        for (shadow, of) in shadows.chain(past).chain(self.known.back().map(|(of, n)| (n, of))) {
            readers.entry(of).or_default().push(shadow);
        }
        let mut found = HashSet::new();
        let mut todo = seeds.to_vec();
        while let Some(n) = todo.pop() {
            for &r in readers.get(&n).into_iter().flatten() {
                if found.insert(r) {
                    todo.push(r);
                }
            }
        }
        found
    }

    /// Whether node `n` holds a state the runs do not keep up: a function writing it is left out
    /// of them, as nothing reads what is made of it ([`super::fuse::fused_schedule`]).
    pub(super) fn idle(&self, n: usize) -> bool {
        let functions = self.plan.nodes[n].decl.functions.iter().enumerate();
        functions.filter(|(_, f)| f.writes_state()).any(|(f, _)| !self.schedule.contains(&(n, f)))
    }

    /// Node `n` as a far machine's run, where it is one.
    pub(super) fn far_run(&self, n: usize) -> Option<&crate::far::Running> {
        self.dynamic[n].as_any().downcast_ref()
    }

    /// Of `nodes`, this program's nodes' ones in `old`: the nodes of another component now or
    /// reading something else, and with them those without other features. A far machine's run is
    /// one made otherwise where a node there is. An arriving node never is: what it stands for is
    /// made in another section, and its values say themselves what they are ([`super::since`]).
    pub(super) fn changed(&self, old: &Program, nodes: &[Option<usize>]) -> [Vec<(usize, usize)>; 2] {
        let both = || nodes.iter().enumerate().filter_map(|(n, m)| Some((n, (*m)?))).filter(|&(n, _)| !self.known.arrives(n));
        let (new, was) = (&self.plan.nodes, &old.plan.nodes);
        let other = |n: usize, m: usize| new[n].component != was[m].component || !self.rewired(n, old, m).is_empty();
        let there = |n: usize, m: usize| self.far_run(n).zip(old.far_run(m)).is_some_and(|(a, b)| a.made_otherwise(b));
        let others: Vec<(usize, usize)> = both().filter(|&(n, m)| other(n, m)).collect();
        let without = |n: usize, m: usize| new[n].knobs.without != was[m].knobs.without || there(n, m);
        let changed = both().filter(|&(n, m)| without(n, m) || others.contains(&(n, m))).collect();
        [others, changed]
    }

    /// The far machines' runs among its nodes.
    pub(super) fn far_runs(&self) -> impl Iterator<Item = &crate::far::Running> {
        (0..self.plan.nodes.len()).filter_map(|n| self.far_run(n))
    }

    /// Of this program taking over from `old`, `nodes` its nodes' ones there: the nodes made
    /// otherwise themselves (of another component, without other features, of those they declare, or
    /// reading something else), and those starting over with them: made of one of those, in either
    /// program, or made otherwise in more than their features, or holding a state `old` did not
    /// keep up and this does ([`Program::idle`]). A node only one of the two has is no
    /// such: observing an edge may bring input nodes, and a node reading what a feature brings
    /// declares it. Then every node of either kind, gates too.
    fn otherwise(&self, old: &Program, nodes: &[Option<usize>]) -> (Vec<usize>, Vec<usize>, HashSet<usize>) {
        let both = || nodes.iter().enumerate().filter_map(|(n, m)| Some((n, (*m)?)));
        let (new, was) = (&self.plan.nodes, &old.plan.nodes);
        let [others, changed] = self.changed(old, nodes);
        let bound = |node: &PlanNode| -> Vec<bool> { node.bound.iter().map(Option::is_some).collect() };
        let rebound = |n: usize, m: usize| changed.contains(&(n, m)) && bound(&new[n]) != bound(&was[m]);
        // With the input nodes a caller on another machine says are.
        let given = |nodes: &[PlanNode]| -> Vec<usize> {
            (0..nodes.len()).filter(|&n| old.caller.otherwise.contains(&nodes[n].id)).collect()
        };
        let of = self.made_of(&changed.iter().map(|c| c.0).chain(given(new)).collect::<Vec<_>>());
        let of_old = old.made_of(&changed.iter().map(|c| c.1).chain(given(was)).collect::<Vec<_>>());
        let all = both().filter(|c| of.contains(&c.0) || of_old.contains(&c.1) || changed.contains(c)).map(|c| c.0).collect();
        // A state the runs did not keep up, nothing reading it, is as it was left: read again, it
        // starts over as one made anew, given what is held now.
        let left = |n: usize, m: usize| old.idle(m) && !self.idle(n);
        let fresh = both().filter(|&(n, m)| of.contains(&n) || of_old.contains(&m) || rebound(n, m) || others.contains(&(n, m)) || left(n, m));
        // Never one the caller has a hand on, as a gate: its state is its link.
        let fresh = fresh.map(|(n, _)| n).filter(|n| !self.hands_on.contains(n)).collect();
        (changed.into_iter().map(|c| c.0).collect(), fresh, all)
    }

    /// Per node and per slot of this program, the same one of `old` (a program compiled beside it,
    /// on its engines and any more), where it has one: nodes by id
    /// (the k-th of an id the k-th), an output's slot by its node and port, a late slot or a
    /// copy by the slot it carries: the one the same input read, else, for a reader `old` had
    /// not, the first carrying it (so several may have the same one). A slot whose value holds
    /// other parts than before has none; nor has one of a node made otherwise; those
    /// of a node starting over ([`Program::otherwise`]) are emptied as it takes over. A node
    /// starting over whose state is declared has no node, nor has one of another component now, nor
    /// one the structure gives other knobs (as one whose knob is set: its state alone starts over).
    /// Refused where engines are missing, a node of both with a state has other outputs, or one to
    /// be made anew ([`Mapping`]) keeps its state where it cannot be copied from.
    pub(super) fn mapping(&self, old: &Program) -> Result<Mapping, String> {
        // Compiled on the engines of `old`, it may have opened more, after them.
        let same = |(a, b): (&Engine, &Engine)| (a.api, a.device) == (b.api, b.device);
        if old.engines.len() > self.engines.len() || !old.engines.iter().zip(&self.engines).all(same) {
            return Err("compiled anew, it has other engines than before".into());
        }
        let mut seen: HashMap<&str, usize> = HashMap::new();
        let mut by_id: HashMap<(&str, usize), usize> = HashMap::new();
        for (m, node) in old.plan.nodes.iter().enumerate() {
            let k = seen.entry(&node.id).or_default();
            by_id.insert((&node.id, *k), m);
            *k += 1;
        }
        seen.clear();
        let mut nodes = vec![None; self.plan.nodes.len()];
        let mut slots = vec![None; self.slots.len()];
        // Per slot an input reads, the one the same input of the running program reads.
        let mut read_as: HashMap<usize, usize> = HashMap::new();
        for (n, node) in self.plan.nodes.iter().enumerate() {
            let k = seen.entry(&node.id).or_default();
            let m = by_id.get(&(node.id.as_str(), *k)).copied();
            *k += 1;
            let Some(m) = m else { continue };
            // Its ports by their names: one made otherwise may have others, as a far machine's run
            // whose values are no longer the same; one with a state has nothing to go on with.
            let was = &old.plan.nodes[m];
            let same = |a: &[Port], b: &[Port]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.name == b.name);
            if was.component == node.component && !same(&was.decl.outputs, &node.decl.outputs) && stateful(&node.decl) {
                return Err(format!("compiled anew, node `{}` has other outputs than before", node.id));
            }
            nodes[n] = Some(m);
            let named = |ports: &[Port], name: &str| ports.iter().position(|p| p.name == name);
            for (port, &s) in node.decl.outputs.iter().zip(&node.slots) {
                slots[s] = named(&was.decl.outputs, port.name).map(|p| was.slots[p]);
            }
            for (port, &s) in node.decl.inputs.iter().zip(&node.bound) {
                let read = named(&was.decl.inputs, port.name).and_then(|p| was.bound[p]);
                read_as.extend(s.zip(read));
            }
        }
        let (changed, fresh, all) = self.otherwise(old, &nodes);
        let runs = (0..nodes.len()).filter(|&n| nodes[n].is_some() && self.far_run(n).is_some());
        let made_otherwise = |s: usize| self.plan.writer.get(&self.plan.late_source(s)).is_some_and(|w| all.contains(&w.0));
        let crossing = runs.map(|n| {
            let rewired = nodes[n].map_or(vec![], |m| self.rewired(n, old, m));
            let bound = self.plan.nodes[n].bound.iter().enumerate();
            (n, bound.filter(|(k, s)| s.is_some_and(made_otherwise) || rewired.contains(k)).map(|(k, _)| k).collect())
        });
        let crossing = crossing.collect();
        for &n in changed.iter().filter(|n| !fresh.contains(n)) {
            // Open functions of a node keeping its state go on over it.
            let of = self.plan.nodes[n].slots.iter();
            of.filter(|&&s| self.plan.ports[s].stored.is_some()).for_each(|&s| slots[s] = None);
        }
        for n in 0..nodes.len() {
            let Some(m) = nodes[n] else { continue };
            let (node, was) = (&self.plan.nodes[n], &old.plan.nodes[m]);
            let over = fresh.contains(&n) && stateful(&node.decl);
            // A node made again takes its knobs with its original's state.
            let given_others = || node.knobs.values != was.knobs.values && self.made_again_for(n).is_none();
            if over || node.component != was.component || given_others() {
                nodes[n] = None;
            }
        }
        // Late slots and copies, by what they carry (late ones carrying late ones in turn). Those
        // of one source may differ, one reader's grid fitted: each is its own reader's.
        let carried = [(&self.plan.late, &old.plan.late), (&self.plan.copies, &old.plan.copies)];
        let carried = carried.map(|(new, old)| {
            let mut first: HashMap<usize, usize> = HashMap::new();
            for (&ol, &of) in old {
                first.entry(of).and_modify(|l| *l = ol.min(*l)).or_insert(ol);
            }
            (new, old, first)
        });
        loop {
            let mut more = false;
            for (new, old, first) in &carried {
                for (&l, &from) in *new {
                    let Some(o) = slots[from].filter(|_| slots[l].is_none()) else { continue };
                    let same = read_as.get(&l).filter(|&ol| old.get(ol) == Some(&o));
                    if let Some(&ol) = same.or(first.get(&o)) {
                        slots[l] = Some(ol);
                        more = true;
                    }
                }
            }
            if !more {
                break;
            }
        }
        for (s, o) in slots.iter_mut().enumerate() {
            *o = o.filter(|&o| carries_alike(&self.plan.ports[s], &old.plan.ports[o]));
        }
        let mut anew = vec![];
        for (n, m) in nodes.iter().enumerate() {
            let Some(m) = *m else { continue };
            let node = &self.plan.nodes[n];
            // Its state on another engine than before crosses as words too; a far machine's run
            // holds what it asks of it now.
            let alike = made_alike(node, &old.plan.nodes[m]) && self.states[n].owner == old.states[m].owner;
            if alike && self.far_run(n).is_none() {
                continue;
            }
            anew.push(n);
            // A node made again is given its words as they cross.
            if stateful(&node.decl) && !self.plan.shadow.contains_key(&n) && !old.dynamic[m].takes_words() {
                return Err(format!(
                    "`{}` would be made anew, its values holding other parts, its code another or run elsewhere, but it has a state and its node object takes no words",
                    node.id
                ));
            }
        }
        Ok(Mapping { nodes, slots, anew, fresh, otherwise: all.into_iter().collect(), crossing, held: old.input_elements() })
    }

    /// Makes ready to take over what runs in `old` by `map` ([`Program::mapping`]), which goes on
    /// unchanged: everything of it that can fail. A node of [`Mapping::anew`] is made anew and
    /// given its state; code is built with the knobs its state was made with; last, a far
    /// machine is told what is asked of it now. Refused where that fails, a crash in it too (a
    /// far machine told already is told by the next run of `old` what that asks).
    pub(super) fn make_ready(&mut self, old: &mut Program, map: &Mapping) -> Result<(), String> {
        let made = catch_unwind(AssertUnwindSafe(|| self.make_anew_with_state(old, map)));
        made.unwrap_or_else(|panic| {
            let node = old.inside.take().map(|m| &old.plan.nodes[m].id).or_else(|| Some(&self.plan.nodes[self.inside?].id));
            let what = node.map_or("taking over what runs".into(), |id| format!("making `{id}` anew with its state"));
            Err(format!("{what} panicked: {}", panic_text(&*panic)))
        })
    }

    /// [`Program::make_ready`], a crash not contained.
    fn make_anew_with_state(&mut self, old: &mut Program, map: &Mapping) -> Result<(), String> {
        let mut words: Vec<(usize, Vec<Vec<u32>>)> = vec![];
        for &n in map.anew.iter().filter(|&&n| stateful(&self.plan.nodes[n].decl)) {
            let m = map.nodes[n].expect("a node of both");
            if old.dynamic[m].takes_words() {
                words.push((n, old.state_words(m)?));
            }
        }
        // Nodes made again whose state was made with other knobs than now set keep them, as
        // their objects do, until given state made with these.
        let of = |p: &Plan, n: usize| -> Vec<f64> { p.nodes[n].knobs.values.iter().map(|(_, v)| *v).collect() };
        let shadows = map.nodes.iter().enumerate().filter(|(n, _)| self.plan.shadow.contains_key(n));
        let had: Vec<(usize, Vec<f64>)> = shadows
            .filter_map(|(n, m)| Some((n, of(&old.plan, (*m)?))))
            .filter(|(n, knobs)| *knobs != of(&self.plan, *n))
            .collect();
        if !had.is_empty() {
            self.rebuild(&had).map_err(|e| format!("with the knobs it ran with: {e}"))?;
        }
        for (n, _) in had.iter().filter(|(n, _)| map.anew.contains(n)) {
            let node = &self.plan.nodes[*n];
            self.dynamic[*n] = (node.decl.new)(&node.knobs);
        }
        for (n, w) in words {
            self.with_node(n, |d| d.take_words(w));
        }
        let runs = || map.crossing.iter().filter_map(|(n, otherwise)| Some((*n, self.far_run(*n)?, otherwise)));
        for (n, run, _) in runs() {
            map.nodes[n].and_then(|m| old.far_run(m)).map_or(Ok(()), |was| run.goes_on_from(was))?;
        }
        runs().try_for_each(|(_, run, otherwise)| run.tell(otherwise))
    }

    /// Takes over what runs in `old` by `map`, made ready ([`Program::make_ready`]): node
    /// objects, state copies, slots (late values among them), the words nodes made again were
    /// given, producers, what the caller set and asked for, what was counted, failure. A node or
    /// slot `old` has not starts as compiled; so does a slot whose value holds other parts than
    /// before, and an input node whose value was set whole of fewer parts than it now holds: no value
    /// of those parts is there; one set of all of them, or of more, stays set. A value set at an input node this has not is kept for a program that has it,
    /// and set at one `old` had not. What is made otherwise is made since `switch`
    /// ([`super::since`]).
    pub(super) fn take_over(&mut self, old: &mut Program, map: &Mapping, switch: u64) {
        self.knows_as(old, &map.otherwise, switch);
        let mut dynamic: Vec<Option<Box<dyn DynNode>>> = std::mem::take(&mut old.dynamic).into_iter().map(Some).collect();
        let mut states: Vec<Option<NodeState>> = std::mem::take(&mut old.states).into_iter().map(Some).collect();
        let back: HashMap<usize, usize> = map.nodes.iter().enumerate().filter_map(|(n, m)| Some(((*m)?, n))).collect();
        for (n, m) in map.nodes.iter().enumerate() {
            let Some(m) = *m else { continue };
            let anew = map.anew.contains(&n) || self.given_other_knobs(n, dynamic[m].as_deref());
            if let Some(mut d) = dynamic[m].take().filter(|_| !anew) {
                crate::asynchronous::arrive_as(&mut *d, &*self.dynamic[n]);
                self.dynamic[n] = d;
            }
            if let Some(st) = states[m].take().filter(|st| st.owner == self.states[n].owner) {
                self.states[n] = st;
            }
            if anew && self.states[n].owner.is_none() && !self.plan.shadow.contains_key(&n) {
                // Copied from the new object's words, which count their versions anew.
                self.states[n].copies.clear();
            }
        }
        // Per slot of `old`, the first here taking it over; another (a late slot or a copy, both
        // stored) takes the same value from that one. The run before's slots and the memory read
        // back into are only memory by now: those start empty.
        let mut slot_back: HashMap<usize, usize> = HashMap::new();
        for (s, o) in map.slots.iter().enumerate() {
            let Some(o) = *o else { continue };
            if let Some(&first) = slot_back.get(&o) {
                self.copy_slot(first, s);
                continue;
            }
            slot_back.insert(o, s);
            self.slots[s] = std::mem::take(&mut old.slots[o]);
            self.last[s] = std::mem::take(&mut old.last[o]);
            self.scratch[s] = std::mem::take(&mut old.scratch[o]);
        }
        // Of nodes' outputs alone, each taken over by one slot.
        let slot = |o: &usize| slot_back.get(o).copied();
        self.emit_room = old.emit_room.iter().filter_map(|((o, k), &r)| Some(((slot(o)?, *k), r))).collect();
        self.empty_now = old.empty_now.iter().filter_map(slot).collect();
        // Open functions `old` had not, or holding other parts than before: called late, the empty
        // value.
        let outputs = self.plan.nodes.iter().flat_map(|n| &n.slots);
        self.empty_now.extend(outputs.filter(|&&s| self.plan.ports[s].stored.is_none() && map.slots[s].is_none()));
        self.given = std::mem::take(&mut old.given).into_iter().filter_map(|(m, w)| Some((*back.get(&m)?, w))).collect();
        self.given_knobs = std::mem::take(&mut old.given_knobs).into_iter().filter_map(|(m, k)| Some((*back.get(&m)?, k))).collect();
        self.kept_nodes = old.kept_nodes.iter().filter_map(|m| back.get(m).copied()).collect();
        self.producers = std::mem::take(&mut old.producers);
        self.failed = old.failed.take();
        let own = std::mem::replace(&mut self.counted, std::mem::take(&mut old.counted));
        self.counted.build_costs.extend(own.build_costs);
        self.caller = std::mem::take(&mut old.caller);
        self.empty_values(&map.fresh);
        self.caller.switched |= !map.fresh.is_empty();
        // What fills the state starting over, or of a node `old` had not, is given again.
        let begins = |&n: &usize| map.fresh.contains(&n) || map.nodes[n].is_none() && self.made_again_for(n).is_none();
        let filling = self.inputs_read(&(0..map.nodes.len()).filter(begins).collect::<Vec<_>>());
        filling.into_iter().for_each(|i| self.restart(i));
        let known = |n: &String| self.outputs.iter().any(|o| o.0 == *n);
        self.caller.wanted.iter_mut().for_each(|w| w.retain(known));
        self.caller.formats.retain(|n, _| known(n));
        for set in std::mem::take(&mut self.caller.inputs) {
            let was = map.held.iter().find(|(n, _)| *n == set.name).map(|(_, e)| e);
            let now = self.input_element(&set.name).ok();
            if now.is_none() || now == was {
                // Held as it was; or for a program that has the input node again.
                self.caller.inputs.push(set);
            } else if was.is_none() || set.words.as_ref().is_none_or(|(e, _)| !self.takes_changes(e)) {
                // New here, or holding other parts now: fields are set over the value the text
                // gives; a value set whole is given again where it holds the parts now held,
                // changes not (what they changed goes on).
                let _ = self.set_input_again(&set);
            }
        }
    }

    /// Whether a value of `element` is changes, joined with those before ([`Port::changes`]).
    fn takes_changes(&self, element: &InputElement) -> bool {
        crate::input::stored_type(&self.lib, &element.ty).is_ok_and(|p| p.changes.is_some())
    }

    /// Whether node `n` is an input node making of its values something else, by its knobs, than
    /// `was`, the object of the same one.
    fn given_other_knobs(&self, n: usize, was: Option<&dyn DynNode>) -> bool {
        let knobs = |d: &dyn DynNode| {
            let giver = d.as_any().downcast_ref::<crate::input::Giver>()?;
            Some(giver.knobs.iter().map(|k| k.1).collect::<Vec<_>>())
        };
        was.is_some_and(|was| knobs(was) != knobs(&*self.dynamic[n]))
    }

    /// A producer's program compiled anew from its part `structure` (nodes of the same names),
    /// checked on its engines ([`Program::checked`]) and made by `make`, made
    /// ready to take over what runs here ([`Program::become_anew`]), which goes on unchanged;
    /// refused where it cannot.
    pub(crate) fn anew(
        &mut self,
        structure: &BuiltStructure,
        lib: &Library,
        given: super::program::Around,
        make: super::program::Make,
    ) -> Result<(Program, Mapping), Vec<Invalid>> {
        let mut program = make(structure, lib, given)?;
        let refused = |e| vec![invalid("the producer's program", e)];
        let map = program.mapping(self).map_err(refused)?;
        program.make_ready(self, &map).map_err(refused)?;
        Ok((program, map))
    }

    /// Becomes the program `made` ([`Program::anew`]), which takes over what runs.
    pub(crate) fn become_anew(&mut self, (mut program, map): (Program, Mapping), switch: u64) {
        program.take_over(self, &map, switch);
        *self = program;
    }

    /// As a far machine's program ([`crate::far`]): compiled anew from `structure`, the same nodes
    /// told other things of the values crossing, taking over what runs as
    /// [`Program::observe`] does; what is made of the input nodes `otherwise`, whose values are
    /// made otherwise from now on, starts over. Refused, nothing changed, where it cannot.
    pub(crate) fn told_anew(&mut self, structure: &BuiltStructure, otherwise: Vec<String>) -> Result<(), String> {
        self.caller.otherwise = otherwise;
        let made = self.take_now(structure);
        self.caller.otherwise.clear();
        made
    }

    /// Observes edge `edge` of the structure (its index) under `name`, or, given
    /// `None`, observes it no longer: its structure so changed is taken over as one handed is
    /// ([`super::handed`]), at once. The program is compiled anew where that changes what it
    /// stores (a fused value is then also written for the observer), on the same engines, and
    /// takes over what runs (node objects and their state, slots, late values, producers,
    /// knobs set, input values; a producer reading the edge compiled anew between two of its runs and
    /// taking over its own), so runs go on as before. Where it changes the parts an edge's
    /// value holds ([`crate::parts`]: an observed edge holds all its type states), the nodes
    /// at it are made anew with their state, and a value held there with the parts before is
    /// none any more: a late edge's is made empty for a run, those waiting on an asynchronous
    /// edge are dropped, and an input node whose value was set whole has the one the structure's
    /// text gives until it is set again ([`Program::input_element`] tells what it now holds).
    /// The outputs asked for stay so ([`Program::want_outputs`], [`Program::give_as`]):
    /// where some are named, what is observed is given once `name` is among them. The features
    /// switched stay so, a switch waiting for its combination made with it.
    /// Refused, nothing changed, where the structure has no such edge, the observation cannot be
    /// (as in the structure's text), a node to be made anew takes its state from no words, or
    /// making it anew fails (in the caller's part or in any producer).
    pub fn observe(&mut self, edge: usize, name: Option<&str>) -> Result<(), String> {
        let Source::BuiltStructure(structure) = &self.source else {
            return Err("a producer's program is observed through the program holding the run".into());
        };
        let mut structure = structure.clone();
        let e = structure.edges.get_mut(edge).ok_or_else(|| format!("no edge {edge}"))?;
        e.observe = name.map(str::to_string);
        self.take_now(&structure)
    }
}
