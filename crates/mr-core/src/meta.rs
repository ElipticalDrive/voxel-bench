//! What a node is within its node type: the type a component states, among the library's declared
//! ones ([`NodeType`]), its ports and metadata checked against what the type declares,
//! and the meaning to the checks its values carry ([`Meaning`]). Nothing here knows a value or
//! a field by name: a type's form says what each value means.
use std::any::TypeId;
use std::borrow::Cow;
use std::sync::Arc;

use crate::{Among, ApiDecl, CheckedBy, Component, EdgeOf, BuiltStructure, Library, Meaning, MetaField, Need, NodeType, Port, Takes, model::declared_twice};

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
        let mut made = Made { identity, types, parts: vec![] };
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
    let named = |t: usize| made.types[t].1.inputs.iter().any(|i| i.name == port && i.had == Among::Some);
    !c.inputs.iter().any(|i| i.name == port) && made.type_at(c).is_some_and(named)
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
/// reference of its type states ([`subtype`]), a node type without an identity, one listed twice, a
/// declared check of a source's type that is none ([`checks`]), an input starting as none that can
/// give it its value, or as another of its type's components does not
/// ([`Port::starts_as`](fn@Port::starts_as)), a component compared that two
/// references judge equally, two probes of one edge type ([`undecided`]), two knobs of one name in
/// one declaration, of a component, an edge type, an edge's timing, a gate or the options
/// ([`crate::model::declared_twice`]).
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
    out.extend(made.parts.iter().filter_map(|p| misfit(&made, lib.apis(), p.name, &p.component).or_else(|| undecided(lib, &made, p.name, &p.component))));
    let options = crate::Options::KNOBS.iter().map(|o| &o.knob);
    out.extend(declared_twice("an asynchronous edge", crate::asynchronous::KNOBS));
    out.extend(declared_twice("a gate", crate::gate::KNOBS));
    out.extend(declared_twice("the set of compile options", options));
    let mut seen = vec![];
    for p in made.parts.iter().flat_map(|p| p.component.inputs.iter().chain(&p.component.outputs)) {
        input_knobs_twice(p, &mut seen, &mut out);
    }
    out
}

/// Why the knobs an input node of `port`'s type holds, and one of each of its members' types, are
/// refused ([`declared_twice`]), each type once (those met: `seen`).
fn input_knobs_twice(port: &Port, seen: &mut Vec<TypeId>, out: &mut Vec<String>) {
    if seen.contains(&port.ty) {
        return;
    }
    seen.push(port.ty);
    out.extend(declared_twice(&format!("edge type `{}`", port.category_name()), crate::input::declared(port).map(|k| &k.knob)));
    if let Some(parts) = port.parts.as_ref().filter(|p| p.members) {
        (0..parts.parts.len()).for_each(|k| input_knobs_twice(&port.member(k), seen, out));
    }
}

/// What is wrong with the groups of inputs node type `t` (named `name`) states to be of the same
/// data ([`NodeType::same`]): a name that is no input of it, an input named twice, a group of
/// fewer than two.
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
            if named.contains(i) {
                wrong.push(format!("{said}, but names `{i}` twice: an input stands in one group, once"));
            }
            named.push(i);
        }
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
    misfit(&made, lib.apis(), name, c).or_else(|| {
        let (t, ty) = &made.types[made.type_at(c)?];
        let why = checks(&made, t, ty).1.into_iter().next();
        why.map(|why| format!("component `{name}`: {why}")).or_else(|| undecided(lib, &made, name, c))
    })
}

