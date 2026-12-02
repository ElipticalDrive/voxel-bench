//! The nodes made again as their originals ended the frame before, for late edges carrying
//! open functions.

use std::collections::{HashMap, HashSet};

use crate::{Library, backend::Plan, model::{Access, Read}};
use super::{
    Call, NodeState,
    bind::output_of,
    failure::{Invalid, invalid},
    nodes::{Making, open_functions},
    rounds::Rounds,
    system::empty_for,
};

/// What an input bound by a late edge is bound to until it has its own slot or node.
pub(super) const LATE: usize = usize::MAX;

/// Why a late or asynchronous edge cannot carry what output `out` gives (open functions if
/// `open`): it holds the empty value of its type in a frame with no value, so an open type
/// states one, and any other has a stored form to make it from and to keep it in.
pub(crate) fn carried_late(lib: &Library, out: &crate::Port, open: bool) -> Option<String> {
    match (open, out.empty.is_some(), out.stored.is_some()) {
        (true, false, _) => Some(format!(
            "{}, open functions whose type states no empty value (what a late or asynchronous edge holds in a frame with no value)",
            crate::input::type_name(lib, out)
        )),
        (false, _, false) => Some(format!(
            "{}, which has neither an empty value nor a stored form (one of which a late or asynchronous edge needs)",
            crate::input::type_name(lib, out)
        )),
        _ => None,
    }
}

/// The (shadow, engine) of `shadow_engines` whose state must be copied at a frame's start: its
/// original's state lives on that engine (so its writers write it in place) and one of them
/// runs before a function whose code calls the shadow, or in the same rounds, or another shadow
/// takes its words at the next frame's start. Code calling it is followed through open functions
/// and through reads a writer may be fused into.
pub(super) fn shadow_copies(
    plan: &Plan,
    schedule: &[Call],
    rounds: &[Rounds],
    states: &[NodeState],
    shadow_engines: &HashMap<usize, HashSet<usize>>,
) -> HashSet<(usize, usize)> {
    let nodes = &plan.nodes;
    // The nodes whose code function (n, f) may hold.
    let reached = |n: usize, f: usize| {
        let (mut seen, mut todo) = (HashSet::from([(n, f)]), vec![(n, f)]);
        while let Some((m, g)) = todo.pop() {
            for r in &nodes[m].decl.functions[g].reads {
                let Read::Input { input, how } = *r else { continue };
                let Some(slot) = nodes[m].bound[input] else { continue };
                let Some(&(p, h)) = plan.writer.get(&slot).filter(|_| !plan.late.contains_key(&slot)) else { continue };
                let w = &nodes[p].decl.functions[h];
                let compiled_in = how == Access::Calls || (how == Access::AtOwn && w.pure);
                if compiled_in && seen.insert((p, h)) {
                    todo.push((p, h));
                }
            }
        }
        seen.into_iter().map(|c| c.0).collect::<HashSet<usize>>()
    };
    let in_rounds = |c: Call| rounds.iter().position(|r| r.body.contains(&c));
    let mut copy = HashSet::new();
    for (&s, engines) in shadow_engines {
        let o = plan.shadow[&s];
        for &e in engines {
            if states[o].owner != Some(e) {
                continue;
            }
            let callers: Vec<usize> = (0..schedule.len()).filter(|&i| reached(schedule[i].0, schedule[i].1).contains(&s)).collect();
            let writes = (0..schedule.len()).filter(|&i| {
                let (n, f) = schedule[i];
                n == o && nodes[n].decl.functions[f].writes_state()
            });
            let before = writes.into_iter().any(|w| {
                callers.iter().any(|&c| w < c || (in_rounds(schedule[w]).is_some() && in_rounds(schedule[w]) == in_rounds(schedule[c])))
            });
            if before {
                copy.insert((s, e));
            }
        }
    }
    // A shadow of a shadow takes that one's words of the frame before, at the next frame's
    // start: that one must hold a copy of its own where its words are those of a node writing
    // its state in place, which has overwritten them by then (along a chain, the first made).
    for (&s, engines) in shadow_engines {
        let mut x = plan.shadow[&s];
        if x == s || plan.shadow.get(&x).is_none_or(|&o| o == x) {
            continue;
        }
        // Down the chain to the shadow of a node that is none. One made again for what crossed
        // or arrived writes no state: it is given new words, the old ones staying as they were.
        let base = loop {
            let o = plan.shadow[&x];
            match plan.shadow.get(&o) {
                Some(&y) if y != o => x = o,
                Some(_) => break None,
                None => break Some(o),
            }
        };
        for &e in engines {
            if base.is_some_and(|o| states[o].owner == Some(e)) {
                copy.insert((x, e));
            }
        }
    }
    copy
}

