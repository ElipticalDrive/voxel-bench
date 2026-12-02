//! The nodes made again past the gates that open functions cross.

use std::collections::{HashMap, HashSet};

use crate::{gate, DynNode, Library, asynchronous::Arrival, model::{Access, Domain, Read}};
use super::{
    Call, Node,
    bind::output_of,
    failure::{Invalid, invalid},
    late::{LateOf, shadows_in_order},
    system::{carried_node, empty_for},
};

/// Open functions carried across a gate, as the program holds them.
#[derive(Clone)]
pub(super) struct Crossed {
    /// The gate's node.
    pub(super) gate: usize,
    /// The slot it is bound to: the open functions on the near side.
    pub(super) source: usize,
    /// The nodes they are made over on the near side, in the order their words cross.
    pub(super) closure: Vec<usize>,
    /// The nodes made again on the far side, in the same order.
    pub(super) shadows: Vec<usize>,
    /// The stored values their open functions read, each once: (node, input) on the near side,
    /// their words crossing after the nodes'.
    pub(super) values: Vec<(usize, usize)>,
    /// The nodes giving each of them on the far side ([`Carried`]), in the same order.
    pub(super) carried: Vec<usize>,
    /// The slots of the nodes they are made over that may hold their type's empty value (open
    /// functions called through a late or asynchronous edge): (near side, far side), whether
    /// each does crossing after the values.
    pub(super) empties: Vec<(usize, usize)>,
}

/// How far the walk over the nodes open functions carried across a gate are made over came.
enum Walk {
    /// Those nodes, the stored values they read (node, input) and the outputs that may hold
    /// their type's empty value (node, output).
    Ready(Vec<usize>, Vec<(usize, usize)>, Vec<(usize, usize)>),
    /// They call open functions carried across a gate not crossed yet.
    Wait,
    /// They call the open functions of the late edge `late_open[k]`, not made yet.
    Late(usize),
}

