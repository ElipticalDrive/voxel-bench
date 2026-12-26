//! Parts of a type given on demand ([`Parts`]): which parts each edge's value holds, traced
//! from what its readers read.
//!
//! An input states the parts of its type its node reads ([`Port::reads`]), always or only with
//! one of the node's own features on; an output carrying an input whose type states parts
//! ([`Port::carries`]: its own type, or another stating parts of the same names, as a field of
//! hits carries the query it asks) passes the demand on it to that input, part by name, but for
//! the parts it gives itself; a structure output or an observed edge asks every part of what it
//! shows. A part asked asks the parts of the same value it needs ([`crate::TypePart::needs`]),
//! on every edge that holds it. An output gives the parts it states it gives ([`Port::gives`](field@Port::gives))
//! and those it carries, and its type gives those that follow from what every value holds
//! ([`crate::Follows`]) where it does neither, held only where a reader reads them (never for
//! what is only shown): a part held and not given is its
//! type's value of none, and a reader reading it (itself or through carrying nodes) bound to an
//! output not giving it is refused. An input node gives on demand as any component: its
//! caller's value is of the element held. A value read by several readers is one value: its
//! output is asked what any of them reads, and its edges all hold that. An input starting as
//! another ([`Port::starts_as`](fn@Port::starts_as)) and that one are asked alike, both being
//! bound, so what the one starts as is of its element. Edges late, asynchronous, iterated or gated
//! carry the demand as any other: it is traced over the structure's edges before anything is cut or
//! stood on them.
//!
//! Each port of such a type is then declared as the type holding the parts its value holds
//! ([`Port::holding`]): its Rust type, stored form and declarations per API, so everything
//! that follows (fusion, splits, crossings, gates, the built code) sees the element the edge
//! holds. A node object chooses its code by what its ports hold when it is made
//! ([`crate::Knobs::input_holds`], [`crate::Knobs::output_holds`]); text code by lines `$holds
//! PORT.PART` ([`crate::chosen`]). No node is made twice for a part.
//!
//! A type may also state parts its input nodes request by their knobs
//! ([`Parts::stated`](field@Parts::stated): features requested with the value where it enters
//! the structure, `input view : TYPE PART=1`). Those flow the other way, in the same sets and
//! variants: an edge holds what its input node states, carried forward through every output
//! carrying an input holding them, never what a reader reads; a reader reading one reads it
//! only where it is held, and a feature a node's ports exist only with that names such a part
//! is on for the node exactly where its input holds it ([`crate::features`]). What readers read
//! is traced backward alike, as support: a part stated that no reader reads (itself or through
//! the nodes passing the value on) is refused, and so is a node whose inputs of one type hold
//! different sets of them (it is made one way, never copied for it).
use std::collections::HashMap;

use crate::structure::{End, BuiltStructure, INPUT_PORT, NodeSpec};
use crate::{Component, Invalid, Knobs, Library, Parts, Port};