/// The id of the node made again as node `id` ended the frame before ([`Late::make_one`]).
pub(crate) fn late_id(id: &str) -> String {
    format!("{id} as the frame before ended")
}

/// What an input bound late carries as it stood at the end of the frame before: an output's
/// slot, or what another input bound late (node, input) held then.
#[derive(Clone, Copy)]
pub(super) enum LateOf {
    Slot(usize),
    Input(usize, usize),
}

/// The late edges of a program being compiled.
#[derive(Default)]
pub(super) struct Late {
    /// Those carrying a stored value: the input (node, input) and what it carries.
    pub(super) stored: Vec<((usize, usize), LateOf)>,
    /// Those carrying open functions: the input, and the source (node, output).
    pub(super) open: Vec<((usize, usize), (usize, usize))>,
    /// Per edge of `open`, whether its nodes are made.
    pub(super) done: Vec<bool>,
    /// Per node, the one made as it ended the frame before ([`Late::make_one`]).
    pub(super) of: HashMap<usize, usize>,
}

/// The inputs the open functions of node `n` call.
pub(super) fn called_inputs(m: &Making, n: usize) -> Vec<usize> {
    let decl = &m.nodes[n].decl;
    open_functions(decl)
        .into_iter()
        .flat_map(|f| &decl.functions[f].reads)
        .filter_map(|r| match *r {
            Read::Input { input, how: Access::Calls } => Some(input),
            _ => None,
        })
        .collect()
}

impl Late {
    /// The edges carrying open functions whose nodes are not made.
    pub(super) fn rest(&self) -> Vec<usize> {
        (0..self.open.len()).filter(|&l| !self.done[l]).collect()
    }

    /// Makes the nodes of the edges `which` (indices into `open`) as [`Late::make_one`] does,
    /// each once the open functions of its source, at any depth, call none through a late edge
    /// not made yet: that one is made first, so the nodes made as the source ended the frame
    /// before call the nodes made as that edge's source's did (functions two frames old, and
    /// so on along a chain of late edges). Late edges calling each other in a cycle would need
    /// as many frames as have run, and are refused by [`Late::make_one`].
    pub(super) fn make(&mut self, m: &mut Making, which: &[usize]) -> Result<(), Vec<Invalid>> {
        let mut errors = vec![];
        let mut stack: Vec<usize> = which.iter().rev().copied().collect();
        while let Some(&l) = stack.last() {
            if self.done[l] {
                stack.pop();
                continue;
            }
            match self.waits(m, self.open[l].1.0) {
                Some(j) if !stack.contains(&j) => stack.push(j),
                // In a cycle: made as far as it can be, the call through the cycle refused.
                _ => {
                    self.done[l] = true;
                    stack.pop();
                    if let Err(e) = self.make_one(m, l) {
                        errors.extend(e);
                    }
                }
            }
        }
        if errors.is_empty() { Ok(()) } else { Err(errors) }
    }

    /// A late edge not made yet that the open functions of node `o`, at any depth, call through.
    fn waits(&self, m: &Making, o: usize) -> Option<usize> {
        let mut waits = None;
        let (mut seen, mut todo) = (HashSet::from([o]), vec![o]);
        while let Some(n) = todo.pop() {
            for input in called_inputs(m, n) {
                match m.nodes[n].bound[input] {
                    None => {}
                    Some(LATE) => {
                        if let Some(j) = self.open.iter().position(|x| x.0 == (n, input)).filter(|&j| !self.done[j]) {
                            waits.get_or_insert(j);
                        }
                    }
                    Some(slot) => {
                        if let Some((p, _)) = output_of(&m.nodes, slot)
                            && seen.insert(p)
                        {
                            todo.push(p);
                        }
                    }
                }
            }
        }
        waits
    }

