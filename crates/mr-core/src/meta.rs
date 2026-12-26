//! What a node is within its node type: the type a component states, among the library's declared
//! ones ([`NodeType`]), its ports and metadata checked against what the type declares,
//! and the meaning to the checks its values carry ([`Meaning`]). Nothing here knows a value or
//! a field by name: a type's form says what each value means.
use std::any::TypeId;
use std::borrow::Cow;
use std::sync::Arc;

use crate::{Among, ApiDecl, CheckedBy, Component, EdgeOf, BuiltStructure, Library, Meaning, MetaField, Need, NodeType, Port, Takes, compile::check_declaration, model::{KnobDecl, declared_twice, named_twice, unstated}};

/// Sorted types.
fn sorted(t: impl Iterator<Item = TypeId>) -> Vec<TypeId> {
    let mut t: Vec<TypeId> = t.collect();
    t.sort();
    t
}

/// Whether `c` takes and gives the edge types of what checks a source (its optional inputs aside,
/// and its outputs giving another's truth, [`Port::truth_of`](field@Port::truth_of)).
fn fits(d: &CheckedBy, c: &Component) -> bool {
    let taken = c.inputs.iter().filter(|p| p.need != Need::Optional);
    let given = c.outputs.iter().filter(|p| p.truth_of.is_none());
    sorted(d.inputs.iter().map(|e| e.ty)) == sorted(taken.map(|p| p.typed())) && sorted(d.outputs.iter().map(|e| e.ty)) == sorted(given.map(|p| p.typed()))
}

/// Whether `a` and `b` state one node type; one stating none is of no other's.
pub(crate) fn same_type(a: &Component, b: &Component) -> bool {
    a.is.is_some() && a.is == b.is
}

/// The library's declarations, each made once ([`Library::made`]).
pub struct Made {
    /// The identity of the library they were made from ([`Library::identity`]).
    identity: u64,
    /// The node types by name.
    pub types: Vec<(&'static str, NodeType)>,
    /// The components in the library's order.
    pub parts: Vec<Part>,
    /// The stored types they carry, found once when first asked
    /// ([`crate::input::stored_types`]).
    pub(crate) stored: std::sync::OnceLock<Vec<(String, crate::Port)>>,
}


/// A component of the library: its name, declaration, node type (an index into
/// [`Made::types`]) and meaning ([`meaning`]).
pub struct Part {
    /// Its name in the library.
    pub name: &'static str,
    /// Its declaration.
    pub component: Component,
    /// Its node type: an index into [`Made::types`].
    pub ty: Option<usize>,
    /// What it is to the checks.
    pub meaning: Option<Meaning>,
}

impl Made {
    /// The index into [`Made::types`] of `c`'s node type.
    pub(crate) fn type_at(&self, c: &Component) -> Option<usize> {
        c.is.and_then(|is| self.types.iter().position(|(_, t)| t.is == Some(is)))
    }

    /// The name of `p`'s node type.
    pub fn type_name(&self, p: &Part) -> Option<&'static str> {
        p.ty.map(|t| self.types[t].0)
    }

    /// The name the user sees for edge type `e`: the category its ports declare
    /// ([`crate::Port::category_name`]), from the first port of a component carrying it; a type
    /// no component carries by its Rust type's name, paths cut.
    pub fn edge_named(&self, e: &EdgeOf) -> String {
        let mut ports = self.parts.iter().flat_map(|p| p.component.inputs.iter().chain(&p.component.outputs));
        ports.find(|p| p.typed() == e.ty).map_or_else(|| crate::input::shortened(e.ty_name), crate::Port::category_name)
    }

    /// The components of node type `ty`, in the library's order.
    pub fn of_type<'a>(&'a self, ty: &'a str) -> impl Iterator<Item = &'a Part> + 'a {
        self.parts.iter().filter(move |p| self.type_name(p) == Some(ty))
    }

    /// The component `name`.
    pub fn part(&self, name: &str) -> Option<&Part> {
        self.parts.iter().find(|p| p.name == name)
    }
}

impl Library {
    /// The library's entry of component `name`: the name as listed and the function making it.
    pub fn listed(&self, name: &str) -> Option<&(&'static str, crate::MakeComponent)> {
        self.components().iter().find(|(n, _)| *n == name)
    }

    /// Every component and node type of the library made once, with each component's type and
    /// meaning: kept while the library keeps its identity, made anew when it changes. A
    /// component's function gives the same declaration each time while it is listed under the
    /// same name.
    pub fn made(&self) -> Arc<Made> {
        let identity = self.identity();
        let lock = || self.made.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(m) = lock().as_ref().filter(|m| m.identity == identity) {
            return m.clone();
        }
        let types: Vec<(&'static str, NodeType)> =
            self.types().iter().map(|(n, f)| (*n, f())).collect();
        let mut made = Made { identity, types, parts: vec![], stored: Default::default() };
        made.parts = self
            .components()
            .iter()
            .map(|(name, f)| {
                let component = self.declaration(name, f);
                let ty = made.type_at(&component);
                let meaning = ty.and_then(|t| fit(&made.types[t].1, component.meta).ok().flatten());
                Part { name, component, ty, meaning }
            })
            .collect();
        let made = Arc::new(made);
        *lock() = Some(made.clone());
        made
    }
}

/// The node type `c` states, where the library declares it.
pub fn type_of(lib: &Library, c: &Component) -> Option<(&'static str, NodeType)> {
    let made = lib.made();
    made.type_at(c).map(|t| made.types[t].clone())
}

/// Whether `c` does without its node type's input `port`: it has no such input, and its type names
/// it as one only some components have ([`Among::Some`]). An edge into it is not given to it and is no fault: the
/// structure holds it, unread while `c` stands there, and a component having the input put in its
/// place reads it with nothing connected anew. It is left out only where the structure is compiled
/// ([`taken`]). One into an input its type does not name stays, and is refused.
pub fn does_without(lib: &Library, c: &Component, port: &str) -> bool {
    let made = lib.made();
    let list = crate::lists::member(port).map(|m| m.0);
    let is = |i: &crate::InputOf| i.name == port || i.list && Some(i.name) == list;
    let named = |t: usize| made.types[t].1.inputs.iter().any(|i| is(i) && i.had == Among::Some);
    !c.inputs.iter().any(|i| crate::lists::enters(i, port)) && made.type_at(c).is_some_and(named)
}

/// `structure` without the edges into inputs its nodes' components do without ([`does_without`]),
/// and per edge of it the edge of `structure` it is.
pub fn taken<'g>(structure: &'g BuiltStructure, lib: &Library) -> (Cow<'g, BuiltStructure>, Vec<usize>) {
    let component = |id: &str| structure.nodes.iter().find(|n| n.id == id).and_then(|n| lib.component(&n.component));
    let kept: Vec<usize> = (0..structure.edges.len())
        .filter(|&k| !component(&structure.edges[k].to.node).is_some_and(|c| does_without(lib, &c, &structure.edges[k].to.port)))
        .collect();
    if kept.len() == structure.edges.len() {
        return (Cow::Borrowed(structure), kept);
    }
    let edges = kept.iter().map(|&k| structure.edges[k].clone()).collect();
    (Cow::Owned(BuiltStructure { edges, ..structure.clone() }), kept)
}

