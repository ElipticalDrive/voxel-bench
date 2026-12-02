//! The nodes made again as their originals ended the frame before, for late edges carrying
//! open functions.

use std::collections::{HashMap, HashSet};

use crate::{DynNode, Library, backend::Plan, model::{Access, Domain, Read}};
use super::{
    Call, Node, NodeState,
    bind::output_of,
    failure::{Invalid, invalid},
    rounds::Rounds,
    system::empty_for,
};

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

/// The id of the node made again as node `id` ended the frame before ([`shadows`]).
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

/// Makes the nodes of the late edges `which` (indices into `all`, `done` marking those made)
/// as [`shadows`] does, each once the open functions of its source, at any depth, call none
/// through a late edge not made yet: that one is made first, so the nodes made as the source
/// ended the frame before call the nodes made as that edge's source's did (functions two
/// frames old, and so on along a chain of late edges). Late edges calling each other in a
/// cycle would need as many frames as have run, and are refused by [`shadows`].
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn shadows_in_order(
    nodes: &mut Vec<Node>,
    exec: &mut Vec<Vec<usize>>,
    dynamic: &mut Vec<Box<dyn DynNode>>,
    slot_count: &mut usize,
    late_stored: &mut Vec<((usize, usize), LateOf)>,
    (all, done, which): (&[((usize, usize), (usize, usize))], &mut [bool], &[usize]),
    lib: &Library,
    of: &mut HashMap<usize, usize>,
    empty: &mut HashMap<usize, usize>,
) -> Result<(), Vec<Invalid>> {
    let mut errors = vec![];
    let mut stack: Vec<usize> = which.iter().rev().copied().collect();
    while let Some(&l) = stack.last() {
        if done[l] {
            stack.pop();
            continue;
        }
        // A late edge not made yet that the source's open functions call through.
        let mut waits = None;
        let (mut seen, mut todo) = (HashSet::from([all[l].1.0]), vec![all[l].1.0]);
        while let Some(m) = todo.pop() {
            for f in nodes[m].decl.functions.iter().filter(|f| f.domain == Domain::Open) {
                for r in &f.reads {
                    let Read::Input { input, how: Access::Calls } = *r else { continue };
                    match nodes[m].bound[input] {
                        None => {}
                        Some(usize::MAX) => {
                            if let Some(j) = all.iter().position(|x| x.0 == (m, input)).filter(|&j| !done[j]) {
                                waits.get_or_insert(j);
                            }
                        }
                        Some(slot) => {
                            if let Some((p, _)) = output_of(nodes, slot)
                                && seen.insert(p)
                            {
                                todo.push(p);
                            }
                        }
                    }
                }
            }
        }
        match waits {
            Some(j) if !stack.contains(&j) => stack.push(j),
            // In a cycle: made as far as it can be, the call through the cycle refused.
            _ => {
                done[l] = true;
                stack.pop();
                if let Err(e) = shadows(nodes, exec, dynamic, slot_count, late_stored, &[all[l]], lib, of, empty) {
                    errors.extend(e);
                }
            }
        }
    }
    if errors.is_empty() { Ok(()) } else { Err(errors) }
}

/// Binds each input of a late edge carrying open functions (`late_open`: input, source node
/// and output) to the output of a node the system makes as its source's state as it ended the
/// frame before ([`Plan::shadow`]): the same component, its open functions only. Every node
/// those functions call, at any depth, gets one too, called by it in its original's place;
/// a stored value they read is read late (`late_stored`): as it stood at the end of the frame
/// before, so one read late itself is given as it was two frames before. Records each shadow by its original
/// in `of` (made once, however many late edges reach it), and per slot so bound the node of
/// its type's empty value, the value in the first frame, in `empty`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn shadows(
    nodes: &mut Vec<Node>,
    exec: &mut Vec<Vec<usize>>,
    dynamic: &mut Vec<Box<dyn DynNode>>,
    slot_count: &mut usize,
    late_stored: &mut Vec<((usize, usize), LateOf)>,
    late_open: &[((usize, usize), (usize, usize))],
    lib: &Library,
    of: &mut HashMap<usize, usize>,
    empty: &mut HashMap<usize, usize>,
) -> Result<(), Vec<Invalid>> {
    let mut errors = vec![];
    let mut todo: Vec<usize> = late_open.iter().map(|&(_, (o, _))| o).collect();
    let mut made = vec![];
    while let Some(o) = todo.pop() {
        if of.contains_key(&o) {
            continue;
        }
        of.insert(o, nodes.len());
        made.push(o);
        let original = &nodes[o];
        let mut decl = original.decl.clone();
        decl.functions.retain(|f| f.domain == Domain::Open);
        for f in &decl.functions {
            for r in &f.reads {
                let Read::Input { input, how } = *r else { continue };
                match original.bound[input] {
                    // Made first unless the late edges call each other in a cycle.
                    Some(usize::MAX) if how == Access::Calls => errors.push(invalid(
                        format!("{}.{}", original.id, original.decl.inputs[input].name),
                        format!(
                            "a self-reference: the late edge into {}.{} carries open functions that call (through late edges) the open functions of {}, each call around the cycle asking for a frame further back, without end",
                            original.id, original.decl.inputs[input].name, original.id
                        ),
                    )),
                    Some(slot) if how == Access::Calls && slot != usize::MAX => {
                        todo.extend(output_of(nodes, slot).map(|(p, _)| p));
                    }
                    _ => {}
                }
            }
        }
        let slots = (*slot_count..*slot_count + decl.outputs.len()).collect();
        *slot_count += decl.outputs.len();
        let shadow = Node {
            id: late_id(&original.id),
            bound: vec![None; decl.inputs.len()],
            knobs: original.knobs.clone(),
            decl,
            slots,
        };
        dynamic.push((original.decl.new)(&original.knobs));
        nodes.push(shadow);
        exec.push(exec[o].clone());
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    for &o in &made {
        let s = of[&o];
        let reads: Vec<Read> = nodes[s].decl.functions.iter().flat_map(|f| f.reads.clone()).collect();
        for r in reads {
            let Read::Input { input, how } = r else { continue };
            let Some(slot) = nodes[o].bound[input] else { continue };
            if how == Access::Calls {
                let (p, port) = output_of(nodes, slot).expect("an output's slot");
                nodes[s].bound[input] = Some(nodes[of[&p]].slots[port]);
            } else if nodes[s].bound[input].is_none() {
                let of = if slot == usize::MAX { LateOf::Input(o, input) } else { LateOf::Slot(slot) };
                late_stored.push(((s, input), of));
                nodes[s].bound[input] = Some(usize::MAX);
            }
        }
    }
    // An output that may hold its type's empty value may hold it as the frame before ended.
    for &o in &made {
        for p in 0..nodes[o].slots.len() {
            if empty.contains_key(&nodes[o].slots[p]) {
                let (slot, out) = (nodes[of[&o]].slots[p], nodes[o].decl.outputs[p].clone());
                empty_for(nodes, exec, dynamic, slot_count, empty, slot, &out, o, lib);
            }
        }
    }
    for &((n, i), (o, port)) in late_open {
        let slot = nodes[of[&o]].slots[port];
        nodes[n].bound[i] = Some(slot);
        let out = nodes[o].decl.outputs[port].clone();
        empty_for(nodes, exec, dynamic, slot_count, empty, slot, &out, o, lib);
    }
    Ok(())
}
