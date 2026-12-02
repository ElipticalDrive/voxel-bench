//! The nodes made again for open functions arriving from another program.

use std::collections::HashMap;

use crate::{asynchronous, DynNode, Knobs, Library, asynchronous::Arrival, model::Domain};
use super::{Call, Node, failure::{Invalid, invalid}, system::{carried_node, empty_for}};

/// The id of the node made again for node `id` of another program, as it arrived
/// ([`arrived_shadows`]).
pub(crate) fn arrived_id(id: &str) -> String {
    format!("{id} as it arrived")
}

pub(super) struct Arriving {
    /// For an observed edge a producer reads: the observation's name, whose handle these
    /// open functions are.
    pub(super) observed: Option<String>,
    pub(super) tap: asynchronous::Tap,
    /// The slot they are read from: the first node's output.
    pub(super) root: usize,
    /// The nodes made again, in the order their words arrive.
    pub(super) shadows: Vec<usize>,
    /// The nodes giving the stored values their open functions read ([`Carried`]), in the
    /// order their words arrive after the nodes'.
    pub(super) carried: Vec<usize>,
    /// The slots of the nodes made again that may hold their type's empty value, in the order
    /// whether each does arrives after the values ([`asynchronous::empties`]).
    pub(super) empties: Vec<usize>,
    /// Each of their functions with its index among its component's own, by which the node
    /// object is called.
    pub(super) own: Vec<(Call, usize)>,
}

/// For each output of an arriving node carrying open functions: the nodes they are made over
/// in the program they come from, made again here as shadows of themselves ([`Plan::shadow`]:
/// the same component and knobs, open functions only, each calling the next as there), their
/// state given at each run's start from the words that arrived ([`Program::carry_arrived`]);
/// every input bound to the output bound to the first one's instead, with the empty value of
/// the type for a run in which none arrived ([`Plan::empty`]). A stored value they read
/// arrives beside their words and is given by a node of its own ([`Carried`]).
#[allow(clippy::too_many_arguments)]
pub(super) fn arrived_shadows(
    nodes: &mut Vec<Node>,
    exec: &mut Vec<Vec<usize>>,
    dynamic: &mut Vec<Box<dyn DynNode>>,
    slot_count: &mut usize,
    arrivals: &[Arrival],
    lib: &Library,
    shadow: &mut HashMap<usize, usize>,
    empty: &mut HashMap<usize, usize>,
) -> Result<Vec<Arriving>, Vec<Invalid>> {
    let mut errors = vec![];
    let mut arriving = vec![];
    for a in arrivals {
        let Some(n) = nodes.iter().position(|x| x.id == a.node) else { continue };
        for (port, called, tap) in a.opened() {
            let first = nodes.len();
            let mut own = vec![];
            for c in &called {
                let Some(mut decl) = lib.component(&c.component).map(|d| crate::parts::declared(d, &c.held)) else {
                    errors.push(invalid(&c.id, format!("no component `{}` in the library", c.component)));
                    continue;
                };
                let mut knobs = crate::parts::knobs(
                    Knobs { values: decl.knobs.iter().map(|k| (k.name, k.default)).collect(), ..Knobs::default() },
                    &decl,
                    &c.held,
                );
                for (name, value) in &c.knobs {
                    if let Some(k) = knobs.values.iter_mut().find(|(k, _)| k == name) {
                        k.1 = *value;
                    }
                }
                own.extend(
                    (0..decl.functions.len())
                        .filter(|&f| decl.functions[f].domain == Domain::Open)
                        .enumerate()
                        .map(|(g, f)| ((nodes.len(), g), f)),
                );
                decl.functions.retain(|f| f.domain == Domain::Open);
                let slots = (*slot_count..*slot_count + decl.outputs.len()).collect();
                *slot_count += decl.outputs.len();
                shadow.insert(nodes.len(), nodes.len());
                dynamic.push((decl.new)(&knobs));
                exec.push(exec[n].clone());
                nodes.push(Node {
                    id: arrived_id(&c.id),
                    bound: vec![None; decl.inputs.len()],
                    decl,
                    knobs,
                    slots,
                });
            }
            if !errors.is_empty() {
                continue;
            }
            for (i, c) in called.iter().enumerate() {
                for &(input, k, out) in &c.calls {
                    let slot = nodes[first + k].slots[out];
                    nodes[first + i].bound[input] = Some(slot);
                }
            }
            // Each stored value read, given by a node of its own to every input reading it.
            let mut carried: Vec<usize> = vec![];
            for (v, (id, input)) in asynchronous::values(&called).into_iter().enumerate() {
                let i = called.iter().position(|c| c.id == id).expect("a node made again");
                let port = nodes[first + i].decl.inputs[input].clone();
                let id = format!("{id}.{} as it arrived", port.name);
                carried.push(carried_node(nodes, exec, dynamic, slot_count, id, port, n, lib));
                debug_assert_eq!(carried.len(), v + 1);
            }
            for (i, c) in called.iter().enumerate() {
                for &(input, v) in &c.reads {
                    nodes[first + i].bound[input] = Some(nodes[carried[v]].slots[0]);
                }
            }
            let root = nodes[first].slots[port_of(&nodes[n], &nodes[first], port)];
            let from = nodes[n].slots[port];
            for node in nodes.iter_mut() {
                for b in node.bound.iter_mut().filter(|b| **b == Some(from)) {
                    *b = Some(root);
                }
            }
            let out = nodes[n].decl.outputs[port].clone();
            // Checked when the graph was split for an asynchronous edge; an observation of a
            // type with no empty value holds none in a frame in which nothing arrived.
            assert!(out.empty.is_some() || a.observed.is_some(), "checked when the graph was split");
            if out.empty.is_some() {
                empty_for(nodes, exec, dynamic, slot_count, empty, root, &out, n, lib);
            }
            // Open functions they call that may hold the empty value of their type there.
            let mut empties = vec![];
            for (id, o) in asynchronous::empties(&called) {
                let i = called.iter().position(|c| c.id == id).expect("a node made again");
                let (slot, out) = (nodes[first + i].slots[o], nodes[first + i].decl.outputs[o].clone());
                empty_for(nodes, exec, dynamic, slot_count, empty, slot, &out, n, lib);
                empties.push(slot);
            }
            arriving.push(Arriving { observed: a.observed.clone(), tap, root, shadows: (first..first + called.len()).collect(), carried, empties, own });
        }
    }
    if errors.is_empty() { Ok(arriving) } else { Err(errors) }
}

/// The index among `made`'s outputs of output `port` of `arrival` (same name).
fn port_of(arrival: &Node, made: &Node, port: usize) -> usize {
    let name = arrival.decl.outputs[port].name;
    made.decl.outputs.iter().position(|p| p.name == name).expect("the source's own output")
}