/// The meaning `meta` carries under `t`'s form, or why it does not fit the form: every field of
/// the form stated once with a value it allows, or not stated where the field has a default
/// (which it is then given), no other field, at most one value carrying a meaning. A subtype
/// field ([`MetaField::subtype`]) lists no values and has no default: any value fits the form,
/// and the values that exist are those its type's references state ([`refused`]).
pub fn fit(t: &NodeType, meta: &[(&'static str, &'static str)]) -> Result<Option<Meaning>, String> {
    if let Some(f) = t.form.iter().find(|f| f.subtype && (!f.values.is_empty() || f.default.is_some())) {
        let field = f.name;
        return Err(format!("its type's field `{field}` is a subtype, whose values are those its references declare, yet it lists values or a default of its own"));
    }
    let unallowed = |f: &MetaField| f.default.filter(|d| !f.values.iter().any(|v| v.name == *d));
    if let Some((f, d)) = t.form.iter().find_map(|f| unallowed(f).map(|d| (f, d))) {
        let allowed: Vec<&str> = f.values.iter().map(|v| v.name).collect();
        let field = f.name;
        let allowed = list(&allowed);
        return Err(format!("its type's field `{field}` defaults to `{d}`, a value it does not allow (it allows: {allowed})"));
    }
    let mut meaning = None;
    let unstated = t.form.iter().filter(|f| !meta.iter().any(|(g, _)| *g == f.name));
    let given = unstated.filter_map(|f| Some((f.name, f.default?)));
    let meta: Vec<(&str, &str)> = meta.iter().copied().chain(given).collect();
    for (field, value) in &meta {
        let Some(f) = t.form.iter().find(|f| f.name == *field) else {
            let known: Vec<&str> = t.form.iter().map(|f| f.name).collect();
            return Err(format!("its type has no field `{field}` (its fields: {})", list(&known)));
        };
        if meta.iter().filter(|(g, _)| g == field).count() > 1 {
            return Err(format!("it states field `{field}` more than once"));
        }
        if f.subtype {
            continue;
        }
        let Some(v) = f.values.iter().find(|v| v.name == *value) else {
            let allowed: Vec<&str> = f.values.iter().map(|v| v.name).collect();
            return Err(format!("field `{field}` allows no value `{value}` (it allows: {})", list(&allowed)));
        };
        if let Some(m) = v.meaning {
            if meaning.is_some() {
                return Err("more than one of its values carries a meaning to the checks".into());
            }
            meaning = Some(m);
        }
    }
    if let Some(f) = t.form.iter().find(|f| !meta.iter().any(|(g, _)| *g == f.name)) {
        return Err(format!("it states no value of field `{}`", f.name));
    }
    Ok(meaning)
}

/// Whether `t`'s form offers a value carrying a meaning to the checks: else no node of the type
/// could state whether it is checked, and every component of it is refused ([`refused`]).
pub(crate) fn offers_meaning(t: &NodeType) -> bool {
    t.form.iter().any(|f| f.values.iter().any(|v| v.meaning.is_some()))
}

/// The values `meta` gives the subtype fields of `t`'s form ([`MetaField::subtype`]), in the
/// form's order: each stated value, or the field's default where not stated.
pub fn subtype(t: &NodeType, meta: &[(&'static str, &'static str)]) -> Vec<(&'static str, Option<&'static str>)> {
    let value = |f: &MetaField| meta.iter().find(|(g, _)| *g == f.name).map(|(_, v)| *v).or(f.default);
    t.form.iter().filter(|f| f.subtype).map(|f| (f.name, value(f))).collect()
}

/// Whether components `a` and `b` state the same subtype ([`subtype`]) under `a`'s node type;
/// true where it has none.
pub(crate) fn same_subtype(made: &Made, a: &Component, b: &Component) -> bool {
    made.type_at(a).is_none_or(|t| subtype(&made.types[t].1, a.meta) == subtype(&made.types[t].1, b.meta))
}

fn list(names: &[&str]) -> String {
    if names.is_empty() { "none".into() } else { names.join(", ") }
}

/// What `c` is to the checks: the meaning its metadata carries under its type's form. None where
/// it carries none, or where it is refused ([`refused`]).
pub fn meaning(lib: &Library, c: &Component) -> Option<Meaning> {
    let made = lib.made();
    fit(&made.types[made.type_at(c)?].1, c.meta).ok().flatten()
}

/// Every component of the library with its name and meaning ([`meaning`]).
pub fn meanings(lib: &Library) -> Vec<(&'static str, Component, Option<Meaning>)> {
    lib.made().parts.iter().map(|p| (p.name, p.component.clone(), p.meaning)).collect()
}

/// What checks the contract of a source's type `t` (named `name`): per node type it declares
/// ([`NodeType::checked_by`]) and the library has a reference of, that type's references in the
/// library's order; and what is wrong with each declaration that gives none.
pub(crate) fn checks(made: &Made, name: &str, t: &NodeType) -> (Vec<Vec<&'static str>>, Vec<String>) {
    if t.checked_by.is_empty() {
        return (vec![], vec![]);
    }
    let mut wrong = vec![];
    let mut of = vec![];
    let references: Vec<_> = made.parts.iter().filter(|p| p.meaning == Some(Meaning::Reference)).map(|p| (p.name, &p.component, ())).collect();
    let given: Vec<EdgeOf> = t.outputs.iter().filter(|o| o.given == Among::All).map(|o| o.edge).collect();
    for d in &t.checked_by {
        let said = format!("node type `{name}` declares it is checked by nodes taking {} and giving {}", types(made, &d.inputs), types(made, &d.outputs));
        if !t.inputs.is_empty() {
            wrong.push(format!("{said}, but it takes {}: only a source's type declares that", types(made, t.inputs.iter().map(|i| &i.edge))));
        } else if sorted(d.inputs.iter().map(|e| e.ty)) != sorted(given.iter().map(|e| e.ty)) {
            wrong.push(format!("{said}, but its nodes give {}: what checks them takes exactly that", types(made, &given)));
        } else if !references.iter().any(|(_, r, _)| fits(d, r)) {
            wrong.push(format!("{said}: the library has no reference taking and giving that"));
        } else {
            of.push(d);
        }
    }
    let found = of.iter().map(|d| references.iter().filter(|(_, r, _)| fits(d, r)).map(|(n, _, _)| *n).collect()).collect();
    (found, wrong)
}

