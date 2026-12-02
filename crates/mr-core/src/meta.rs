//! What a node is within its node type: the type found from a component's ports among the
//! library's declared node types ([`NodeType`]), its metadata checked against the type's form,
//! and the meaning to the checks its values carry ([`Meaning`]). Nothing here knows a value or
//! a field by name: a type's form says what each value means.
use std::any::TypeId;

use crate::{Component, EdgeOf, Library, Meaning, NodeType, Takes};

/// Sorted types.
fn sorted(t: impl Iterator<Item = TypeId>) -> Vec<TypeId> {
    let mut t: Vec<TypeId> = t.collect();
    t.sort();
    t
}

/// Whether `c`'s ports take and give exactly what is declared (port names and order aside).
fn fits(inputs: &[EdgeOf], outputs: &[EdgeOf], c: &Component) -> bool {
    sorted(inputs.iter().map(|e| e.ty)) == sorted(c.inputs.iter().map(|p| p.ty)) && sorted(outputs.iter().map(|e| e.ty)) == sorted(c.outputs.iter().map(|p| p.ty))
}

/// The node type of `c`, found from its ports: the declared type of the library taking and
/// giving what it does.
pub fn type_of(lib: &Library, c: &Component) -> Option<(&'static str, NodeType)> {
    lib.types.iter().map(|(n, f)| (*n, f())).find(|(_, t)| fits(&t.inputs, &t.outputs, c))
}