/// Per gate carrying open functions ([`gate::Gate::open`]): the nodes those functions are
/// made over (their node, then every node they call, at any depth: through a late edge the
/// nodes made as its source ended the frame before ([`shadows`], made here when a gate needs
/// them, `of` and `late_done`), through an asynchronous one those made as they arrived
/// ([`arrived_shadows`])), made again past the gate ([`gate::across`]: the same component and
/// knobs, open functions only, each calling the next as there), their state given whenever
/// the gate has carried their words ([`Program::cross_closure`]); a stored value they read
/// crosses beside those words, each once, and is given on the far side by a node of its own
/// ([`Carried`]); an output that may hold its type's empty value is made so past the gate where
/// it held it ([`Crossed::empties`]); every input bound to the gate, in this frame or late
/// (`late_open`), bound to the first one's output instead. Returns the gates, the functions of
/// the nodes made again with their index among their component's own (`arrived_own`: those of
/// the nodes made for what arrived), and per gate the node and output its readers call now.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn crossed_shadows(
    nodes: &mut Vec<Node>,
    exec: &mut Vec<Vec<usize>>,
    dynamic: &mut Vec<Box<dyn DynNode>>,
    slot_count: &mut usize,
    gates: &[gate::Gate],
    arrivals: &[Arrival],
    late_open: &mut [((usize, usize), (usize, usize))],
    late_done: &mut [bool],
    late_stored: &mut Vec<((usize, usize), LateOf)>,
    of: &mut HashMap<usize, usize>,
    empty: &mut HashMap<usize, usize>,
    arrived_own: &HashMap<Call, usize>,
    lib: &Library,
) -> Result<(Vec<Crossed>, HashMap<Call, usize>, HashMap<usize, (usize, usize)>), Vec<Invalid>> {
    let arrived = |nodes: &[Node], n: usize| arrivals.iter().any(|a| a.node == nodes[n].id);
    let mut pending: Vec<usize> = (0..nodes.len())
        .filter(|&n| gates.iter().any(|g| g.open && g.node == nodes[n].id) && !arrived(nodes, n))
        .collect();
    let (mut errors, mut crossed, mut own, mut root_of) = (vec![], vec![], HashMap::new(), HashMap::new());
    // A gate whose open functions call ones carried across another gate waits for that one.
    while !pending.is_empty() {
        let before = pending.len();
        let mut k = 0;
        while k < pending.len() {
            let g = pending[k];
            let Some(source) = nodes[g].bound[0].filter(|&s| s != usize::MAX) else {
                pending.remove(k);
                continue;
            };
            // Whether the open functions of node `o` call, at any depth, ones not crossed yet.
            let calls_pending = |nodes: &[Node], o: usize| {
                let (mut seen, mut todo) = (HashSet::from([o]), vec![o]);
                while let Some(m) = todo.pop() {
                    if pending.contains(&m) {
                        return true;
                    }
                    for f in nodes[m].decl.functions.iter().filter(|f| f.domain == Domain::Open) {
                        for r in &f.reads {
                            let Read::Input { input, how: Access::Calls } = *r else { continue };
                            let Some(slot) = nodes[m].bound[input].filter(|&s| s != usize::MAX) else { continue };
                            let p = output_of(nodes, slot).expect("an output's slot").0;
                            if seen.insert(p) {
                                todo.push(p);
                            }
                        }
                    }
                }
                false
            };
            let walk = |nodes: &[Node]| -> Result<Walk, String> {
                let (first, port) = output_of(nodes, source).expect("an output's slot");
                let mut list = vec![first];
                let mut values: Vec<(usize, usize)> = vec![];
                let mut picks: Vec<(usize, usize)> = vec![];
                if empty.contains_key(&source) {
                    picks.push((first, port));
                }
                let mut i = 0;
                while i < list.len() {
                    let m = list[i];
                    for f in nodes[m].decl.functions.iter().filter(|f| f.domain == Domain::Open) {
                        for r in &f.reads {
                            let Read::Input { input, how } = *r else { continue };
                            let name = nodes[m].decl.inputs[input].name;
                            if how != Access::Calls {
                                let port = &nodes[m].decl.inputs[input];
                                if nodes[m].bound[input].is_some() && port.stored.is_none() {
                                    return Err(format!(
                                        "mismatched types: open functions carried across a gate read {}, which has no stored form to cross beside their state ({}.{name})",
                                        crate::input::type_name(lib, port), nodes[m].id
                                    ));
                                }
                                if nodes[m].bound[input].is_some() && !values.contains(&(m, input)) {
                                    values.push((m, input));
                                }
                                continue;
                            }
                            let slot = match nodes[m].bound[input] {
                                None => continue,
                                Some(usize::MAX) => {
                                    // Through a late edge: the nodes made as its source ended
                                    // the frame before, once what they call has crossed.
                                    let l = late_open.iter().position(|l| l.0 == (m, input)).expect("a late input of open functions");
                                    return Ok(if calls_pending(nodes, late_open[l].1.0) { Walk::Wait } else { Walk::Late(l) });
                                }
                                Some(slot) => slot,
                            };
                            let (p, port) = output_of(nodes, slot).expect("an output's slot");
                            if pending.contains(&p) {
                                return Ok(Walk::Wait);
                            }
                            if empty.contains_key(&slot) && !picks.contains(&(p, port)) {
                                picks.push((p, port));
                            }
                            if !list.contains(&p) {
                                list.push(p);
                            }
                        }
                    }
                    i += 1;
                }
                Ok(Walk::Ready(list, values, picks))
            };
            let (list, reads, picks) = match walk(nodes) {
                Ok(Walk::Ready(list, values, picks)) => (list, values, picks),
                Ok(Walk::Wait) => {
                    k += 1;
                    continue;
                }
                Ok(Walk::Late(l)) => {
                    let late = (&*late_open, &mut *late_done, &[l][..]);
                    if let Err(e) = shadows_in_order(nodes, exec, dynamic, slot_count, late_stored, late, lib, of, empty) {
                        errors.extend(e);
                        pending.remove(k);
                    }
                    continue;
                }
                Err(reason) => {
                    errors.push(invalid(&nodes[g].id, reason));
                    pending.remove(k);
                    continue;
                }
            };
            pending.remove(k);
            // The index among its component's own of function `f` of node `c` (a node made
            // again as another ended the frame before: that one's).
            let theirs = |own: &HashMap<Call, usize>, nodes: &[Node], mut c: usize, mut f: usize| loop {
                if let Some(&t) = own.get(&(c, f)).or(arrived_own.get(&(c, f))) {
                    return t;
                }
                match of.iter().find(|&(_, &s)| s == c) {
                    Some((&o, _)) => {
                        f = (0..nodes[o].decl.functions.len()).filter(|&h| nodes[o].decl.functions[h].domain == Domain::Open).nth(f).expect("its shadow's");
                        c = o;
                    }
                    None => return f,
                }
            };
            let first = nodes.len();
            for &c in &list {
                let mut decl = nodes[c].decl.clone();
                let opens: Vec<usize> = (0..decl.functions.len()).filter(|&f| decl.functions[f].domain == Domain::Open).collect();
                for (h, &f) in opens.iter().enumerate() {
                    let t = theirs(&own, nodes, c, f);
                    own.insert((nodes.len(), h), t);
                }
                decl.functions.retain(|f| f.domain == Domain::Open);
                let slots = (*slot_count..*slot_count + decl.outputs.len()).collect();
                *slot_count += decl.outputs.len();
                dynamic.push((nodes[c].decl.new)(&nodes[c].knobs));
                exec.push(exec[c].clone());
                let id = gate::across(&nodes[c].id, &nodes[g].id);
                let (knobs, inputs) = (nodes[c].knobs.clone(), decl.inputs.len());
                nodes.push(Node { id, bound: vec![None; inputs], decl, knobs, slots });
            }
            for (i, &c) in list.iter().enumerate() {
                let called: Vec<usize> = nodes[first + i]
                    .decl
                    .functions
                    .iter()
                    .flat_map(|f| f.reads.iter())
                    .filter_map(|r| match *r {
                        Read::Input { input, how: Access::Calls } => Some(input),
                        _ => None,
                    })
                    .collect();
                for input in called {
                    let Some(slot) = nodes[c].bound[input] else { continue };
                    let (p, port) = output_of(nodes, slot).expect("an output's slot");
                    let k = list.iter().position(|&x| x == p).expect("in the closure");
                    nodes[first + i].bound[input] = Some(nodes[first + k].slots[port]);
                }
            }
            // Each stored value read crosses once (the same slot read by several inputs), given
            // past the gate by a node of its own to every input reading it there.
            let (mut values, mut carried): (Vec<(usize, usize)>, Vec<usize>) = (vec![], vec![]);
            for (m, input) in reads {
                let bound = nodes[m].bound[input];
                let k = match values.iter().position(|&(a, b)| bound != Some(usize::MAX) && nodes[a].bound[b] == bound) {
                    Some(k) => k,
                    None => {
                        let port = nodes[m].decl.inputs[input].clone();
                        let id = gate::across(&format!("{}.{}", nodes[m].id, port.name), &nodes[g].id);
                        carried.push(carried_node(nodes, exec, dynamic, slot_count, id, port, g, lib));
                        values.push((m, input));
                        values.len() - 1
                    }
                };
                let i = list.iter().position(|&x| x == m).expect("in the closure");
                nodes[first + i].bound[input] = Some(nodes[carried[k]].slots[0]);
            }
            let port = nodes[list[0]].slots.iter().position(|&x| x == source).expect("its output");
            let (from, root) = (nodes[g].slots[0], nodes[first].slots[port]);
            for node in nodes.iter_mut() {
                for b in node.bound.iter_mut().filter(|b| **b == Some(from)) {
                    *b = Some(root);
                }
            }
            for l in late_open.iter_mut().filter(|l| l.1 == (g, 0)) {
                l.1 = (first, port);
            }
            root_of.insert(g, (first, port));
            // Each output that may hold its type's empty value holds it past the gate where it
            // held it on the near side.
            let mut empties = vec![];
            for (p, o) in picks {
                let far = first + list.iter().position(|&x| x == p).expect("in the closure");
                let (slot, out) = (nodes[far].slots[o], nodes[far].decl.outputs[o].clone());
                empty_for(nodes, exec, dynamic, slot_count, empty, slot, &out, g, lib);
                empties.push((nodes[p].slots[o], slot));
            }
            crossed.push(Crossed {
                gate: g,
                source,
                closure: list.clone(),
                shadows: (first..first + list.len()).collect(),
                values,
                carried,
                empties,
            });
        }
        if pending.len() == before {
            for &g in &pending {
                errors.push(invalid(&nodes[g].id, "its open functions call themselves across gates"));
            }
            break;
        }
    }
    if errors.is_empty() { Ok((crossed, own, root_of)) } else { Err(errors) }
}