/// What the library refuses, each in plain words: a component stating no declared node type, one
/// whose ports do not fit its type's contract (each named and typed as one of the type's, had and
/// needed as the type says of it, [`crate::InputOf`], [`crate::OutputOf`]), one whose metadata does not fit its type's
/// form, one of a type whose form offers no value carrying a meaning ([`offers_meaning`]), one
/// reading a part only with a feature that is none of its own, a technique whose subtype no
/// reference of its type states ([`subtype`]), a node type without an identity, one stating wrongly
/// which of its inputs are of the same data or another's value of before (`same_misfit`, `before_misfit`),
/// one stating wrongly which inputs an output's data comes from or not at all where that is asked (`of_misfit`, `of_unstated`), one listed twice, a
/// declared check of a source's type that is none ([`checks`]), an input starting as none that can
/// give it its value, or as another of its type's components does not
/// ([`Port::starts_as`](fn@Port::starts_as)), an output coming nearer to the truth of none of its
/// type ([`Port::towards`](field@Port::towards)), a component compared that two
/// references judge equally, two probes of one edge type ([`undecided`]), two knobs of one name in
/// one declaration, of a component, an edge's timing, a gate or the options
/// ([`crate::model::declared_twice`]), one name for two of what is set at an input node of an edge
/// type (a part or a feature requested, a knob, a field of its value), a function's facts that no
/// compile takes.
pub fn refused(lib: &Library) -> Vec<String> {
    let made = lib.made();
    let types = &made.types;
    let mut out = vec![];
    for (i, (a, t)) in types.iter().enumerate() {
        if t.is.is_none() {
            out.push(format!("node type `{a}` has no identity (`is`), so no component could state it"));
        }
        for (b, _) in types[i + 1..].iter().filter(|(_, u)| t.is.is_some() && u.is == t.is) {
            out.push(format!("node types `{a}` and `{b}` are one type: a node type is declared in one place"));
        }
    }
    out.extend(types.iter().flat_map(|(n, t)| checks(&made, n, t).1));
    out.extend(types.iter().flat_map(|(n, t)| same_misfit(n, t)));
    out.extend(types.iter().flat_map(|(n, t)| before_misfit(n, t)));
    out.extend(types.iter().flat_map(|(n, t)| of_misfit(n, t)));
    out.extend(of_unstated(types));
    out.extend(made.parts.iter().filter_map(|p| misfit(&made, lib, p.name, &p.component).or_else(|| undecided(lib, &made, p.name, &p.component))));
    out.extend(carried(&made).iter().filter_map(|p| named_twice(&edge_type(p), crate::input::settable(p))));
    out.extend(carried(&made).iter().filter_map(|p| declared_twice(&ways_of(p), &crate::stream::knobs(p))));
    out.extend(core_knobs().iter().filter_map(|(of, knobs)| declared_twice(of, knobs)));
    out
}

/// What is warned of `lib`, each in plain words, none of it refused: a knob whose declaration
/// states no default, which is then 0, or does not say what it does ([`unstated`]).
pub fn warned(lib: &Library) -> Vec<String> {
    knobs(lib).iter().flat_map(|(of, knobs)| unstated(of, knobs)).collect()
}

/// Every declaration of knobs of `lib`: what declares them, in words, with its knobs, of the
/// components, the edge types (their input nodes', and their ways' into a raw stream), an asynchronous edge, a gate and the options.
pub fn knobs(lib: &Library) -> Vec<(String, Vec<KnobDecl>)> {
    let made = lib.made();
    let components = made.parts.iter().map(|p| (format!("component `{}`", p.name), p.component.knobs.clone()));
    let of_type = |p: &Port| (edge_type(p), crate::input::declared(p).map(|k| k.knob).collect());
    let of_ways = |p: &Port| (ways_of(p), crate::stream::knobs(p));
    let types = carried(&made);
    components.chain(types.iter().map(of_type)).chain(types.iter().map(of_ways)).chain(core_knobs()).collect()
}

/// The declarations of [`knobs`] the core itself makes.
fn core_knobs() -> [(String, Vec<KnobDecl>); 4] {
    [
        ("an asynchronous edge".into(), crate::asynchronous::KNOBS.to_vec()),
        ("a gate".into(), crate::gate::KNOBS.to_vec()),
        ("every node".into(), crate::model::NODE_KNOBS.to_vec()),
        ("the set of compile options".into(), crate::Options::KNOBS.iter().map(|o| o.knob).collect()),
    ]
}

/// The ways of the type of `port`, in words.
fn ways_of(port: &Port) -> String {
    format!("a node writing or reading {}", edge_type(port))
}

/// The type of `port`, in words.
fn edge_type(port: &Port) -> String {
    format!("edge type `{}`", port.category_name())
}

/// A port of each edge type the components of `made` carry and of its members, each type once.
fn carried(made: &Made) -> Vec<Port> {
    let mut types = vec![];
    for p in made.parts.iter().flat_map(|p| p.component.inputs.iter().chain(&p.component.outputs)) {
        with_members(p, &mut types);
    }
    types
}

/// Adds to `types` a port of `port`'s type and of each of its members', to any depth, each type
/// once.
fn with_members(port: &Port, types: &mut Vec<Port>) {
    if types.iter().any(|p| p.ty == port.ty) {
        return;
    }
    types.push(port.clone());
    if let Some(parts) = port.parts.as_ref().filter(|p| p.members) {
        (0..parts.parts.len()).for_each(|k| with_members(&port.member(k), types));
    }
}

/// What is wrong with the groups of inputs node type `t` (named `name`) states to be of the same
/// data ([`NodeType::same`]): a name that is no input of it or a list, an input named twice, a
/// group of fewer than two.
fn same_misfit(name: &str, t: &NodeType) -> Vec<String> {
    let mut wrong = vec![];
    let mut named: Vec<&str> = vec![];
    for g in &t.same {
        let said = format!("node type `{name}` states its inputs {} to be of the same data", g.iter().map(|i| format!("`{i}`")).collect::<Vec<_>>().join(", "));
        if g.len() < 2 {
            wrong.push(format!("{said}: that takes two inputs at least"));
        }
        for i in g {
            if !t.inputs.iter().any(|n| n.name == *i) {
                wrong.push(format!("{said}, but it has no input `{i}`"));
            }
            if t.inputs.iter().any(|n| n.name == *i && n.list) {
                wrong.push(format!("{said}, but `{i}` is a list, whose members are values apart"));
            }
            if named.contains(i) {
                wrong.push(format!("{said}, but names `{i}` twice: an input stands in one group, once"));
            }
            named.push(i);
        }
    }
    wrong
}