/// What one node's ports hold: per input and per output (by name), the bits of the parts held
/// ([`crate::Parts::bits`]); a port not listed holds none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Held {
    /// Per input, its name and the bits of the parts its value holds.
    pub inputs: Vec<(&'static str, u32)>,
    /// Per output, its name and the bits of the parts its value holds.
    pub outputs: Vec<(&'static str, u32)>,
    /// The knobs needing recompilation ([`crate::InputKnob::recompiles`]) whose values reach
    /// its inputs from the input nodes stating them, through the edges and the nodes passing a
    /// value of their type on: each name once, with its value.
    pub knobs: Vec<(&'static str, f64)>,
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
    crate::members::expand(&mut decl, held);
    decl
}

/// The component of node `spec` of `structure`, its ports holding the parts traced for it.
pub fn component(lib: &Library, structure: &BuiltStructure, spec: &NodeSpec) -> Option<Component> {
    lib.component(&spec.component).map(|c| declared(c, &structure.held(&spec.id)))
}

/// `knobs` given what `decl`'s ports hold ([`Knobs::held_in`], [`Knobs::held_out`]).
pub fn knobs(mut knobs: Knobs, decl: &Component, held: &Held) -> Knobs {
    knobs.held_in = decl.inputs.iter().enumerate().flat_map(|(i, p)| names(p, held.input(p.name)).into_iter().map(move |n| (i, n))).collect();
    knobs.held_out = decl.outputs.iter().enumerate().flat_map(|(o, p)| names(p, held.output(p.name)).into_iter().map(move |n| (o, n))).collect();
    knobs.members_in = crate::members::indices(&decl.inputs, |p| held.input(p));
    knobs.members_in.retain(|m| crate::members::asked(&decl.outputs, &decl.inputs[m.0], m.1));
    knobs.members_out = crate::members::indices(&decl.outputs, |p| held.output(p));
    knobs.lists = crate::lists::ranges(&decl.inputs);
    knobs.recompiling = held.knobs.clone();
    knobs
}

/// The parts of `port`'s type whose bits are set in `bits`, by name.
pub fn names(port: &Port, bits: u32) -> Vec<&'static str> {
    port.parts.as_ref().map_or(vec![], |p| p.names(bits))
}

/// The parts of its type a value of `port` was given holding, by name: those `port` holds
/// ([`Port::held`]) but what an input node states ([`Parts::stated`](field@Parts::stated)), a
/// request and no part of the value.
pub(crate) fn given(port: &Port) -> Vec<String> {
    names(port, given_bits(port)).into_iter().map(String::from).collect()
}

/// [`given`], as bits.
pub(crate) fn given_bits(port: &Port) -> u32 {
    port.held & !port.parts.as_ref().map_or(0, Parts::stated_bits)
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


/// An input or an output: a node (input nodes, then groups, after the others) and the port's index.
type At = (usize, usize);

/// A structure's nodes and their ports (inputs, outputs), the input nodes and then the groups
/// ([`crate::groups`]: each its one whole value) after the others; none
/// of an unknown component or type.
struct Table<'g> {
    structure: &'g BuiltStructure,
    ids: Vec<&'g String>,
    ports: Vec<Option<(Vec<Port>, Vec<Port>)>>,
}

impl<'g> Table<'g> {
    fn of(structure: &'g BuiltStructure, lib: &Library) -> Table<'g> {
        let ids = structure.nodes.iter().map(|n| &n.id).chain(structure.inputs.iter().map(|i| &i.name));
        let ids = ids.chain(structure.groups.iter().map(|g| &g.name)).collect();
        // A port of a type of members stands as the members a turn before found held
        // ([`crate::members::traced`]): the parts of each are traced in this turn.
        let expanded = |mut c: Component, id: &str| {
            crate::members::expand(&mut c, &structure.held(id));
            (c.inputs, c.outputs)
        };
        let mut ports: Vec<Option<(Vec<Port>, Vec<Port>)>> =
            structure.nodes.iter().map(|n| lib.component(&n.component).map(|c| expanded(c, &n.id))).collect();
        let given = |ty: &str| crate::input::stored_type(lib, ty).ok().map(|port| (vec![], vec![port]));
        ports.extend(structure.inputs.iter().map(|i| given(&i.ty)));
        ports.extend(structure.groups.iter().map(|g| given(&g.ty)));
        Table { structure, ids, ports }
    }
    fn at(&self, e: &End) -> Option<usize> {
        self.ids.iter().position(|id| **id == e.node)
    }
    fn output_at(&self, e: &End) -> Option<At> {
        let n = self.at(e)?;
        Some((n, self.ports[n].as_ref()?.1.iter().position(|o| o.name == e.port)?))
    }
    fn input_at(&self, e: &End) -> Option<At> {
        let n = self.at(e)?;
        Some((n, self.ports[n].as_ref()?.0.iter().position(|i| i.name == e.port)?))
    }
    fn out_port(&self, (n, p): At) -> &Port {
        &self.ports[n].as_ref().expect("known").1[p]
    }
    fn in_port(&self, (n, i): At) -> &Port {
        &self.ports[n].as_ref().expect("known").0[i]
    }
    /// Edges between ports of one type stating parts, as (source output, reader input); none of those
    /// refused already.
    fn edges(&self) -> Vec<(At, At)> {
        self.structure
            .edges
            .iter()
            .filter(|e| !self.structure.refused.contains(&e.to))
            .filter_map(|e| Some((self.output_at(&e.from)?, self.input_at(&e.to)?)))
            .filter(|&(o, i)| self.out_port(o).parts.is_some() && self.out_port(o).ty == self.in_port(i).ty)
            .collect()
    }
    /// Carried inputs: per output, the inputs stating parts it carries.
    fn carried(&self) -> Vec<(At, At)> {
        let mut out = vec![];
        for (n, p) in self.ports.iter().enumerate() {
            let Some((inputs, outputs)) = p else { continue };
            for (p, port) in outputs.iter().enumerate() {
                for name in &port.carries {
                    if let Some(i) = inputs.iter().position(|q| q.name == *name)
                        && port.parts.is_some()
                        && inputs[i].parts.is_some()
                    {
                        out.push(((n, p), (n, i)));
                    }
                }
            }
        }
        out
    }
    /// Of the inputs `edges` ([`Table::edges`]) bind, those starting as another they bind too, each
    /// with that other: it holds that one's value in some run or round.
    fn starting(&self, edges: &[(At, At)]) -> Vec<(At, At)> {
        let bound = |n: usize, name: &str| edges.iter().map(|e| e.1).find(|i| i.0 == n && self.in_port(*i).name == name);
        edges.iter().filter_map(|&(_, i)| Some((i, bound(i.0, self.in_port(i).starts_as?)?))).collect()
    }
    /// The parts its input nodes state ([`Parts::stated`](field@Parts::stated)), per output
    /// holding some: from each input node, along every edge and through every output carrying
    /// an input holding them; and the refusals of what they state. A part stated that no
    /// reader reads (itself or through the nodes passing the value on) is refused: a pipeline
    /// is never asked for what it lacks. A node whose inputs of one type hold different sets of
    /// its stated parts is refused: it is made one way.
    fn stated(&self) -> (HashMap<At, u32>, Vec<Invalid>) {
        let mask = |p: &Port| p.parts.as_ref().map_or(0, Parts::stated_bits);
        let (edges, carried) = (self.edges(), self.carried());
        let starting = self.starting(&edges);
        let mut errors = vec![];
        let mut out: HashMap<At, u32> = HashMap::new();
        let first = self.structure.nodes.len();
        for (k, spec) in self.structure.inputs.iter().enumerate() {
            let Some(parts) = self.ports[first + k].as_ref().and_then(|p| p.1[0].parts.as_ref()) else { continue };
            let mut bits = 0;
            for (name, v) in spec.fields.iter().filter(|(f, _)| parts.stated.contains(&f.as_str())) {
                match *v {
                    0.0 => {}
                    1.0 => bits |= parts.bits([name.as_str()]),
                    v => errors.push(invalid(&spec.name, format!("knob `{name}` requests a feature, 1 (requested) or 0, not {v}"))),
                }
            }
            if bits != 0 {
                out.insert((first + k, 0), bits);
            }
        }
        // A generator's output states what the input node it feeds would.
        for (end, fields) in &self.structure.stated {
            let Some(o) = self.output_at(end) else { continue };
            let Some(parts) = self.out_port(o).parts.as_ref() else { continue };
            let bits = parts.bits(fields.iter().filter(|(f, v)| *v == 1.0 && parts.stated.contains(&f.as_str())).map(|(f, _)| f.as_str()));
            if bits != 0 {
                *out.entry(o).or_default() |= bits;
            }
        }
        // Held forward; supported (read) backward.
        let mut held_in: HashMap<At, u32> = HashMap::new();
        let mut read_in: HashMap<At, u32> = HashMap::new();
        for &(_, i) in edges.iter().chain(&carried) {
            let port = self.in_port(i);
            let reads = port.parts.as_ref().map_or(0, |p| p.bits(port.reads.iter().map(|(r, _)| *r)));
            read_in.insert(i, reads & mask(port));
        }
        let mut read_out: HashMap<At, u32> = HashMap::new();
        loop {
            let before = (held_in.clone(), out.clone(), read_in.clone(), read_out.clone());
            for &(o, i) in &edges {
                *held_in.entry(i).or_default() |= out.get(&o).copied().unwrap_or(0) & mask(self.in_port(i));
                *read_out.entry(o).or_default() |= read_in.get(&i).copied().unwrap_or(0);
            }
            for &(i, start) in &starting {
                *held_in.entry(i).or_default() |= held_in.get(&start).copied().unwrap_or(0);
                *read_in.entry(start).or_default() |= read_in.get(&i).copied().unwrap_or(0);
            }
            for &(o, i) in &carried {
                let (from, to) = (self.in_port(i), self.out_port(o));
                *out.entry(o).or_default() |= by_name(from, to, held_in.get(&i).copied().unwrap_or(0)) & mask(to);
                *read_in.entry(i).or_default() |= by_name(to, from, read_out.get(&o).copied().unwrap_or(0)) & mask(from);
            }
            if (held_in.clone(), out.clone(), read_in.clone(), read_out.clone()) == before {
                break;
            }
        }
        // Whether a reader supports a request is unknown where a node is of no known component or
        // an edge is refused (each said elsewhere), and in a far machine's part, some of whose readers
        // the rest of its program has: then no request is said unsupported.
        let known = self.structure.given.is_none() && self.ports[..first].iter().all(Option::is_some) && self.structure.refused.is_empty();
        for (k, spec) in self.structure.inputs.iter().enumerate() {
            let at = (first + k, 0);
            let lacking = out.get(&at).copied().unwrap_or(0) & !read_out.get(&at).copied().unwrap_or(0);
            if lacking != 0 && known {
                errors.push(Invalid::unfit(
                    &spec.name,
                    format!(
                        "requests {}, which none of its readers supports (none reads it, itself or through the nodes passing the value on)",
                        names(self.out_port(at), lacking).iter().map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", ")
                    ),
                ));
            }
        }
        for (n, spec) in self.structure.nodes.iter().enumerate() {
            let mut bound: Vec<(At, u32)> = edges.iter().filter(|(_, i)| i.0 == n && mask(self.in_port(*i)) != 0).map(|&(_, i)| (i, held_in.get(&i).copied().unwrap_or(0))).collect();
            bound.sort();
            bound.dedup();
            for (k, &(a, x)) in bound.iter().enumerate() {
                if let Some(&(b, y)) = bound[k + 1..].iter().find(|(b, y)| self.in_port(*b).ty == self.in_port(a).ty && *y != x) {
                    let said = |at: At, bits: u32| {
                        let held = names(self.in_port(at), bits);
                        format!("`{}` holds {}", self.in_port(at).name, if held.is_empty() { "none".into() } else { held.join(", ") })
                    };
                    errors.push(invalid(
                        &spec.id,
                        format!("its inputs of one type hold different sets of the features stated: {} and {}; a node is made one way", said(a, x), said(b, y)),
                    ));
                    break;
                }
            }
        }
        out.retain(|_, b| *b != 0);
        (out, errors)
    }
}

/// Knobs needing recompilation with their values, by name.
type Values = Vec<(&'static str, f64)>;

impl Table<'_> {
    /// The knobs needing recompilation ([`crate::InputKnob::recompiles`]) of each input node,
    /// and at its default of each value of such a type made by a node inside the structure,
    /// carried forward as [`Table::stated`] carries features: per node, each knob reaching its
    /// inputs once with its value; and the refusals of a node two values of one knob reach (a
    /// node is made one way).
    fn recompiling(&self) -> (HashMap<usize, Values>, Vec<Invalid>) {
        let own = |p: &Port, name: &str| p.stored.is_some_and(|s| s.input_knobs.iter().any(|k| k.recompiles && k.knob.name == name));
        let (edges, carried) = (self.edges(), self.carried());
        let starting = self.starting(&edges);
        let first = self.structure.nodes.len();
        let mut out: HashMap<At, Values> = HashMap::new();
        for (k, spec) in self.structure.inputs.iter().enumerate() {
            let Some(port) = self.ports[first + k].as_ref().map(|p| &p.1[0]) else { continue };
            let all = crate::input::knobs(port, &spec.fields);
            let said: Values = all.into_iter().filter(|(k, _)| k.recompiles).map(|(k, v)| (k.knob.name, v)).collect();
            if !said.is_empty() {
                out.insert((first + k, 0), said);
            }
        }
        // A value made inside the structure says nothing of its type's knobs: each at its default,
        // as an input node leaving it unsaid (in a check's structure at its value in the checks); a
        // carrier hands on what reached it instead.
        let unsaid_at = |k: &crate::InputKnob| if self.structure.checked { k.checked() } else { k.knob.default_value() };
        for (n, ports) in self.ports.iter().enumerate().take(first) {
            let Some(ports) = ports.as_ref().map(|p| &p.1) else { continue };
            for (j, port) in ports.iter().enumerate().filter(|(j, _)| !carried.iter().any(|&(o, _)| o == (n, *j))) {
                let unsaid: Values = port.stored.iter().flat_map(|s| s.input_knobs).filter(|k| k.recompiles).map(|k| (k.knob.name, unsaid_at(k))).collect();
                if !unsaid.is_empty() {
                    out.insert((n, j), unsaid);
                }
            }
        }
        // Each node a knob reaches with two values, and the values.
        let mut twice: Vec<(usize, &'static str, f64, f64)> = vec![];
        let add = |to: &mut Values, from: &Values, port: Option<&Port>, n: usize, twice: &mut Vec<_>| {
            for &(k, v) in from.iter().filter(|(k, _)| port.is_none_or(|p| own(p, k))) {
                match to.iter().find(|(m, _)| *m == k) {
                    Some(&(_, w)) if w != v => twice.push((n, k, w, v)),
                    Some(_) => {}
                    None => to.push((k, v)),
                }
            }
        };
        let mut held_in: HashMap<At, Values> = HashMap::new();
        loop {
            let before = (held_in.clone(), out.clone());
            for &(o, i) in &edges {
                let from = out.get(&o).cloned().unwrap_or_default();
                add(held_in.entry(i).or_default(), &from, Some(self.in_port(i)), i.0, &mut twice);
            }
            for &(i, start) in &starting {
                let from = held_in.get(&start).cloned().unwrap_or_default();
                add(held_in.entry(i).or_default(), &from, None, i.0, &mut twice);
            }
            for &(o, i) in &carried {
                let from = held_in.get(&i).cloned().unwrap_or_default();
                add(out.entry(o).or_default(), &from, Some(self.out_port(o)), o.0, &mut twice);
            }
            if (held_in.clone(), out.clone()) == before {
                break;
            }
        }
        let mut per_node: HashMap<usize, Values> = HashMap::new();
        for ((n, _), values) in held_in.into_iter().filter(|((n, _), v)| *n < first && !v.is_empty()) {
            add(per_node.entry(n).or_default(), &values, None, n, &mut twice);
        }
        for v in per_node.values_mut() {
            v.sort_by(|a, b| a.0.cmp(b.0));
        }
        // The smaller value first, whichever was met first: the refusal reads the same each time.
        for t in &mut twice {
            (t.2, t.3) = (t.2.min(t.3), t.2.max(t.3));
        }
        twice.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)).then(a.2.total_cmp(&b.2)).then(a.3.total_cmp(&b.3)));
        twice.dedup_by(|a, b| (a.0, a.1) == (b.0, b.1));
        let errors = twice
            .into_iter()
            .map(|(n, k, w, v)| invalid(self.ids[n], format!("two values of the knob `{k}` reach it, {w} and {v}; a node is made one way")))
            .collect();
        (per_node, errors)
    }
}