    /// Binds the input of late edge `open[l]` to the output of a node the system makes as its
    /// source's state as it ended the frame before (`Plan::shadow`): the same component, its
    /// open functions only. Every node those functions call, at any depth, gets one too, called
    /// by it in its original's place; a stored value they read is read late (`stored`): as it
    /// stood at the end of the frame before, so one read late itself is given as it was two
    /// frames before. Records each shadow by its original in `of` (made once, however many late
    /// edges reach it), and per slot so bound the node of its type's empty value, the value in
    /// the first frame ([`Making::empty`]).
    fn make_one(&mut self, m: &mut Making, l: usize) -> Result<(), Vec<Invalid>> {
        let ((n, i), (source, port)) = self.open[l];
        let mut errors = vec![];
        let mut todo = vec![source];
        let mut made = vec![];
        while let Some(o) = todo.pop() {
            if self.of.contains_key(&o) {
                continue;
            }
            made.push(o);
            let original = &m.nodes[o];
            for input in called_inputs(m, o) {
                match original.bound[input] {
                    // Made first unless the late edges call each other in a cycle.
                    Some(LATE) => {
                        let at = format!("{}.{}", original.id, original.decl.inputs[input].name);
                        errors.push(invalid(&at, format!(
                            "a self-reference: the late edge into {at} carries open functions that call (through late edges) the open functions of {}, each call around the cycle asking for a frame further back, without end",
                            original.id
                        )));
                    }
                    Some(slot) => todo.extend(output_of(&m.nodes, slot).map(|(p, _)| p)),
                    None => {}
                }
            }
            let mut decl = original.decl.clone();
            decl.functions = open_functions(&decl).into_iter().map(|f| decl.functions[f].clone()).collect();
            let (id, knobs, object) = (late_id(&original.id), original.knobs.clone(), (decl.new)(&original.knobs));
            let s = m.add(id, decl, knobs, object, m.exec[o].clone());
            self.of.insert(o, s);
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        for &o in &made {
            self.bind_shadow(m, o);
        }
        // An output that may hold its type's empty value may hold it as the frame before ended.
        for &o in &made {
            for p in 0..m.nodes[o].slots.len() {
                if m.empty.contains_key(&m.nodes[o].slots[p]) {
                    let (slot, out) = (m.nodes[self.of[&o]].slots[p], m.nodes[o].decl.outputs[p].clone());
                    empty_for(m, slot, &out, o);
                }
            }
        }
        let slot = m.nodes[self.of[&source]].slots[port];
        m.nodes[n].bound[i] = Some(slot);
        let out = m.nodes[source].decl.outputs[port].clone();
        empty_for(m, slot, &out, source);
        Ok(())
    }

    /// Binds the inputs of node `o`'s shadow: those it calls to the shadows of what they call,
    /// those it reads stored late.
    fn bind_shadow(&mut self, m: &mut Making, o: usize) {
        let s = self.of[&o];
        let reads: Vec<Read> = m.nodes[s].decl.functions.iter().flat_map(|f| f.reads.clone()).collect();
        for r in reads {
            let Read::Input { input, how } = r else { continue };
            let Some(slot) = m.nodes[o].bound[input] else { continue };
            if how == Access::Calls {
                let (p, port) = output_of(&m.nodes, slot).expect("an output's slot");
                m.nodes[s].bound[input] = Some(m.nodes[self.of[&p]].slots[port]);
            } else if m.nodes[s].bound[input].is_none() {
                let of = if slot == LATE { LateOf::Input(o, input) } else { LateOf::Slot(slot) };
                self.stored.push(((s, input), of));
                m.nodes[s].bound[input] = Some(LATE);
            }
        }
    }
}