/// What is wrong with the inputs node type `t` (named `name`) states to be another's value of the
/// run before ([`NodeType::before`]): a name that is no input of it, the other of another edge
/// type, either a list, itself, or one that is a value of before too (nothing feeds that one to be held), an
/// input stated twice, one also stated to be of the same data as others (it is of the other's).
fn before_misfit(name: &str, t: &NodeType) -> Vec<String> {
    let mut wrong = vec![];
    let input = |n: &str| t.inputs.iter().find(|i| i.name == n);
    for (k, (then, now)) in t.before.iter().enumerate() {
        let said = format!("node type `{name}` states its input `{then}` to be the value of `{now}` of the run before");
        for i in [then, now].into_iter().filter(|i| input(i).is_none()) {
            wrong.push(format!("{said}, but it has no input `{i}`"));
        }
        if let (Some(a), Some(b)) = (input(then), input(now))
            && a.edge.ty != b.edge.ty
        {
            wrong.push(format!("{said}, but they are of edge types `{}` and `{}`", a.edge.ty_name, b.edge.ty_name));
        }
        for i in [then, now].into_iter().filter(|i| input(i).is_some_and(|i| i.list)) {
            wrong.push(format!("{said}, but `{i}` is a list, whose members have no values of before one by one"));
        }
        if then == now {
            wrong.push(format!("{said}: that is itself"));
        } else if t.before.iter().any(|(i, _)| i == now) {
            wrong.push(format!("{said}, but `{now}` is a value of the run before itself"));
        }
        if t.before[..k].iter().any(|(i, _)| i == then) {
            wrong.push(format!("{said}, but states what `{then}` is twice"));
        }
        if t.same.iter().flatten().any(|i| i == then) {
            wrong.push(format!("{said}, and to be of the same data as others: it is of the data `{now}` is"));
        }
    }
    wrong
}

/// What is wrong with what node type `t` (named `name`) states its outputs' data to come from
/// ([`NodeType::of`](field@NodeType::of)): an output or an input it has not, either named twice.
fn of_misfit(name: &str, t: &NodeType) -> Vec<String> {
    let mut wrong = vec![];
    for (k, (output, inputs)) in t.of.iter().enumerate() {
        let said = format!("node type `{name}` states what the data of its output `{output}` comes from");
        if !t.outputs.iter().any(|o| o.name == *output) {
            wrong.push(format!("{said}, but it has no output `{output}`"));
        }
        if t.of[..k].iter().any(|(o, _)| o == output) {
            wrong.push(format!("{said} twice"));
        }
        for (j, i) in inputs.iter().enumerate() {
            if !t.inputs.iter().any(|n| n.name == *i) {
                wrong.push(format!("{said}, but it has no input `{i}`"));
            }
            if inputs[..j].contains(i) {
                wrong.push(format!("{said}, but names `{i}` twice"));
            }
        }
    }
    wrong
}