/// What the input nodes of `structure` state ([`Parts::stated`](field@Parts::stated)), carried
/// forward: per node, the bits of the stated parts its ports hold; and the refusals of what
/// they state (see [`apply`]).
pub fn stated(structure: &BuiltStructure, lib: &Library) -> (HashMap<String, Held>, Vec<Invalid>) {
    let t = Table::of(structure, lib);
    let (out, errors) = t.stated();
    let mut held: HashMap<String, Held> = HashMap::new();
    for (o, i) in t.edges() {
        if let Some(&b) = out.get(&o) {
            let b = b & t.in_port(i).parts.as_ref().map_or(0, Parts::stated_bits);
            held.entry(t.ids[i.0].clone()).or_default().inputs.push((t.in_port(i).name, b));
        }
    }
    for ((n, p), b) in out {
        held.entry(t.ids[n].clone()).or_default().outputs.push((t.out_port((n, p)).name, b));
    }
    (held, errors)
}

/// `structure` with what each node's ports hold
/// ([`BuiltStructure::held`](field@BuiltStructure::held)) traced from its readers, its structure
/// outputs and its observed edges. Run after [`crate::features::apply`]: a part read only with a
/// feature is read where the node is made with it.
pub fn apply(structure: &BuiltStructure, lib: &Library) -> Result<BuiltStructure, Vec<Invalid>> {
    crate::compile::unrefused(gathered(structure, lib))
}

