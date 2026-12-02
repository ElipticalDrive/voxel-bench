//! The nodes made again for open functions arriving from another program.

use std::collections::HashMap;

use crate::{Knobs, asynchronous::{self, Arrival, Called}};
use super::{
    Call, Node,
    failure::{Invalid, invalid},
    nodes::{Making, default_knobs, open_functions},
    system::{carried_node, empty_for},
};

/// The id of the node made again for node `id` of another program, as it arrived
/// ([`arrived_shadows`]).
pub(crate) fn arrived_id(id: &str) -> String {
    format!("{id} as it arrived")
}

/// Open functions arriving from another program, as a reading program holds them.
pub(super) struct Arriving {
    /// For an observed edge a producer reads: the observation's name, whose handle these
    /// open functions are.
    pub(super) observed: Option<String>,
    pub(super) tap: asynchronous::Tap,
    /// The slot they are read from: the first node's output.
    pub(super) root: usize,
    /// The nodes made again, in the order their words arrive.
    pub(super) shadows: Vec<usize>,
    /// Per one of them, the graph's node it is made again for.
    pub(super) origins: Vec<String>,
    /// The nodes giving the stored values their open functions read (`Carried`), in the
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
/// in the program they come from, made again here as shadows of themselves (`shadow`, as in
/// `Plan::shadow`: the same component and knobs, open functions only, each calling the next as
/// there), their state given at each run's start from the words that arrived
/// (`Program::carry_arrived`); every input bound to the output bound to the first one's
/// instead, with the empty value of the type for a run in which none arrived (`Plan::empty`).
/// A stored value they read arrives beside their words and is given by a node of its own
/// (`Carried`).
pub(super) fn arrived_shadows(
    m: &mut Making,
    arrivals: &[Arrival],
    shadow: &mut HashMap<usize, usize>,
) -> Result<Vec<Arriving>, Vec<Invalid>> {
    let mut errors = vec![];
    let mut arriving = vec![];
    for a in arrivals {
        let Some(n) = m.nodes.iter().position(|x| x.id == a.node) else { continue };
        for (port, called, tap) in a.opened() {
            let first = m.nodes.len();
            let own = called_again(m, &called, n, shadow, &mut errors);
            if !errors.is_empty() {
                continue;
            }
            for (i, c) in called.iter().enumerate() {
                for &(input, k, out) in &c.calls {
                    m.nodes[first + i].bound[input] = Some(m.nodes[first + k].slots[out]);
                }
            }
            let carried = values_given(m, &called, first, n);
            let root = m.nodes[first].slots[port_of(&m.nodes[n], &m.nodes[first], port)];
            let from = m.nodes[n].slots[port];
            for node in m.nodes.iter_mut() {
                for b in node.bound.iter_mut().filter(|b| **b == Some(from)) {
                    *b = Some(root);
                }
            }
            let out = m.nodes[n].decl.outputs[port].clone();
            // Checked when the graph was split for an asynchronous edge; an observation of a
            // type with no empty value holds none in a frame in which nothing arrived.
            assert!(out.empty.is_some() || a.observed.is_some(), "checked when the graph was split");
            empty_for(m, root, &out, n);
            // Open functions they call that may hold the empty value of their type there.
            let mut empties = vec![];
            for (id, o) in asynchronous::empties(&called) {
                let i = called.iter().position(|c| c.id == id).expect("a node made again");
                let (slot, out) = (m.nodes[first + i].slots[o], m.nodes[first + i].decl.outputs[o].clone());
                empty_for(m, slot, &out, n);
                empties.push(slot);
            }
            let shadows = (first..first + called.len()).collect();
            let origins = called.iter().map(|c| c.origin.clone()).collect();
            arriving.push(Arriving { observed: a.observed.clone(), tap, root, shadows, origins, carried, empties, own });
        }
    }
    if errors.is_empty() { Ok(arriving) } else { Err(errors) }
}

/// Makes the nodes `called` again where node `beside` runs; returns each of their functions
/// with its index among its component's own.
fn called_again(
    m: &mut Making,
    called: &[Called],
    beside: usize,
    shadow: &mut HashMap<usize, usize>,
    errors: &mut Vec<Invalid>,
) -> Vec<(Call, usize)> {
    let mut own = vec![];
    for c in called {
        let Some(decl) = m.lib.component(&c.component).map(|d| crate::parts::declared(d, &c.held)) else {
            errors.push(invalid(&c.id, format!("no component `{}` in the library", c.component)));
            continue;
        };
        let (mut decl, all) = crate::features::strip(decl, &c.without);
        let mut knobs = crate::parts::knobs(Knobs { without: c.without.clone(), ..default_knobs(&decl) }, &decl, &c.held);
        for (name, value) in &c.knobs {
            if let Some(k) = knobs.values.iter_mut().find(|(k, _)| k == name) {
                k.1 = *value;
            }
        }
        let open = open_functions(&decl);
        decl.functions = open.iter().map(|&f| decl.functions[f].clone()).collect();
        let object = (decl.new)(&knobs);
        let s = m.add(arrived_id(&c.id), decl, knobs, object, m.exec[beside].clone());
        own.extend(open.into_iter().enumerate().map(|(g, f)| ((s, g), all[f])));
        shadow.insert(s, s);
    }
    own
}

/// Makes the node giving each stored value the nodes `called` (made again from node `first`
/// on) read, and binds every input reading it to that node; returns those nodes.
fn values_given(m: &mut Making, called: &[Called], first: usize, beside: usize) -> Vec<usize> {
    let mut carried: Vec<usize> = vec![];
    for (id, input) in asynchronous::values(called) {
        let i = called.iter().position(|c| c.id == id).expect("a node made again");
        let port = m.nodes[first + i].decl.inputs[input].clone();
        let id = format!("{id}.{} as it arrived", port.name);
        carried.push(carried_node(m, id, port, beside));
    }
    for (i, c) in called.iter().enumerate() {
        for &(input, v) in &c.reads {
            m.nodes[first + i].bound[input] = Some(m.nodes[carried[v]].slots[0]);
        }
    }
    carried
}

/// The index among `made`'s outputs of output `port` of `arrival` (same name).
fn port_of(arrival: &Node, made: &Node, port: usize) -> usize {
    let name = arrival.decl.outputs[port].name;
    made.decl.outputs.iter().position(|p| p.name == name).expect("the source's own output")
}
