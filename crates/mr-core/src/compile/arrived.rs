//! The nodes made again for open functions arriving from another program.

use std::collections::HashMap;

use crate::{Component, Knobs, asynchronous::{self, Arrival, Called, HandedClosure}};
use super::{
    Call,
    failure::{Invalid, invalid},
    nodes::{Making, Object, default_knobs, open_functions},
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
    /// Per one of them, the structure's node it is made again for.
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
        for (port, HandedClosure { nodes: called, output }, tap) in a.opened() {
            let again = called_again(m, &called, &mut errors);
            if !errors.is_empty() {
                continue;
            }
            let at = |id: &str| called.iter().position(|c| c.id == id).expect("a node made again");
            let values: Vec<_> = asynchronous::values(&called).into_iter().map(|(id, i)| (at(&id), i)).collect();
            let (first, own, carried) = remake(m, again, &values, n, &arrived_id);
            shadow.extend((first..first + called.len()).map(|s| (s, s)));
            let root = m.nodes[first].slots[output];
            m.rebind(m.nodes[n].slots[port], Some(root));
            let out = m.nodes[n].decl.outputs[port].clone();
            // Checked when the structure was split for an asynchronous edge; an observation of a
            // type with no empty value holds none in a run in which nothing arrived.
            assert!(out.empty.is_some() || a.observed.is_some(), "checked when the structure was split");
            empty_for(m, root, &out, n);
            // Open functions they call that may hold the empty value of their type there.
            let empties = asynchronous::empties(&called).into_iter().map(|(id, o)| (first + at(&id), o));
            let empties = empties_again(m, empties.collect(), n);
            let shadows = (first..first + called.len()).collect();
            let origins = called.iter().map(|c| c.origin.clone()).collect();
            arriving.push(Arriving { observed: a.observed.clone(), tap, root, shadows, origins, carried, empties, own });
        }
    }
    if errors.is_empty() { Ok(arriving) } else { Err(errors) }
}

/// The nodes `called` as [`remake`] makes them, their declarations from the library.
fn called_again(m: &Making, called: &[Called], errors: &mut Vec<Invalid>) -> Vec<Again> {
    let mut again = vec![];
    for c in called {
        let Some(decl) = m.lib.component(&c.component).map(|d| crate::parts::declared(d, &c.held)) else {
            errors.push(invalid(&c.id, format!("no component `{}` in the library", c.component)));
            continue;
        };
        let (decl, all, left_out) = crate::features::strip(decl, &c.without);
        let mut knobs = crate::parts::knobs(Knobs { without: c.without.clone(), left_out, ..default_knobs(&decl) }, &decl, &c.held);
        for (name, value) in &c.knobs {
            if let Some(k) = knobs.values.iter_mut().find(|(k, _)| k == name) {
                k.1 = *value;
            }
        }
        let own = open_functions(&decl).into_iter().map(|f| all[f]).collect();
        again.push(Again { id: c.id.clone(), component: c.component.clone(), decl, knobs, own, calls: c.calls.clone(), reads: c.reads.clone() });
    }
    again
}

/// A node to make again with its open functions only ([`remake`]).
pub(super) struct Again {
    /// The id of the node it is made again for.
    pub(super) id: String,
    /// Its component's name.
    pub(super) component: String,
    /// Its declaration, all its functions.
    pub(super) decl: Component,
    pub(super) knobs: Knobs,
    /// Per open function, its index among its component's own, by which the node object is
    /// called.
    pub(super) own: Vec<usize>,
    /// The inputs calling another of those made again: (input, its place among them, output).
    pub(super) calls: Vec<(usize, usize, usize)>,
    /// The inputs reading a stored value: (input, the value's place among them all).
    pub(super) reads: Vec<(usize, usize)>,
}

/// Makes `again` where node `beside` runs, each id renamed by `id`: the same component and
/// knobs, open functions only, each calling the next as there; then the node giving each stored
/// value they read (`Carried`; `values`: per value, the place among them of the node reading it
/// first and its input), bound to every input reading it. Returns the first node made, each of
/// their functions with its index among its component's own, and the nodes of the values.
pub(super) fn remake(
    m: &mut Making,
    again: Vec<Again>,
    values: &[(usize, usize)],
    beside: usize,
    id: &dyn Fn(&str) -> String,
) -> (usize, Vec<(Call, usize)>, Vec<usize>) {
    let (first, mut own) = (m.nodes.len(), vec![]);
    for a in &again {
        let mut decl = a.decl.clone();
        decl.functions = open_functions(&decl).into_iter().map(|f| decl.functions[f].clone()).collect();
        let s = m.add((id(&a.id), &a.component), decl, a.knobs.clone(), Object::Component, m.exec[beside].clone());
        own.extend(a.own.iter().enumerate().map(|(g, &t)| ((s, g), t)));
    }
    for (i, a) in again.iter().enumerate() {
        for &(input, k, out) in &a.calls {
            m.nodes[first + i].bound[input] = Some(m.nodes[first + k].slots[out]);
        }
    }
    let mut carried = vec![];
    for &(k, input) in values {
        let port = m.nodes[first + k].decl.inputs[input].clone();
        carried.push(carried_node(m, id(&format!("{}.{}", again[k].id, port.name)), port, beside));
    }
    for (i, a) in again.iter().enumerate() {
        for &(input, v) in &a.reads {
            m.nodes[first + i].bound[input] = Some(m.nodes[carried[v]].slots[0]);
        }
    }
    (first, own, carried)
}

/// Makes each output `outputs` (node, output) hold its type's empty value where it may
/// ([`empty_for`]), run where node `beside` runs; returns their slots.
pub(super) fn empties_again(m: &mut Making, outputs: Vec<(usize, usize)>, beside: usize) -> Vec<usize> {
    let mut slots = vec![];
    for (n, o) in outputs {
        let (slot, out) = (m.nodes[n].slots[o], m.nodes[n].decl.outputs[o].clone());
        empty_for(m, slot, &out, beside);
        slots.push(slot);
    }
    slots
}