/// The meaning `meta` carries under `t`'s form, or why it does not fit the form: every field of
/// the form stated once with a value it allows, no other field, at most one value carrying a
/// meaning.
pub fn fit(t: &NodeType, meta: &[(&'static str, &'static str)]) -> Result<Option<Meaning>, String> {
    let mut meaning = None;
    for (field, value) in meta {
        let Some(f) = t.form.iter().find(|f| f.name == *field) else {
            let known: Vec<&str> = t.form.iter().map(|f| f.name).collect();
            return Err(format!("its type has no field `{field}` (its fields: {})", list(&known)));
        };
        if meta.iter().filter(|(g, _)| g == field).count() > 1 {
            return Err(format!("it states field `{field}` more than once"));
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

fn list(names: &[&str]) -> String {
    if names.is_empty() { "none".into() } else { names.join(", ") }
}

/// What `c` is to the checks: the meaning its metadata carries under its type's form. None where
/// it carries none, or where it is refused ([`refused`]).
pub fn meaning(lib: &Library, c: &Component) -> Option<Meaning> {
    let (_, t) = type_of(lib, c)?;
    fit(&t, c.meta).ok().flatten()
}

/// Every component of the library with its name and meaning ([`meaning`]).
pub fn meanings(lib: &Library) -> Vec<(&'static str, Component, Option<Meaning>)> {
    let types: Vec<(&'static str, NodeType)> = lib.types.iter().map(|(n, f)| (*n, f())).collect();
    lib.components
        .iter()
        .map(|(n, f)| {
            let c = f();
            let m = types.iter().find(|(_, t)| fits(&t.inputs, &t.outputs, &c)).and_then(|(_, t)| fit(t, c.meta).ok().flatten());
            (*n, c, m)
        })
        .collect()
}

/// What checks the contract of a source's type `t` (named `name`): the references of the node
/// types it declares ([`NodeType::checked_by`]), in the library's order, and what is wrong with
/// each declaration that gives none.
pub(crate) fn checks(lib: &Library, name: &str, t: &NodeType) -> (Vec<&'static str>, Vec<String>) {
    if t.checked_by.is_empty() {
        return (vec![], vec![]);
    }
    let mut wrong = vec![];
    let mut of = vec![];
    let parts = meanings(lib);
    let references: Vec<_> = parts.iter().filter(|(_, _, m)| *m == Some(Meaning::Reference)).collect();
    for d in &t.checked_by {
        let said = format!("node type `{name}` declares it is checked by nodes taking {} and giving {}", types(&d.inputs), types(&d.outputs));
        if !t.inputs.is_empty() {
            wrong.push(format!("{said}, but it takes {}: only a source's type declares that", types(&t.inputs)));
        } else if sorted(d.inputs.iter().map(|e| e.ty)) != sorted(t.outputs.iter().map(|e| e.ty)) {
            wrong.push(format!("{said}, but its nodes give {}: what checks them takes exactly that", types(&t.outputs)));
        } else if !references.iter().any(|(_, r, _)| fits(&d.inputs, &d.outputs, r)) {
            wrong.push(format!("{said}: the library has no reference taking and giving that"));
        } else {
            of.push(d);
        }
    }
    let found = references.iter().filter(|(_, r, _)| of.iter().any(|d| fits(&d.inputs, &d.outputs, r))).map(|(n, _, _)| *n).collect();
    (found, wrong)
}

/// What the library refuses, each in plain words: a component whose ports match no declared
/// node type, one whose metadata does not fit its type's form, one reading a part only with a
/// feature that is none of its own, two node types declaring the
/// same edge types (a type is declared in one place), a declared check of a source's type that
/// is none ([`checks`]).
pub fn refused(lib: &Library) -> Vec<String> {
    let types: Vec<(&'static str, NodeType)> = lib.types.iter().map(|(n, f)| (*n, f())).collect();
    let mut out = vec![];
    for (i, (a, t)) in types.iter().enumerate() {
        for (b, u) in &types[i + 1..] {
            let same = sorted(t.inputs.iter().map(|e| e.ty)) == sorted(u.inputs.iter().map(|e| e.ty)) && sorted(t.outputs.iter().map(|e| e.ty)) == sorted(u.outputs.iter().map(|e| e.ty));
            if same {
                out.push(format!("node types `{a}` and `{b}` both declare what nodes taking {} and giving {} are: a node type is declared in one place", self::types(&t.inputs), self::types(&t.outputs)));
            }
        }
    }
    out.extend(types.iter().flat_map(|(n, t)| checks(lib, n, t).1));
    out.extend(lib.components.iter().filter_map(|(name, f)| misfit(lib, name, &f())));
    out
}

/// Why the library refuses component `name` (`c`), if it does: its ports match no declared node
/// type, its metadata does not fit its type's form, it reads a part only with a feature none of
/// its ports exists only with, or its type declares a check that is none.
pub fn refusal(lib: &Library, name: &str, c: &Component) -> Option<String> {
    misfit(lib, name, c).or_else(|| {
        let (t, ty) = type_of(lib, c)?;
        let why = checks(lib, t, &ty).1.into_iter().next()?;
        Some(format!("component `{name}`: {why}"))
    })
}

/// Why component `name` (`c`) does not fit the library's node types, or a region it states names
/// a knob it does not declare, or a case it leaves free has no rank ([`crate::Cases::rank`]), or
/// it reads a part only with a feature none of its ports exists only with, if so.
fn misfit(lib: &Library, name: &str, c: &Component) -> Option<String> {
    match type_of(lib, c) {
        None => Some(format!(
            "component `{name}` takes {} and gives {}: no node type of the library declares nodes taking and giving that",
            names(c.inputs.iter().map(|p| p.ty_name)),
            names(c.outputs.iter().map(|p| p.ty_name))
        )),
        Some((t, ty)) => fit(&ty, c.meta).err().map(|why| format!("component `{name}`: its metadata does not fit the form of its node type `{t}`: {why}")).or_else(|| {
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
            let own = |f: &str| c.inputs.iter().chain(&c.outputs).any(|p| p.only_with.iter().any(|o| o.name == f));
            c.inputs.iter().find_map(|p| {
                let (part, f) = p.reads.iter().find_map(|(part, f)| f.filter(|f| !own(f.name)).map(|f| (part, f)))?;
                Some(format!(
                    "component `{name}` of node type `{t}`: its input `{}` reads the part `{part}` only with `{}`, a feature none of its ports exists only with",
                    p.name, f.name
                ))
            })
        }),
    }
}

fn names<'a>(t: impl Iterator<Item = &'a str>) -> String {
    let mut t: Vec<&str> = t.collect();
    t.sort();
    if t.is_empty() { "nothing".into() } else { t.join(", ") }
}

fn types(ends: &[EdgeOf]) -> String {
    names(ends.iter().map(|e| e.ty_name))
}