/// [`apply`], and what is refused, the checks after it going on: the input of an edge refused
/// holds nothing and is marked ([`BuiltStructure::refused`](field@BuiltStructure::refused)).
pub(crate) fn gathered(structure: &BuiltStructure, lib: &Library) -> (BuiltStructure, Vec<Invalid>) {
    let t = Table::of(structure, lib);
    let (ids, ports) = (&t.ids, &t.ports);
    let output_at = |e: &End| t.output_at(e);
    let input_at = |e: &End| t.input_at(e);
    let out_port = |o: (usize, usize)| t.out_port(o);
    let in_port = |i: (usize, usize)| t.in_port(i);
    let edges = t.edges();
    // The parts input nodes state, held forward, apart from those given on demand.
    let (stated_out, mut errors) = t.stated();
    let stated = |p: &Port| p.parts.as_ref().map_or(0, Parts::stated_bits);
    // What each input reads itself, its features as the node is made.
    let mut reads: HashMap<(usize, usize), u32> = HashMap::new();
    for (n, p) in ports.iter().enumerate() {
        let Some((inputs, _)) = p else { continue };
        let without = structure.without(ids[n]);
        for (i, p) in inputs.iter().enumerate() {
            let Some(parts) = &p.parts else { continue };
            let on = p.reads.iter().filter(|(_, f)| f.is_none_or(|f| !without.contains(&f.name))).map(|(part, _)| *part);
            reads.insert((n, i), parts.closed(parts.bits(on)) & !parts.stated_bits());
        }
    }
    let mut asked_in = reads.clone();
    let mut asked_out: HashMap<(usize, usize), u32> = HashMap::new();
    let all = |p: &Port| p.parts.as_ref().map_or(0, Parts::all);
    for (name, end) in &structure.outputs {
        if let Some(o) = output_at(end) {
            let port = out_port(o);
            let some = structure.asked.iter().find(|(n, _)| n == name);
            let bits = some.map(|(_, parts)| port.parts.as_ref().map_or(0, |p| p.bits(parts.iter().map(String::as_str))));
            *asked_out.entry(o).or_default() |= closed(port, bits.unwrap_or_else(|| all(port))) & !stated(port);
        }
    }
    for e in structure.edges.iter().filter(|e| e.observe.is_some()) {
        if let Some(o) = output_at(&e.from) {
            *asked_out.entry(o).or_default() |= all(out_port(o)) & !stated(out_port(o));
        }
    }
    let (carried, starting) = (t.carried(), t.starting(&edges));
    // What must be given (read, beside what is only shown), traced alike.
    let mut need_in = reads.clone();
    let mut need_out: HashMap<(usize, usize), u32> = HashMap::new();
    // A value the rest of a program gives holds what it holds there, whoever reads it here.
    for (name, parts) in structure.given.iter().flatten() {
        let Some(o) = output_at(&End { node: name.clone(), port: INPUT_PORT.into() }) else { continue };
        let bits = out_port(o).parts.as_ref().map_or(0, |p| p.bits(parts.iter().map(String::as_str))) & !stated(out_port(o));
        *asked_out.entry(o).or_default() |= bits;
        *need_out.entry(o).or_default() |= bits;
    }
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
        // An input and what it starts as are asked alike, and hold alike: one element there.
        let writer = |i: At| edges.iter().find(|e| e.1 == i).expect("bound").0;
        for &(i, start) in &starting {
            let need = need_in.get(&i).copied().unwrap_or(0);
            *need_in.entry(start).or_default() |= need;
            let (a, b) = (writer(i), writer(start));
            let both = [a, b].iter().fold(0, |m, o| m | asked_out.get(o).copied().unwrap_or(0));
            for o in [a, b] {
                *asked_out.entry(o).or_default() |= both;
            }
            let both = [i, start].iter().fold(0, |m, i| m | asked_in.get(i).copied().unwrap_or(0));
            for i in [i, start] {
                *asked_in.entry(i).or_default() |= both;
            }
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
    // A part its type gives itself ([`crate::Follows`]) is held only where a reader reads it,
    // not where it is only shown: nothing of it is computed for a check or an observer.
    for (o, bits) in asked_out.iter_mut() {
        *bits &= !(out_port(*o).given_bits(*bits) & !need_out.get(o).copied().unwrap_or(0));
    }
    for (o, bits) in stated_out {
        *asked_out.entry(o).or_default() |= bits;
    }
    // What each output gives: the parts it states it gives, those its type gives itself
    // ([`crate::Follows`]) and those it carries; an input node, whatever its caller gives; a
    // group, the members it was given.
    let group = |n: usize| n.checked_sub(structure.nodes.len() + structure.inputs.len()).map(|g| &structure.groups[g]);
    let gives = |(n, p): (usize, usize)| {
        let port = out_port((n, p));
        if let Some(g) = group(n) {
            return port.parts.as_ref().map_or(0, |parts| parts.bits(g.members.iter().map(|m| m.0.as_str())));
        }
        if n >= structure.nodes.len() {
            return all(port);
        }
        let carries = carried.iter().filter(|(o, _)| *o == (n, p)).map(|&(_, i)| by_name(in_port(i), port, all(in_port(i))));
        let given = port.given_bits(!0);
        port.parts.as_ref().map_or(0, |parts| parts.bits(port.gives.iter().copied())) | given | carries.fold(0, |m, b| m | b)
    };
    let mut held: Vec<Held> = vec![Held::default(); ids.len()];
    for (&(n, p), &bits) in &asked_out {
        // A member is a value of its own: one its output does not give is not held (it has no
        // value of none), unless a reader needs it (refused below).
        let bits = match out_port((n, p)).has_members() {
            true => bits & (gives((n, p)) | need_out.get(&(n, p)).copied().unwrap_or(0)),
            false => bits,
        };
        if bits != 0 {
            held[n].outputs.push((out_port((n, p)).name, bits));
        }
    }
    // What an input holds: what its edge brings; of a type of members, the members asked of it
    // alone (each a value of its own), every one its edge brings where the edge is observed.
    let observed = |o: (usize, usize), i: (usize, usize)| {
        structure.edges.iter().any(|e| e.observe.is_some() && output_at(&e.from) == Some(o) && input_at(&e.to) == Some(i))
    };
    let mut given: HashMap<(usize, usize), u32> = HashMap::new();
    let mut refused_at: Vec<End> = vec![];
    for &(o, i) in &edges {
        let brought = asked_out.get(&o).copied().unwrap_or(0);
        let asked = match in_port(i).has_members() && !observed(o, i) {
            true => asked_in.get(&i).copied().unwrap_or(0),
            false => brought,
        };
        let there = if group(o.0).is_some() { gives(o) } else { !0 };
        given.insert(i, brought & asked & there);
    }
    for (&(n, i), &r) in &reads {
        let port = in_port((n, i));
        let has = given.get(&(n, i)).copied().unwrap_or(0);
        let bound = structure.edges.iter().find(|e| e.to.node == *ids[n] && e.to.port == port.name);
        // A source of no known component or of another type is refused for that, not for the parts.
        let typed = |e: &&crate::structure::EdgeSpec| output_at(&e.from).is_some_and(|o| out_port(o).ty == port.ty);
        if let Some(e) = bound
            && r & !has != 0
            && typed(&e)
            && !structure.refused.contains(&e.to)
            && output_at(&e.from).is_none_or(|o| group(o.0).is_none())
        {
            refused_at.push(e.to.clone());
            errors.push(Invalid::parts_not_given(
                &e.to,
                format!(
                    "reads the part(s) {} of {}, which `{}` does not give on demand (its port states no parts)",
                    names(port, r & !has).join(", "),
                    port.category_name(),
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
            let e = structure.edges.iter().find(|e| output_at(&e.from) == Some(o) && input_at(&e.to) == Some(i)).expect("an edge");
            let how = if read { "reads" } else { "carries to a reader" };
            refused_at.push(e.to.clone());
            let make = if group(o.0).is_some() { Invalid::unfit } else { Invalid::parts_not_given };
            errors.push(make(
                &e.to,
                format!(
                    "{how} the part(s) {} of {}, which `{}` {}",
                    names(port, lacking).join(", "),
                    port.category_name(),
                    e.from.node,
                    match group(o.0) {
                        Some(_) => "is not given (a group gives the members it states)",
                        None => "does not give on demand (its port does not state it gives them)",
                    }
                ),
            ));
        }
    }
    let (knobs, refused) = t.recompiling();
    errors.extend(refused);
    // A recompiling knob reaching a node of the name of a knob of its own: `$knob.NAME` in its
    // code would be either; refused, not one silently chosen.
    for (&n, values) in &knobs {
        let Some(c) = lib.component(&structure.nodes[n].component) else { continue };
        for (k, _) in values.iter().filter(|(k, _)| c.knobs.iter().any(|d| d.name == *k)) {
            let declares = |p: &&Port| p.stored.is_some_and(|s| s.input_knobs.iter().any(|d| d.recompiles && d.knob.name == *k));
            let by: Vec<String> = ports[n].iter().flat_map(|p| &p.0).filter(declares).map(|p| format!("`{}` ({})", p.name, p.category_name())).collect();
            errors.push(invalid(
                ids[n],
                format!(
                    "the knob `{k}` needing recompilation reaches it by its input(s) {}, and `{}` has a knob `{k}` of its own; `$knob.{k}` would be either",
                    by.join(", "),
                    structure.nodes[n].component
                ),
            ));
        }
    }
    for (n, k) in knobs {
        held[n].knobs = k;
    }
    for (h, id) in held.iter_mut().zip(ids) {
        h.inputs.retain(|(p, _)| !refused_at.iter().any(|e| e.node == **id && e.port == *p));
        h.inputs.sort();
        h.outputs.sort();
    }
    let mut out = structure.clone();
    out.held = ids.iter().zip(held).filter(|(_, h)| *h != Held::default()).map(|(id, h)| ((*id).clone(), h)).collect();
    out.refused.extend(refused_at);
    (out, errors)
}
