//! Parts of a type given on demand ([`Parts`]): which parts each edge's value holds, traced
//! from what its readers read.
//!
//! An input states the parts of its type its node reads ([`Port::reads`]), always or only with
//! one of the node's own features on; an output carrying an input whose type states parts
//! ([`Port::carries`]: its own type, or another stating parts of the same names, as a field of
//! hits carries the query it asks) passes the demand on it to that input, part by name, but for
//! the parts it gives itself; a graph output or an observed edge asks every part of what it
//! shows. A part asked asks the parts of the same value it needs ([`crate::TypePart::needs`]),
//! on every edge that holds it. An output gives the parts it states it gives ([`Port::gives`](field@Port::gives))
//! and those it carries: a part held and not given is its
//! type's value of none, and a reader reading it (itself or through carrying nodes) bound to an
//! output not giving it is refused. An input node gives on demand as any component: its
//! caller's value is of the element held. A value read by several readers is one value: its
//! output is asked what any of them reads, and its edges all hold that. Several values bound to
//! one input (an iterated edge beside the first value) are asked alike, so the input has one
//! element. Edges late, asynchronous, iterated or gated carry the demand as any other: it is
//! traced over the graph's edges before anything is cut or stood on them.
//!
//! Each port of such a type is then declared as the type holding the parts its value holds
//! ([`Port::holding`]): its Rust type, stored form and declarations per API, so everything
//! that follows (fusion, splits, crossings, gates, the built code) sees the element the edge
//! holds. A node object chooses its code by what its ports hold when it is made
//! ([`crate::Knobs::input_holds`], [`crate::Knobs::output_holds`]); text code by lines `$holds
//! PORT.PART` ([`crate::chosen`]). No node is made twice for a part.
use std::collections::HashMap;

use crate::graph::{End, Graph, NodeSpec};
use crate::{Component, Invalid, Knobs, Library, Port};

