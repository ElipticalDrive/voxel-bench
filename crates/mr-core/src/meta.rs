//! What a node is within its node type: the type found from a component's ports among the
//! library's declared node types ([`NodeType`]), its metadata checked against the type's form,
//! and the meaning to the checks its values carry ([`Meaning`]). Nothing here knows a value or
//! a field by name: a type's form says what each value means.
use std::any::TypeId;

use crate::{Component, Library, Meaning, NodeType};

/// Sorted types.
fn sorted(t: impl Iterator<Item = TypeId>) -> Vec<TypeId> {
    let mut t: Vec<TypeId> = t.collect();
    t.sort();
    t
}

/// Whether `c`'s ports take and give exactly what `t` declares (port names and order aside).
pub(crate) fn fits_ports(t: &NodeType, c: &Component) -> bool {
    sorted(t.inputs.iter().map(|e| e.ty)) == sorted(c.inputs.iter().map(|p| p.ty)) && sorted(t.outputs.iter().map(|e| e.ty)) == sorted(c.outputs.iter().map(|p| p.ty))
}

/// The node type of `c`, found from its ports: the declared type of the library taking and
/// giving what it does.
pub fn type_of(lib: &Library, c: &Component) -> Option<(&'static str, NodeType)> {
    lib.types.iter().map(|(n, f)| (*n, f())).find(|(_, t)| fits_ports(t, c))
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
            let m = types.iter().find(|(_, t)| fits_ports(t, &c)).and_then(|(_, t)| fit(t, c.meta).ok().flatten());
            (*n, c, m)
        })
        .collect()
}

/// What the library refuses, each in plain words: a component whose ports match no declared
/// node type, one whose metadata does not fit its type's form, two node types declaring the
/// same edge types (a type is declared in one place).
pub fn refused(lib: &Library) -> Vec<String> {
    let types: Vec<(&'static str, NodeType)> = lib.types.iter().map(|(n, f)| (*n, f())).collect();
    let mut out = vec![];
    for (i, (a, t)) in types.iter().enumerate() {
        for (b, u) in &types[i + 1..] {
            let same = sorted(t.inputs.iter().map(|e| e.ty)) == sorted(u.inputs.iter().map(|e| e.ty)) && sorted(t.outputs.iter().map(|e| e.ty)) == sorted(u.outputs.iter().map(|e| e.ty));
            if same {
                out.push(format!("node types `{a}` and `{b}` both declare what nodes taking {} and giving {} are: a node type is declared in one place", names(t.inputs.iter().map(|e| e.ty_name)), names(t.outputs.iter().map(|e| e.ty_name))));
            }
        }
    }
    out.extend(lib.components.iter().filter_map(|(name, f)| refusal(lib, name, &f())));
    out
}

/// Why the library refuses component `name` (`c`), if it does: its ports match no declared node
/// type, or its metadata does not fit its type's form.
pub fn refusal(lib: &Library, name: &str, c: &Component) -> Option<String> {
    match type_of(lib, c) {
        None => Some(format!(
            "component `{name}` takes {} and gives {}: no node type of the library declares nodes taking and giving that",
            names(c.inputs.iter().map(|p| p.ty_name)),
            names(c.outputs.iter().map(|p| p.ty_name))
        )),
        Some((t, ty)) => fit(&ty, c.meta).err().map(|why| format!("component `{name}`: its metadata does not fit the form of its node type `{t}`: {why}")),
    }
}

fn names<'a>(t: impl Iterator<Item = &'a str>) -> String {
    let mut t: Vec<&str> = t.collect();
    t.sort();
    if t.is_empty() { "nothing".into() } else { t.join(", ") }
}