/// The outputs of `types` whose data may enter a group of inputs expected to be of the same
/// ([`NodeType::same`]), at once or through other types' outputs, of a type with several inputs that
/// states not which of them it comes from ([`NodeType::data_of`]).
fn of_unstated(types: &[(&'static str, NodeType)]) -> Vec<String> {
    let input = |t: &NodeType, n: &str| t.inputs.iter().find(|i| i.name == n).map(|i| i.edge.ty);
    // The edge types asked: those of the groups, then those what gives them is made from.
    let mut asked: Vec<TypeId> = types.iter().flat_map(|(_, t)| t.same.iter().flatten().filter_map(|i| input(t, i))).collect();
    let (mut wrong, mut k) = (vec![], 0);
    while let Some(&ty) = asked.get(k) {
        if !asked[..k].contains(&ty) {
            for (name, t) in types {
                for o in t.outputs.iter().filter(|o| o.edge.ty == ty) {
                    match t.data_of(o.name) {
                        Some(of) => asked.extend(of.iter().filter_map(|i| input(t, i))),
                        None => wrong.push(format!(
                            "node type `{name}` has several inputs and states not which of them the data of its output `{}` comes from, which inputs expected to be of the same data ask",
                            o.name
                        )),
                    }
                }
            }
        }
        k += 1;
    }
    wrong
}

/// Why nothing says which part of the library checks component `name` (`c`), or what `c`
/// checks, if so: two references judge it equally ([`crate::check::policy`]), or it is a probe
/// of an edge type another probes too ([`crate::check::probe_of`]).
fn undecided(lib: &Library, made: &Made, name: &str, c: &Component) -> Option<String> {
    let means = fit(&made.types[made.type_at(c)?].1, c.meta).ok().flatten();
    let probed = |c: &Component| c.probes.and_then(|i| c.inputs.get(i)).map(|i| i.typed());
    match means {
        Some(Meaning::Probe) => {
            let other = made.parts.iter().find(|p| p.meaning == means && p.name != name && probed(&p.component).is_some() && probed(&p.component) == probed(c))?;
            let port = &c.inputs[c.probes?];
            Some(format!("component `{name}`: it and `{}` both probe edge type `{}`: nothing says which shows a value of it", other.name, port.category_name()))
        }
        Some(Meaning::Reference) => None,
        _ => crate::check::tied(lib, name, c),
    }
}

/// What of `lib` no check could feed, or would be fed otherwise than its type says, each in
/// plain words: an input of a type listing no generator giving it
/// ([`Port::generators`](field@crate::Port::generators)), and a name listed that is no
/// generator of the library. Asked of a whole library (one made for a test may
/// hold types nothing is checked with).
pub fn unfed(lib: &Library) -> Vec<String> {
    let made = lib.made();
    let mut out: Vec<String> = vec![];
    for p in &made.parts {
        for i in &p.component.inputs {
            let listed: Vec<&Part> = i.generators.iter().filter_map(|g| made.part(g)).filter(|q| q.meaning == Some(Meaning::Generator)).collect();
            let mut say = |why: String| {
                if !out.contains(&why) {
                    out.push(why);
                }
            };
            for g in i.generators.iter().filter(|g| !listed.iter().any(|q| q.name == **g)) {
                say(format!("edge type `{}` lists `{g}`, which is no generator of the library", i.category_name()));
            }
            if !listed.iter().any(|q| q.component.outputs.iter().any(|o| o.typed() == i.typed())) {
                say(format!("component `{}`: its input `{}` is of edge type `{}`, which lists no generator giving it: no check can feed it", p.name, i.name, i.category_name()));
            }
        }
    }
    out
}

/// Why the library refuses component `name` (`c`), if it does: it states no declared node type, its
/// ports are not its type's, its metadata does not fit its type's form, its type's form offers no
/// value carrying a meaning ([`offers_meaning`]), it reads a part only with a feature none of its
/// ports declares ([`Port::features`](crate::Port::features)), no reference of its type states its
/// subtype ([`subtype`]), it names an API wrongly ([`api_misfit`]), its type declares a check that
/// is none, or nothing says which part checks it ([`undecided`]).
pub fn refusal(lib: &Library, name: &str, c: &Component) -> Option<String> {
    let made = lib.made();
    misfit(&made, lib, name, c).or_else(|| {
        let (t, ty) = &made.types[made.type_at(c)?];
        let why = checks(&made, t, ty).1.into_iter().next();
        why.map(|why| format!("component `{name}`: {why}")).or_else(|| undecided(lib, &made, name, c)).or_else(|| crate::picked::own_misfit(lib, name, c))
    })
}

/// Why component `name` (`c`) does not fit the library's node types (the type it states, its ports
/// not the type's, its metadata not fitting the form, or the form offering no value carrying a
/// meaning), or a region it states names a knob it does not declare, or a case it leaves free has
/// no rank ([`crate::Cases::rank`]), or it reads a part only with a feature none of its ports
/// declares, or it names an API wrongly ([`api_misfit`]), or it declares two knobs of one name, or
/// states its rounding at a value it cannot depart by, or that it settles as no check can measure, or a fact of its functions that no compile
/// takes ([`check_declaration`]), if so.
fn misfit(made: &Made, lib: &Library, name: &str, c: &Component) -> Option<String> {
    let apis = lib.apis();
    api_misfit(apis, name, c)
        .or_else(|| narrow_misfit(apis, name, c))
        .or_else(|| use_misfit(apis, name, c))
        .or_else(|| declared_twice(&format!("component `{name}`"), &c.knobs))
        .or_else(|| c.loss.misfit(name, c))
        .or_else(|| crate::check::settling::misfit(made, name, c))
        .or_else(|| misfit_in_type(made, name, c))
        .or_else(|| check_declaration(c, lib).err().map(|why| format!("component `{name}` declares itself wrongly: {why}")))
}

/// Why component `name` (`c`) has a port of a type with parts that states no `narrow` (of a
/// value) or, not being open, no `to` (of an element, a fused writer's computed in place) in its
/// code for a native API that fuses ([`ApiFacts::fuses`](crate::ApiFacts::fuses)), if it has one: the API's
/// builds narrow a value to the parts its reader takes, which only the type can do. Of an open
/// type (its code states `open`) only a value carried is narrowed: computed in place, a
/// provider's own open functions answer every set of parts asked. A type of members is never
/// held whole, so nothing narrows it.
fn narrow_misfit(apis: &[(&'static str, ApiDecl)], name: &str, c: &Component) -> Option<String> {
    let parted = c.inputs.iter().chain(&c.outputs).filter(|p| p.parts.as_ref().is_some_and(|q| !q.members));
    apis.iter().filter(|(_, d)| d.facts.native && d.facts.fuses).find_map(|(api, _)| {
        parted.clone().find_map(|p| {
            let states = |item| p.all_code().filter(|(a, _)| a == api).any(|(_, code)| crate::code_item(Some(code), item).is_some());
            let (item, what) = ["narrow", "to"].into_iter().zip(["a value", "an element computed in place"]).find(|(i, _)| !states(i) && !(*i == "to" && states("open")))?;
            Some(format!("component `{name}`: its port `{}` is of type `{}`, which has parts and states no `{item}` in its code for API `{api}`: a build narrows {what} to the parts its reader takes", p.name, p.category_name()))
        })
    })
}

/// Why component `name` (`c`) names an API wrongly, if it does: a function, a code entry (its
/// own or a port's) or a kept case naming an API the library lacks; code for an API none of its
/// functions runs in; a function listed to run in an API that is not native with no code of
/// the component for it. Each would leave the placement it names unoffered, unseen.
fn api_misfit(apis: &[(&'static str, ApiDecl)], name: &str, c: &Component) -> Option<String> {
    let api = |a: &str| apis.iter().find(|(n, _)| *n == a).map(|(_, d)| d);
    let known: Vec<&str> = apis.iter().map(|(n, _)| *n).collect();
    let lacks = |a: &str, what: String| {
        api(a).is_none().then(|| format!("component `{name}`: {what} names API `{a}`, which the library lacks (its APIs: {})", known.join(", ")))
    };
    let functions = c.functions.iter().flat_map(|f| f.apis.iter().map(move |a| (*a, format!("its function `{}`", f.name))));
    let code = c.code.iter().map(|(a, _)| (*a, "its code".to_string()));
    let ports = c.inputs.iter().chain(&c.outputs).flat_map(|p| p.all_code().map(move |(a, _)| (*a, format!("the code of its port `{}`", p.name))));
    let keeps = c.cases.keeps.iter().flat_map(|k| k.apis.iter().map(move |a| (*a, format!("the case `{}` it keeps", k.case))));
    if let Some(why) = functions.chain(code).chain(ports).chain(keeps).find_map(|(a, what)| lacks(a, what)) {
        return Some(why);
    }
    let listed = |a: &str| c.functions.iter().any(|f| f.apis.contains(&a));
    if let Some((a, _)) = c.code.iter().find(|(a, _)| !listed(a)) {
        return Some(format!("component `{name}`: it has code for API `{a}`, which none of its functions lists to run in"));
    }
    c.functions.iter().find_map(|f| {
        let a = f.apis.iter().find(|a| api(a).is_some_and(|d| !d.facts.native) && c.code(a).is_none())?;
        Some(format!("component `{name}`: its function `{}` lists API `{a}`, which is not native, and it has no code for that API", f.name))
    })
}

/// Why component `name` (`c`) has a function listing a native API that fuses
/// ([`ApiFacts::fuses`](crate::ApiFacts::fuses)) whose uses its code does not state, if it has
/// one. A build of the API takes a function over a grid, an open one or, over any domain, one
/// calling open functions, of a component stating code for the API (one stating none runs by
/// its node's object alone), and calls the function's
/// element item, named as the function, under every choice of that code; and per use of a
/// port, the item of the port's type that use takes: `len` of the input a function over items
/// runs over, `at` of an input read at its own index, `open` of one
/// it calls, `collect` of an output it writes one value or emits to, `scattered` of one it
/// scatters to. A build computes open functions only in place inside their callers, so an open
/// function reading at its own index, or a function not open writing open functions, is refused
/// too, as is one writing a whole grid by one call.
fn use_misfit(apis: &[(&'static str, ApiDecl)], name: &str, c: &Component) -> Option<String> {
    use crate::{Access, Domain, Out, Read, Write};
    let fusing = |a: &str| apis.iter().any(|(n, d)| *n == a && d.facts.native && d.facts.fuses);
    c.functions.iter().find_map(|f| {
        let api = *f.apis.iter().find(|a| fusing(a))?;
        // Built are functions over a grid (fused readers and writers), open ones (in place in
        // their callers) and, over any domain, one calling open functions (compiled into it); a
        // component stating no code for the API runs by its node's object alone.
        let calls = f.reads.iter().any(|r| matches!(r, Read::Input { how: Access::Calls, .. }));
        let built = calls || matches!(f.domain, Domain::Grid(_) | Domain::Open);
        let code = c.code(api).filter(|_| built)?;
        let said = |what: String| {
            format!("component `{name}`: its function `{}` lists API `{api}`, which builds functions together, and {what}", f.name)
        };
        if let Some(why) = element_lacking(code, f.name) {
            return Some(said(why));
        }
        let open = f.domain == Domain::Open;
        let mut uses: Vec<(&crate::Port, &str)> = vec![];
        // An index past its ports is another check's to refuse.
        if let Domain::Items { input } = f.domain
            && let Some(port) = c.inputs.get(input)
        {
            uses.push((port, "len"));
        }
        for r in &f.reads {
            // An index past its ports is another check's to refuse.
            let &Read::Input { input, how } = r else { continue };
            let Some(port) = c.inputs.get(input) else { continue };
            if port.list {
                return Some(said(format!("reads its input `{}`, a list, whose members only its node's own object is handed", port.name)));
            }
            match how {
                Access::AtOwn if open => {
                    return Some(said(format!("reads its input `{}` at its own index though open: a build computes open functions only inside their callers, at no index of their own", port.name)));
                }
                Access::AtOwn => uses.push((port, "at")),
                Access::Calls => uses.push((port, "open")),
                Access::AtAny => {}
            }
        }
        for w in &f.writes {
            let &Write::Output { port, how } = w else { continue };
            let Some(port) = c.outputs.get(port) else { continue };
            let item = match how {
                Out::One | Out::Emit | Out::Work => "collect",
                Out::Scatter(..) => "scattered",
                Out::Whole(_) => {
                    return Some(said(format!("writes the whole grid of its output `{}` by one call: only its node's own object does", port.name)));
                }
                Out::Callable if open => continue,
                Out::Callable => {
                    return Some(said(format!("writes open functions to its output `{}` though not open: only its node's own object hands a value of open functions over", port.name)));
                }
            };
            uses.push((port, item));
        }
        uses.into_iter().find_map(|(p, item)| {
            let states = p.all_code().any(|(a, code)| *a == api && crate::code_item(Some(code), item).is_some());
            (!states).then(|| {
                said(format!("its port `{}` is of type `{}`, which states no `{item}` in its code for that API", p.name, p.category_name()))
            })
        })
    })
}

/// Why `code` (a component's code for an API, its choices unmade) lacks the element item
/// `name` under some choice of its lines (`$if`, `$with`, `$holds`, `$each`), if it does. Its conditions
/// ([`conditions`]) are met none, each alone, and all: the code is made twice more than it has
/// conditions. An item only a mix of some lacks is found where that mix is compiled.
fn element_lacking(code: &str, name: &str) -> Option<String> {
    let conditions = conditions(code);
    let alone = conditions.iter().map(std::slice::from_ref);
    std::iter::once(&[][..]).chain(alone).chain([&conditions[..]]).find_map(|on| {
        let met = |cond: String| on.contains(&cond);
        #[cfg(test)]
        tests::MADE.with(|n| n.set(n.get() + 1));
        let made = crate::chosen(
            code,
            |i, n| met(format!("$if {i}.{n}")),
            |f| met(format!("$with {f}")),
            |p, x| met(format!("$holds {p}.{x}")),
            |list| if met(format!("$each {list}")) { vec![0] } else { vec![] },
            |_| None,
        );
        match made {
            Err(why) => Some(format!("its code chooses wrongly: {why}")),
            Ok(made) if crate::code_item(Some(made.trim()), name).is_none() => {
                Some(format!("its code states no element function `{name}` where its choices are made so (met: {})", names(on.iter().cloned())))
            }
            Ok(_) => None,
        }
    })
}

/// The conditions of `code`'s choices (`$if INPUT.NAME`, `$with FEATURE`, `$holds PORT.PART`,
/// `$each LIST`, each as its line states it, trimmed, a member's as of the first), each once, in
/// line order.
fn conditions(code: &str) -> Vec<String> {
    let mut all: Vec<String> = vec![];
    for line in code.lines() {
        let cond = ["$if ", "$with ", "$holds ", "$each "].iter().find_map(|c| line.trim().strip_prefix(c).map(|r| format!("{c}{}", r.trim().replace('#', "0"))));
        all.extend(cond.filter(|c| !all.contains(c)));
    }
    all
}

/// Why what component `name` (`c`) states of its ports does not fit the contract of its node type
/// `t` (`ty`), if so, naming the port: each is one the type names, by name and edge type, once; it
/// has each the type says every component has; and it needs each it has that the type says all
/// having it need (always, not as one of a group of alternatives).
fn port_misfit(made: &Made, t: &str, ty: &NodeType, name: &str, c: &Component) -> Option<String> {
    let side = |what: &str, ports: Vec<&Port>, of: Vec<(&str, EdgeOf, Among, &str)>| {
        let is = |p: &Port, (label, e, ..): &(&str, EdgeOf, Among, &str)| p.name == *label && p.typed() == e.ty;
        let said = |(label, e, ..): &(&str, EdgeOf, Among, &str)| format!("`{label}` ({})", made.edge_named(e));
        if let Some(p) = ports.iter().find(|p| !of.iter().any(|n| is(p, n))) {
            let names: Vec<String> = of.iter().map(|n| said(n) + n.3).collect();
            return Some(format!("its {what} `{}` ({}) is none its type names: {}", p.name, p.category_name(), names.join("; ")));
        }
        of.iter().find_map(|n| {
            let has = ports.iter().filter(|p| is(p, n)).count();
            (has > 1 || has == 0 && n.2 == Among::All).then(|| format!("it has the {what} {} of its type {has} times, not once", said(n)))
        })
    };
    let given = c.outputs.iter().filter(|p| p.truth_of.is_none()).collect();
    let why = side("input", c.inputs.iter().collect(), ty.inputs.iter().map(|i| (i.name, i.edge, i.had, i.kind())).collect())
        .or_else(|| side("output", given, ty.outputs.iter().map(|o| (o.name, o.edge, o.given, o.kind())).collect()))
        .or_else(|| {
            let list = |p: &&Port| ty.inputs.iter().any(|i| i.name == p.name && i.list != p.list);
            let p = c.inputs.iter().find(list)?;
            Some(match p.list {
                true => format!("its input `{}` is a list, which its type does not say", p.name),
                false => format!("its input `{}` is no list, which its type says it is", p.name),
            })
        })
        .or_else(|| {
            let needed = |p: &Port| ty.inputs.iter().any(|i| i.name == p.name && i.needed == Among::All);
            let p = c.inputs.iter().find(|p| p.need != Need::Always && needed(p))?;
            Some(format!("it can do without its input `{}`, which its type says every component having it needs", p.name))
        })?;
    Some(format!("component `{name}` of node type `{t}`: {why}"))
}

/// The outputs of `c`, by index, that every component of its node type gives: all it gives but
/// another's truth ([`Port::truth_of`](field@Port::truth_of)) and what its type says only some
/// give.
pub(crate) fn given_by_all(made: &Made, c: &Component) -> Vec<usize> {
    let by_some = |p: &Port| made.type_at(c).is_some_and(|t| made.types[t].1.outputs.iter().any(|o| o.name == p.name && o.given == Among::Some));
    (0..c.outputs.len()).filter(|&o| c.outputs[o].truth_of.is_none() && !by_some(&c.outputs[o])).collect()
}

/// Why an input of component `name` (`c`) of node type `t` cannot start as the input it names
/// ([`Port::starts_as`](fn@Port::starts_as)), if so: that is no other input of its type starting as
/// none itself, their type has no stored form, or another component of the type states otherwise.
fn start_misfit(made: &Made, t: &str, name: &str, c: &Component) -> Option<String> {
    c.inputs.iter().find_map(|p| {
        let said = |why: String| Some(format!("component `{name}` of node type `{t}`: its input `{}` {why}", p.name));
        let of_type = made.parts.iter().filter(|q| same_type(&q.component, c));
        let other = of_type.flat_map(|q| q.component.inputs.iter().map(move |o| (q.name, o))).find(|(_, o)| o.name == p.name && o.starts_as != p.starts_as);
        if let Some((q, o)) = other {
            let as_said = |s: Option<&str>| s.map_or("empty".to_string(), |s| format!("as `{s}`"));
            return said(format!("starts {}, and that of `{q}` starts {}", as_said(p.starts_as), as_said(o.starts_as)));
        }
        let start = p.starts_as?;
        let Some(k) = c.inputs.iter().position(|q| q.name == start && q.typed() == p.typed() && q.name != p.name) else {
            return said(format!("starts as `{start}`, which is no other input of its type"));
        };
        if c.inputs[k].starts_as.is_some() {
            return said(format!("starts as `{start}`, which starts as another itself"));
        }
        if p.stored_form().is_none() && !p.has_members() {
            return said(format!("starts as `{start}`, and values of its type cannot be handed from one input to another: it has no stored form"));
        }
        None
    })
}

/// Why an output of component `name` (`c`) of node type `t` cannot be measured against the truth of
/// the input it names ([`Port::towards`](field@Port::towards)), if so: that is no input of its type,
/// or their type states no measure of a distance.
fn towards_misfit(t: &str, name: &str, c: &Component) -> Option<String> {
    c.outputs.iter().find_map(|p| {
        let said = |why: String| Some(format!("component `{name}` of node type `{t}`: its output `{}` {why}", p.name));
        let to = p.towards?;
        if !c.inputs.iter().any(|q| q.name == to && q.typed() == p.typed()) {
            return said(format!("comes nearer to the truth of `{to}`, which is no input of its type"));
        }
        if p.stored_form().is_none_or(|s| s.measure.is_none()) {
            return said(format!("comes nearer to the truth of `{to}`, and their type states no measure to say how near"));
        }
        None
    })
}

/// Why what component `name` (`c`) states of corner cases is none its node type `t` (`ty`)
/// describes ([`NodeType::cases`]), if so, naming the case: an answer it states, or a case it covers
/// as a reference, whose knob gives none but the case's answers.
fn case_misfit(t: &str, ty: &NodeType, name: &str, c: &Component) -> Option<String> {
    let said = |why: String| Some(format!("component `{name}` of node type `{t}`: {why}"));
    let quoted = |all: Vec<&str>| if all.is_empty() { "none".to_string() } else { all.iter().map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", ") };
    let described = |case: &str| ty.cases.iter().find(|k| k.name == case);
    let undescribed = |case: &str| format!("the corner case `{case}`, which its type does not describe (described: {})", quoted(ty.cases.iter().map(|k| k.name).collect()));
    for k in &c.cases.keeps {
        let Some(case) = described(k.case) else { return said(format!("it states an answer to {}", undescribed(k.case))) };
        if !case.answered().any(|a| a == k.mode) {
            return said(format!("it states the answer `{}` to the corner case `{}`, whose answers are {}", k.mode, k.case, quoted(case.answered().collect())));
        }
    }
    for crate::Covers { case, knob } in &c.cases.covers {
        let Some(own) = described(case.name) else { return said(format!("it covers {}", undescribed(case.name))) };
        let given = c.knobs.iter().filter(|k| k.name == *knob).flat_map(|k| k.modes);
        if let Some(m) = given.chain(case.any.as_ref()).find(|m| !own.answers.iter().chain(own.any.as_ref()).any(|a| a == *m)) {
            return said(format!("it covers the corner case `{}` by the mode `{}` ({}) of its knob `{knob}`, which is none of the answers its type describes", case.name, m.name, m.value));
        }
    }
    None
}

/// [`misfit`] within its node type.
fn misfit_in_type(made: &Made, name: &str, c: &Component) -> Option<String> {
    match made.type_at(c).map(|t| &made.types[t]) {
        None => Some(format!(
            "component `{name}`, taking {} and giving {}, states no node type the library declares",
            names(c.inputs.iter().map(|p| p.category_name())),
            names(c.outputs.iter().map(|p| p.category_name()))
        )),
        Some((t, ty)) => fit(ty, c.meta).err().map(|why| format!("component `{name}`: its metadata does not fit the form of its node type `{t}`: {why}")).or_else(|| {
            (!offers_meaning(ty)).then(|| {
                format!("component `{name}` of node type `{t}`: the form of its type offers no value carrying a meaning to the checks, so no node of it is compared, nor stated unchecked by a value of the form")
            })
        }).or_else(|| port_misfit(made, t, ty, name, c)).or_else(|| start_misfit(made, t, name, c)).or_else(|| towards_misfit(t, name, c)).or_else(|| case_misfit(t, ty, name, c)).or_else(|| {
            let probe = fit(ty, c.meta).ok().flatten() == Some(Meaning::Probe);
            match c.probes {
                None if probe => Some(format!("component `{name}`: a probe stating no input it probes (`probes`)")),
                Some(i) if probe && i >= c.inputs.len() => Some(format!("component `{name}`: probes its input {i}, and has {} inputs", c.inputs.len())),
                Some(_) if !probe => Some(format!("component `{name}`: states an input it probes (`probes`), and is no probe")),
                _ => None,
            }
        }).or_else(|| {
            let stated = c.inputs.iter().chain(&c.outputs).flat_map(|p| p.within.iter().map(|w| w.region));
            stated.chain(c.cases.covers.iter().flat_map(|d| d.case.made.iter().copied())).find_map(|r| match r.takes {
                Takes::Knob(k) if !c.knobs.iter().any(|d| d.name == k) => {
                    Some(format!("component `{name}`: its region `{}` takes the value of knob `{k}`, which it does not declare", r.name))
                }
                _ => None,
            })
        }).or_else(|| {
            let free = c.cases.covers.iter().find(|d| d.case.any.is_some())?;
            match c.cases.rank {
                None => Some(format!("component `{name}` of node type `{t}`: its case `{}` can be left free, and it declares no rank giving the answers allowed", free.case.name)),
                Some(r) if !c.knobs.iter().any(|d| d.name == r.knob) => {
                    Some(format!("component `{name}` of node type `{t}`: its rank is knob `{}`, which it does not declare", r.knob))
                }
                _ => None,
            }
        }).or_else(|| {
            let ty_of = made.type_at(c)?;
            let values = subtype(ty, c.meta);
            let compared = fit(ty, c.meta).ok().flatten() == Some(Meaning::Compared) && !c.inputs.is_empty();
            if !compared || values.is_empty() {
                return None;
            }
            let references: Vec<&Part> = made.parts.iter().filter(|p| p.meaning == Some(Meaning::Reference) && p.ty == Some(ty_of)).collect();
            let undeclared = values.iter().find_map(|(f, v)| {
                let mut declared: Vec<&str> = vec![];
                for d in references.iter().filter_map(|p| subtype(ty, p.component.meta).into_iter().find(|(g, _)| g == f)?.1) {
                    if !declared.contains(&d) {
                        declared.push(d);
                    }
                }
                (!declared.contains(&(*v)?)).then(|| (f, v.unwrap_or("none"), declared))
            });
            if let Some((f, v, declared)) = undeclared {
                let declared = list(&declared);
                return Some(format!("component `{name}` of node type `{t}`: its subtype field `{f}` states `{v}`, which no reference of its type declares (declared: {declared}), so nothing would compare it"));
            }
            let referenced = references.iter().any(|p| same_subtype(made, c, &p.component));
            let stated: Vec<String> = values.iter().map(|(f, v)| format!("`{f}` `{}`", v.unwrap_or("none"))).collect();
            (!referenced).then(|| {
                format!("component `{name}` of node type `{t}`: no reference of its type states its subtype ({}), so nothing would compare it", stated.join(", "))
            })
        }).or_else(|| {
            let own = |f: &str| c.inputs.iter().chain(&c.outputs).any(|p| p.features().iter().any(|o| o.name == f));
            c.inputs.iter().find_map(|p| {
                let (part, f) = p.reads.iter().find_map(|(part, f)| f.filter(|f| !own(f.name)).map(|f| (part, f)))?;
                Some(format!(
                    "component `{name}` of node type `{t}`: its input `{}` reads the part `{part}` only with `{}`, a feature none of its ports declares",
                    p.name, f.name
                ))
            })
        }),
    }
}

fn names(t: impl Iterator<Item = String>) -> String {
    let mut t: Vec<String> = t.collect();
    t.sort();
    if t.is_empty() { "nothing".into() } else { t.join(", ") }
}

fn types<'a>(made: &Made, ends: impl IntoIterator<Item = &'a EdgeOf>) -> String {
    names(ends.into_iter().map(|e| made.edge_named(e)))
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::use_misfit;
    use crate::{ApiDecl, ApiFacts, Component, Domain, FnDecl, backend::Cache};

    thread_local! {
        /// The codes [`super::element_lacking`] made on this thread.
        pub(super) static MADE: Cell<usize> = const { Cell::new(0) };
    }

    /// A native API that fuses, `fused`: whose code a component's reading tries.
    fn fused() -> (&'static str, ApiDecl) {
        let facts = ApiFacts { native: true, shader: false, allocates: true, fuses: true, ties: &[], repeats: &[], band: u32::MAX };
        let open = crate::opener(|_| Err("never opened".into()));
        ("fused", ApiDecl { facts, reaches: Vec::new, open, cache: Cache::None("a test's"), forms: &[], combines: &[] })
    }

    /// Why a planted component with one open function `tint` and this code is refused, and how
    /// many codes its reading made.
    fn read(code: String) -> (Option<String>, usize) {
        let tint = FnDecl { apis: vec!["fused"], ..FnDecl::new("tint", Domain::Open) };
        let c = Component {
            functions: vec![tint],
            code: vec![("fused", code.leak())],
            ..Component::new("", crate::node_maker(|_| unreachable!("only read")))
        };
        MADE.set(0);
        (use_misfit(&[fused()], "planted", &c), MADE.get())
    }

    /// Code with `n` features, each naming an item of its own beside `tint` (each asked twice);
    /// with `hides`, that one names another item in the place of `tint`.
    fn featured(n: usize, hides: Option<usize>) -> String {
        let mut code = "m::{ a\n".to_string();
        for k in 0..n {
            code += &format!("$with f{k}\n, a{k}\n$else\n$end\n$with f{k}\n, b{k}\n$end\n");
        }
        match hides {
            Some(k) => code += &format!("$with f{k}\n, other\n$else\n, tint\n$end\n"),
            None => code += ", tint\n",
        }
        code + "}\n"
    }

    /// Reading a component costs two codes more than it has features, however many: no set of
    /// them is tried but none, each alone and all.
    #[test]
    fn the_codes_tried_grow_as_the_features_do() {
        for n in [1, 10, 20, 40] {
            assert_eq!(read(featured(n, None)), (None, n + 2), "{n} features");
        }
    }

    /// Code without the function where one of forty features is on is refused, naming the
    /// component, the function and the feature; so is code without it where none is.
    #[test]
    fn code_lacking_for_a_single_feature_is_refused_by_name() {
        for k in [0, 17, 39] {
            let why = read(featured(40, Some(k))).0.expect("refused");
            for said in ["component `planted`", "no element function `tint`", &format!("(met: $with f{k})")] {
                assert!(why.contains(said), "{said}: {why}");
            }
        }
        let why = read("m::{ a\n$with shine\n, tint\n$end\n}\n".into()).0.expect("refused");
        assert!(why.contains("no element function `tint`") && why.contains("(met: "), "{why}");
    }
}