/// What one node's ports hold: per input and per output (by name), the bits of the parts held
/// ([`crate::Parts::bits`]); a port not listed holds none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Held {
    /// Per input, its name and the bits of the parts its value holds.
    pub inputs: Vec<(&'static str, u32)>,
    /// Per output, its name and the bits of the parts its value holds.
    pub outputs: Vec<(&'static str, u32)>,
}

impl Held {
    fn of(list: &[(&'static str, u32)], port: &str) -> u32 {
        list.iter().find(|(p, _)| *p == port).map_or(0, |(_, m)| *m)
    }
    /// The bits of the parts held on input `port`; 0 where none.
    pub fn input(&self, port: &str) -> u32 {
        Held::of(&self.inputs, port)
    }
    /// The bits of the parts held on output `port`; 0 where none.
    pub fn output(&self, port: &str) -> u32 {
        Held::of(&self.outputs, port)
    }
}

/// `decl` with each port of a type stating parts declared as the type holding what `held`
/// says it holds.
pub fn declared(mut decl: Component, held: &Held) -> Component {
    for p in &mut decl.inputs {
        *p = p.holding(held.input(p.name));
    }
    for p in &mut decl.outputs {
        *p = p.holding(held.output(p.name));
    }
    decl
}

/// The component of node `spec` of `graph`, its ports holding the parts traced for it.
pub fn component(lib: &Library, graph: &Graph, spec: &NodeSpec) -> Option<Component> {
    lib.component(&spec.component).map(|c| declared(c, &graph.held(&spec.id)))
}

/// `knobs` given what `decl`'s ports hold ([`Knobs::held_in`], [`Knobs::held_out`]).
pub fn knobs(mut knobs: Knobs, decl: &Component, held: &Held) -> Knobs {
    knobs.held_in = decl.inputs.iter().enumerate().flat_map(|(i, p)| names(p, held.input(p.name)).into_iter().map(move |n| (i, n))).collect();
    knobs.held_out = decl.outputs.iter().enumerate().flat_map(|(o, p)| names(p, held.output(p.name)).into_iter().map(move |n| (o, n))).collect();
    knobs
}

/// The parts of `port`'s type whose bits are set in `bits`, by name.
pub fn names(port: &Port, bits: u32) -> Vec<&'static str> {
    port.parts.as_ref().map_or(vec![], |p| p.names(bits))
}

/// `bits` of `port`'s parts with the parts they need ([`crate::Parts::closed`]).
fn closed(port: &Port, bits: u32) -> u32 {
    port.parts.as_ref().map_or(bits, |p| p.closed(bits))
}

/// The bits `bits` of `from`'s parts as those of `to`'s of the same names.
fn by_name(from: &Port, to: &Port, bits: u32) -> u32 {
    match (&from.parts, &to.parts) {
        (Some(f), Some(t)) => t.bits(f.names(bits)),
        _ => 0,
    }
}

fn invalid(at: impl ToString, reason: impl ToString) -> Invalid {
    Invalid::new(at, reason)
}

/// `graph` with what each node's ports hold ([`Graph::held`](field@Graph::held)) traced from
/// its readers, its graph outputs and its observed edges. Run after
/// [`crate::features::apply`]: a part read only with a feature is read where the node is made
/// with it.
pub fn apply(graph: &Graph, lib: &Library) -> Result<Graph, Vec<Invalid>> {
    // Each node's id and ports (inputs, outputs), the input nodes after the others; none of an
    // unknown component or type.
    let ids: Vec<&String> = graph.nodes.iter().map(|n| &n.id).chain(graph.inputs.iter().map(|i| &i.name)).collect();
    let mut ports: Vec<Option<(Vec<Port>, Vec<Port>)>> =
        graph.nodes.iter().map(|n| lib.component(&n.component).map(|c| (c.inputs, c.outputs))).collect();
    let given = |ty: &str| crate::input::stored_type(lib, ty).ok().map(|port| (vec![], vec![port]));
    ports.extend(graph.inputs.iter().map(|i| given(&i.ty)));
    let at = |e: &End| ids.iter().position(|id| **id == e.node);
    let output_at = |e: &End| -> Option<(usize, usize)> {
        let n = at(e)?;
        Some((n, ports[n].as_ref()?.1.iter().position(|o| o.name == e.port)?))
    };
    let input_at = |e: &End| -> Option<(usize, usize)> {
        let n = at(e)?;
        Some((n, ports[n].as_ref()?.0.iter().position(|i| i.name == e.port)?))
    };
    let out_port = |(n, p): (usize, usize)| &ports[n].as_ref().expect("known").1[p];
    let in_port = |(n, i): (usize, usize)| &ports[n].as_ref().expect("known").0[i];
    // Edges between ports of one type stating parts, as (source output, reader input).
    let edges: Vec<((usize, usize), (usize, usize))> = graph
        .edges
        .iter()
        .filter_map(|e| Some((output_at(&e.from)?, input_at(&e.to)?)))
        .filter(|&(o, i)| out_port(o).parts.is_some() && out_port(o).ty == in_port(i).ty)
        .collect();
    // What each input reads itself, its features as the node is made.
    let mut reads: HashMap<(usize, usize), u32> = HashMap::new();
    for (n, p) in ports.iter().enumerate() {
        let Some((inputs, _)) = p else { continue };
        let without = graph.without(ids[n]);
        for (i, p) in inputs.iter().enumerate() {
            let Some(parts) = &p.parts else { continue };
            let on = p.reads.iter().filter(|(_, f)| f.is_none_or(|f| !without.contains(&f.name))).map(|(part, _)| *part);
            reads.insert((n, i), parts.closed(parts.bits(on)));
        }
    }
    let mut asked_in = reads.clone();
    let mut asked_out: HashMap<(usize, usize), u32> = HashMap::new();
    let all = |p: &Port| p.parts.as_ref().map_or(0, |parts| (1u32 << parts.parts.len()) - 1);
    for (name, end) in &graph.outputs {
        if let Some(o) = output_at(end) {
            let port = out_port(o);
            let some = graph.asked.iter().find(|(n, _)| n == name);
            let bits = some.map(|(_, parts)| port.parts.as_ref().map_or(0, |p| p.bits(parts.iter().map(String::as_str))));
            *asked_out.entry(o).or_default() |= closed(port, bits.unwrap_or_else(|| all(port)));
        }
    }
    for e in graph.edges.iter().filter(|e| e.observe.is_some()) {
        if let Some(o) = output_at(&e.from) {
            *asked_out.entry(o).or_default() |= all(out_port(o));
        }
    }
    // Carried inputs: per output, the inputs stating parts it carries.
    let carried: Vec<((usize, usize), (usize, usize))> = ports
        .iter()
        .enumerate()
        .filter_map(|(n, p)| p.as_ref().map(|p| (n, p)))
        .flat_map(|(n, (inputs, outputs))| {
            outputs.iter().enumerate().flat_map(move |(p, out)| {
                out.carries.iter().filter_map(move |name| {
                    let i = inputs.iter().position(|q| q.name == *name)?;
                    (out.parts.is_some() && inputs[i].parts.is_some()).then_some(((n, p), (n, i)))
                })
            })
        })
        .collect();
    // What must be given (read, beside what is only shown), traced alike.
    let mut need_in = reads.clone();
    let mut need_out: HashMap<(usize, usize), u32> = HashMap::new();
    // To a fixed point (cycles included).
    loop {
        let before = (asked_in.clone(), asked_out.clone(), need_in.clone(), need_out.clone());
        for &(o, i) in &edges {
            let want = asked_in.get(&i).copied().unwrap_or(0);
            *asked_out.entry(o).or_default() |= want;
            let need = need_in.get(&i).copied().unwrap_or(0);
            *need_out.entry(o).or_default() |= need;
        }
        for &(o, i) in &carried {
            // A part the output gives itself is not asked of what it carries.
            let own = out_port(o).parts.as_ref().map_or(0, |parts| parts.bits(out_port(o).gives.iter().copied()));
            let want = asked_out.get(&o).copied().unwrap_or(0) & !own;
            *asked_in.entry(i).or_default() |= by_name(out_port(o), in_port(i), want);
            let need = need_out.get(&o).copied().unwrap_or(0) & !own;
            *need_in.entry(i).or_default() |= by_name(out_port(o), in_port(i), need);
        }
        // Several values bound to one input are asked alike: one element there.
        let mut bound: HashMap<(usize, usize), u32> = HashMap::new();
        for &(o, i) in &edges {
            *bound.entry(i).or_default() |= asked_out.get(&o).copied().unwrap_or(0);
        }
        for &(o, i) in &edges {
            *asked_out.entry(o).or_default() |= bound[&i];
        }
        // A part asked asks the parts it needs, on every edge.
        for m in [&mut asked_in, &mut need_in] {
            m.iter_mut().for_each(|(&k, b)| *b = closed(in_port(k), *b));
        }
        for m in [&mut asked_out, &mut need_out] {
            m.iter_mut().for_each(|(&k, b)| *b = closed(out_port(k), *b));
        }
        if (asked_in.clone(), asked_out.clone(), need_in.clone(), need_out.clone()) == before {
            break;
        }
    }
    // What each output gives: the parts it states it gives and those it carries; an input
    // node, whatever its caller gives.
    let gives = |(n, p): (usize, usize)| {
        let port = out_port((n, p));
        if n >= graph.nodes.len() {
            return all(port);
        }
        let carries = carried.iter().filter(|(o, _)| *o == (n, p)).map(|&(_, i)| by_name(in_port(i), port, all(in_port(i))));
        port.parts.as_ref().map_or(0, |parts| parts.bits(port.gives.iter().copied())) | carries.fold(0, |m, b| m | b)
    };
    let mut held: Vec<Held> = vec![Held::default(); ids.len()];
    for (&(n, p), &bits) in &asked_out {
        if bits != 0 {
            held[n].outputs.push((out_port((n, p)).name, bits));
        }
    }
    let mut errors = vec![];
    let mut given: HashMap<(usize, usize), u32> = HashMap::new();
    for &(o, i) in &edges {
        given.insert(i, asked_out.get(&o).copied().unwrap_or(0));
    }
    for (&(n, i), &r) in &reads {
        let port = in_port((n, i));
        let has = given.get(&(n, i)).copied().unwrap_or(0);
        let bound = graph.edges.iter().find(|e| e.to.node == *ids[n] && e.to.port == port.name);
        // A source of no known component or of another type is refused for that, not for the parts.
        let typed = |e: &&crate::graph::EdgeSpec| output_at(&e.from).is_some_and(|o| out_port(o).ty == port.ty);
        if let Some(e) = bound
            && r & !has != 0
            && typed(&e)
        {
            errors.push(invalid(
                &e.to,
                format!(
                    "reads the part(s) {} of {}, which `{}` does not give on demand (its port states no parts)",
                    names(port, r & !has).join(", "),
                    crate::input::type_name(lib, port),
                    e.from.node
                ),
            ));
        }
        if has != 0 {
            held[n].inputs.push((port.name, has));
        }
    }
    for &(o, i) in &edges {
        let lacking = need_in.get(&i).copied().unwrap_or(0) & !gives(o);
        if lacking != 0 {
            let (port, read) = (in_port(i), reads.get(&i).copied().unwrap_or(0) & lacking != 0);
            let e = graph.edges.iter().find(|e| output_at(&e.from) == Some(o) && input_at(&e.to) == Some(i)).expect("an edge");
            let how = if read { "reads" } else { "carries to a reader" };
            errors.push(invalid(
                &e.to,
                format!(
                    "{how} the part(s) {} of {}, which `{}` does not give on demand (its port does not state it gives them)",
                    names(port, lacking).join(", "),
                    crate::input::type_name(lib, port),
                    e.from.node
                ),
            ));
        }
    }
    for h in &mut held {
        h.inputs.sort();
        h.outputs.sort();
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let mut out = graph.clone();
    out.held = ids.into_iter().zip(held).filter(|(_, h)| *h != Held::default()).map(|(id, h)| (id.clone(), h)).collect();
    Ok(out)
}