/// Why component `name` (`c`) does not fit the library's node types (the type it states, its ports
/// not the type's, its metadata not fitting the form, or the form offering no value carrying a
/// meaning), or a region it states names a knob it does not declare, or a case it leaves free has
/// no rank ([`crate::Cases::rank`]), or it reads a part only with a feature none of its ports
/// declares, or it names an API wrongly ([`api_misfit`]), or it declares two knobs of one name, if so.
fn misfit(made: &Made, apis: &[(&'static str, ApiDecl)], name: &str, c: &Component) -> Option<String> {
    api_misfit(apis, name, c)
        .or_else(|| narrow_misfit(apis, name, c))
        .or_else(|| use_misfit(apis, name, c))
        .or_else(|| declared_twice(&format!("component `{name}`"), &c.knobs))
        .or_else(|| misfit_in_type(made, name, c))
}

/// Why component `name` (`c`) has a port of a type with parts that states no `narrow` (of a
/// value) or `to` (of an element, a fused writer's computed in place) in its code for a native API that fuses ([`ApiFacts::fuses`](crate::ApiFacts::fuses)), if it has one: the API's
/// builds narrow a value to the parts its reader takes, which only the type can do. A type of
/// members is never held whole, so nothing narrows it.
fn narrow_misfit(apis: &[(&'static str, ApiDecl)], name: &str, c: &Component) -> Option<String> {
    let parted = c.inputs.iter().chain(&c.outputs).filter(|p| p.parts.as_ref().is_some_and(|q| !q.members));
    apis.iter().filter(|(_, d)| d.facts.native && d.facts.fuses).find_map(|(api, _)| {
        parted.clone().find_map(|p| {
            let states = |item| p.all_code().filter(|(a, _)| a == api).any(|(_, code)| crate::code_item(Some(code), item).is_some());
            let (item, what) = ["narrow", "to"].into_iter().zip(["a value", "an element computed in place"]).find(|(i, _)| !states(i))?;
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
/// `name` under some choice of its lines (`$if`, `$with`, `$holds`), if it does: every
/// combination of the conditions that can change the item named is made, each condition once
/// however many lines ask it ([`free_conditions`]); past [`FREE_CONDITIONS`] of them, the code is
/// refused, naming them.
fn element_lacking(code: &str, name: &str) -> Option<String> {
    let free = free_conditions(code);
    if free.len() > FREE_CONDITIONS {
        return Some(format!(
            "its code has {} conditions that can change its element function `{name}` ({}), past the {FREE_CONDITIONS} its check tries together",
            free.len(),
            free.join(", ")
        ));
    }
    (0..1u32 << free.len()).find_map(|on| {
        // The k-th free condition holds where bit k of `on` is set; any other is not met.
        let met = |cond: String| free.iter().position(|c| *c == cond).is_some_and(|k| on >> k & 1 == 1);
        let made = crate::chosen(
            code,
            |i, n| met(format!("$if {i}.{n}")),
            |f| met(format!("$with {f}")),
            |p, x| met(format!("$holds {p}.{x}")),
            |_| None,
        );
        match made {
            Err(why) => Some(format!("its code chooses wrongly: {why}")),
            Ok(made) if crate::code_item(Some(made.trim()), name).is_none() => {
                let held = free.iter().enumerate().filter(|(k, _)| on >> k & 1 == 1).map(|(_, c)| c.clone());
                Some(format!("its code states no element function `{name}` where its choices are made so (met: {})", names(held)))
            }
            Ok(_) => None,
        }
    })
}

/// The most conditions [`element_lacking`] tries together: `2^FREE_CONDITIONS` codes made.
const FREE_CONDITIONS: usize = 16;

/// The conditions of `code`'s choices (`$if INPUT.NAME`, `$with FEATURE`, `$holds PORT.PART`,
/// each as its line states it, trimmed) that can change the item it names
/// ([`code_item`](crate::code_item)), each once, in line order. A choice cannot (and its
/// condition is left out where every choice asking it is such a one) when it holds no choice
/// inside, neither of its texts holds a brace, and either it stands in the module's path, both
/// its texts segments of it (`::a::b`), or inside the angle brackets of a name, both its texts
/// changing their depth alike and never closing those it stands in: neither then changes the
/// module, where the names part, nor the last segment of any name. Where the text outside
/// the choices does not end inside the names at depth zero, every condition can.
fn free_conditions(code: &str) -> Vec<String> {
    /// A choice open: its condition, its texts (whitespace dropped), whether in its `$else`
    /// part, whether a choice stands inside it.
    struct Open {
        cond: String,
        texts: [String; 2],
        other: bool,
        inner: bool,
    }
    // Where the text outside the choices stands: inside the names (past the first `::{`) and its
    // depth in angle brackets there, unknown past a choice changing them; the last two
    // characters of that text, past a choice none.
    let mut at: Option<(bool, i32)> = Some((false, 0));
    let mut tail = String::new();
    let (mut all, mut free): (Vec<String>, Vec<String>) = (vec![], vec![]);
    let mut open: Vec<Open> = vec![];
    let walk = |(mut names, mut d): (bool, i32), text: &str, tail: &mut String| {
        for c in text.chars() {
            if !names {
                names = c == '{' && tail.ends_with("::");
            } else if c == '<' {
                d += 1;
            } else if c == '>' {
                d -= 1;
            }
            tail.push(c);
            if tail.len() > 2 {
                tail.remove(0);
            }
        }
        (names, d)
    };
    // Of a text: its change of depth and its least depth on the way (from zero).
    let depth = |t: &str| {
        t.chars().fold((0, 0), |(d, least), c| match c {
            '<' => (d + 1, least),
            '>' => (d - 1, least.min(d - 1)),
            _ => (d, least),
        })
    };
    for line in code.lines() {
        let t = line.trim();
        let cond = ["$if ", "$with ", "$holds "].iter().find_map(|c| t.strip_prefix(c).map(|r| format!("{c}{}", r.trim())));
        if let Some(cond) = cond {
            if !all.contains(&cond) {
                all.push(cond.clone());
            }
            open.iter_mut().for_each(|o| o.inner = true);
            open.push(Open { cond, texts: Default::default(), other: false, inner: false });
        } else if t == "$else" {
            // A misplaced `$else` or `$end` is `chosen`'s to refuse.
            if let Some(o) = open.last_mut() {
                o.other = true;
            }
        } else if t == "$end" {
            let Some(o) = open.pop() else { continue };
            if !open.is_empty() {
                free.push(o.cond);
                continue;
            }
            let braced = o.texts.iter().any(|t| t.contains(['{', '}']));
            let [a, b] = [depth(&o.texts[0]), depth(&o.texts[1])];
            let neutral = !o.inner
                && !braced
                && match at {
                    Some((false, _)) => o.texts.iter().all(|t| {
                        t.starts_with("::") && t.ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
                    }),
                    Some((true, d)) => a.0 == b.0 && d + a.1 >= 1 && d + b.1 >= 1,
                    None => false,
                };
            if !neutral {
                free.push(o.cond);
            }
            at = match at {
                Some((names, d)) if !o.inner && !braced && (!names || a.0 == b.0) => Some((names, if names { d + a.0 } else { d })),
                _ => None,
            };
            tail.clear();
        } else if let Some(o) = open.last_mut() {
            o.texts[o.other as usize].extend(t.split_whitespace());
        } else if let Some(a) = at {
            at = Some(walk(a, &t.split_whitespace().collect::<String>(), &mut tail));
        }
    }
    if at != Some((true, 0)) {
        return all;
    }
    all.into_iter().filter(|c| free.contains(c)).collect()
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
/// none itself, their type has no stored form or gives parts on demand (which the two may hold
/// differently), a function reads the one and not the other, or another component of the type
/// states otherwise.
fn start_misfit(made: &Made, t: &str, name: &str, c: &Component) -> Option<String> {
    c.inputs.iter().enumerate().find_map(|(i, p)| {
        let said = |why: String| Some(format!("component `{name}` of node type `{t}`: its input `{}` {why}", p.name));
        let of_type = made.parts.iter().filter(|q| same_type(&q.component, c));
        let other = of_type.flat_map(|q| q.component.inputs.iter().map(move |o| (q.name, o))).find(|(_, o)| o.name == p.name && o.starts_as != p.starts_as);
        if let Some((q, o)) = other {
            let as_said = |s: Option<&str>| s.map_or("empty".to_string(), |s| format!("as `{s}`"));
            return said(format!("starts {} over a late edge, and that of `{q}` starts {}", as_said(p.starts_as), as_said(o.starts_as)));
        }
        let start = p.starts_as?;
        let Some(k) = c.inputs.iter().position(|q| q.name == start && q.typed() == p.typed() && q.name != p.name) else {
            return said(format!("starts as `{start}`, which is no other input of its type"));
        };
        if c.inputs[k].starts_as.is_some() {
            return said(format!("starts as `{start}`, which starts as another itself"));
        }
        if p.stored_form().is_none() || p.parts.is_some() {
            return said(format!("starts as `{start}`, and values of its type cannot be handed from one input to another: it has no stored form, or gives parts on demand"));
        }
        let f = c.functions.iter().find(|f| f.reads_input(i) && !f.reads_input(k))?;
        said(format!("starts as `{start}`, which the function `{}` reading it does not read", f.name))
    })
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
        }).or_else(|| port_misfit(made, t, ty, name, c)).or_else(|| start_misfit(made, t, name, c)).or_else(|| {
            let probe = fit(ty, c.meta).ok().flatten() == Some(Meaning::Probe);
            match c.probes {
                None if probe => Some(format!("component `{name}`: a probe stating no input it probes (`probes`)")),
                Some(i) if probe && i >= c.inputs.len() => Some(format!("component `{name}`: probes its input {i}, and has {} inputs", c.inputs.len())),
                Some(_) if !probe => Some(format!("component `{name}`: states an input it probes (`probes`), and is no probe")),
                _ => None,
            }
        }).or_else(|| {
            let stated = c.inputs.iter().chain(&c.outputs).flat_map(|p| p.within.iter().map(|w| w.region));
            stated.chain(c.cases.decides.iter().flat_map(|d| d.made.iter().copied())).find_map(|r| match r.takes {
                Takes::Knob(k) if !c.knobs.iter().any(|d| d.name == k) => {
                    Some(format!("component `{name}`: its region `{}` takes the value of knob `{k}`, which it does not declare", r.name))
                }
                _ => None,
            })
        }).or_else(|| {
            let free = c.cases.decides.iter().find(|d| d.any.is_some())?;
            match c.cases.rank {
                None => Some(format!("component `{name}` of node type `{t}`: its case `{}` can be left free, and it declares no rank giving the answers allowed", free.knob)),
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
    use super::element_lacking;

    /// `n` choices by `$holds` inside the angle brackets of a name, each naming a part or
    /// skipping it, as the code choosing a set of parts writes them; then `after`.
    fn holding(n: usize, after: &str) -> String {
        let mut code = "m::{Holds::<\n".to_string();
        for k in 0..n {
            code += &format!("$holds hits.p{k}\n::Has<::P{k},\n$else\n::Skip<\n$end\n");
        }
        code + "::Nil" + &">".repeat(n + 1) + after
    }

    /// Choices that cannot change the item named are not tried: twenty of them, and the one
    /// that can, which hides the name where its condition holds, is found (before, past the
    /// sixteenth choice line none was tried, so it was not).
    #[test]
    fn choices_that_cannot_change_the_item_are_not_tried() {
        let good = holding(20, "\n::tint}\n");
        assert_eq!(element_lacking(&good, "tint"), None);
        let hidden = holding(20, "\n$with shine\n::other\n$else\n::tint\n$end\n}\n");
        let why = element_lacking(&hidden, "tint").expect("the name hidden with shine is found");
        assert!(why.contains("$with shine"), "{why}");
    }

    /// Each feature's segments of the module's path are not tried; a condition asked by several
    /// lines is one.
    #[test]
    fn a_condition_is_tried_once_and_path_segments_not_at_all() {
        let mut code = "m::holds\n".to_string();
        for k in 0..20 {
            code += &format!("$with f{k}\n::f{k}::on\n$else\n::f{k}::off\n$end\n");
        }
        assert_eq!(element_lacking(&(code.clone() + "::{tint}\n"), "tint"), None);
        let twice = "m::{\n$with a\nb, tint\n$else\nb\n$end\n$with a\n\n$else\n, tint\n$end\n}\n";
        assert_eq!(element_lacking(twice, "tint"), None);
    }

    /// Past the conditions the check tries together, the code is refused, naming them.
    #[test]
    fn too_many_conditions_are_refused_by_name() {
        let mut code = "m::{tint".to_string();
        for k in 0..17 {
            code += &format!("\n$with f{k}\n, a{k}\n$else\n$end");
        }
        let why = element_lacking(&(code + "\n}\n"), "tint").expect("refused");
        assert!(why.contains("17 conditions") && why.contains("$with f16"), "{why}");
    }
}
