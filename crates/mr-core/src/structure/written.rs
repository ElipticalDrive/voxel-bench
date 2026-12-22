//! A graph written as the Rust program building it.
use std::{collections::BTreeSet, fmt::Write};

use super::said_by_text;
use crate::{
    Graph, UnitSpec,
    graph::{End, INPUT_PORT},
};

/// Words no variable is named by, and the structure's own name in the program.
const RESERVED: &[&str] = &[
    "s", "_", "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false", "fn", "for",
    "gen", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "self", "Self", "static",
    "struct", "super", "trait", "true", "type", "unsafe", "use", "where", "while", "abstract", "become", "box", "do", "final",
    "macro", "override", "priv", "typeof", "unsized", "virtual", "yield", "try",
];

/// A variable for the object named `name`: its name in lower case, what no variable holds as
/// `_`, a number after it where it is taken.
fn variable(name: &str, taken: &mut BTreeSet<String>) -> String {
    let word: String = name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let word = if word.starts_with(|c: char| c.is_ascii_digit()) { format!("n{word}") } else { word };
    let numbered = (2..).map(|n| format!("{word}_{n}"));
    let free = |w: &String| !RESERVED.contains(&w.as_str()) && !taken.contains(w);
    let found = std::iter::once(word.clone()).chain(numbered).find(free).expect("endless");
    taken.insert(found.clone());
    found
}

/// A value as Rust writes it: a whole number without its point.
fn value(v: f64) -> String {
    match v {
        _ if v.is_infinite() => if v > 0.0 { "f64::INFINITY" } else { "f64::NEG_INFINITY" }.into(),
        _ if v.fract() == 0.0 && v.abs() <= i32::MAX.into() && !(v == 0.0 && v.is_sign_negative()) => format!("{v}"),
        _ => format!("{v:?}"),
    }
}

/// The calls `CALL("name", value)` setting `set`, `call` with its point.
fn sets<'a>(call: &'a str, set: &'a [(String, f64)]) -> impl Iterator<Item = String> + 'a {
    set.iter().map(move |(n, v)| format!("{call}({n:?}, {})", value(*v)))
}

/// One statement: `lead`, then `calls` on it, each on its own line where one line is too long.
fn statement(out: &mut String, lead: &str, calls: &[String]) {
    let line = format!("    {lead}{};", calls.concat());
    if line.len() <= 100 {
        writeln!(out, "{line}").unwrap();
    } else {
        writeln!(out, "    {lead}\n        {};", calls.join("\n        ")).unwrap();
    }
}

/// `devices` as a list of string literals.
fn list(devices: &[String]) -> String {
    format!("&{devices:?}")
}

/// The Rust program building `graph`, headed by `description` (what it is): a module whose `program` builds it in the
/// [`Structure`](super::Structure) given. Refused where the program could not build it: a graph
/// that graph text does not say, or whose edges, nodes and outputs name what is not there.
pub fn written(graph: &Graph, description: &str) -> Result<String, String> {
    said_by_text(graph)?;
    let mut taken = BTreeSet::new();
    let mut named = |what: &str, names: Vec<&String>| -> Result<Vec<(String, String)>, String> {
        let mut all: Vec<(String, String)> = vec![];
        for name in names {
            if all.iter().any(|(n, _)| n == name) {
                return Err(format!("more than one {what} named `{name}`"));
            }
            all.push((name.clone(), variable(name, &mut taken)));
        }
        Ok(all)
    };
    let objects = graph.inputs.iter().map(|i| &i.name).chain(graph.nodes.iter().map(|n| &n.id));
    let objects = objects.chain(graph.groups.iter().map(|g| &g.name)).collect();
    let objects = named("input node, node or group", objects)?;
    let units = named("unit", graph.topology.units.iter().map(|u| &u.name).collect())?;
    let of = |all: &[(String, String)], what: &str, name: &str| {
        let found = all.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone());
        found.ok_or_else(|| format!("no {what} is named `{name}`"))
    };
    let is_input = |name: &str| graph.inputs.iter().any(|i| i.name == name);
    let is_group = |name: &str| graph.groups.iter().any(|g| g.name == name);
    let read = |end: &End| match (is_input(&end.node), end.port == INPUT_PORT) {
        (true, true) => of(&objects, "input node", &end.node),
        (true, false) => Err(format!("input node `{}` gives `{INPUT_PORT}`, not `{}`", end.node, end.port)),
        (false, true) if is_group(&end.node) => of(&objects, "group", &end.node),
        (false, _) => Ok(format!("{}.out({:?})", of(&objects, "node", &end.node)?, end.port)),
    };
    // An object nothing refers to is held by no variable.
    let ends = graph.edges.iter().flat_map(|e| [&e.from, &e.to]).chain(graph.outputs.iter().map(|o| &o.1));
    let ends = ends.chain(graph.groups.iter().flat_map(|g| &g.members).map(|m| &m.1));
    let used: BTreeSet<&str> = ends.map(|e| e.node.as_str()).collect();
    let bound = |used: bool, variable: String| if used { format!("let {variable} = ") } else { String::new() };

    let gated = graph.edges.iter().any(|e| !e.gates.is_empty());
    let mut out = String::new();
    for line in description.lines() {
        writeln!(out, "{}", format!("//! {line}").trim_end()).unwrap();
    }
    writeln!(out, "use mr_core::structure::{};\n", if gated { "{Gate, Structure}" } else { "Structure" }).unwrap();
    writeln!(out, "/// Builds it in `s`.").unwrap();
    writeln!(out, "pub fn program(s: &Structure) {{").unwrap();
    // A unit driven by one stated later is given it once every unit is there.
    let topology = &graph.topology;
    for UnitSpec { name, devices, cores, driver, .. } in topology.units.iter().filter(|u| !u.is_group()) {
        let refers = graph.nodes.iter().map(|n| &n.unit).chain(topology.units.iter().map(|u| &u.driver)).chain([&topology.default]);
        let used = refers.flatten().chain(topology.units.iter().flat_map(|u| &u.members)).any(|u| u == name) || driver.is_some();
        let lead = format!("{}s.unit({})", bound(used, of(&units, "unit", name)?), list(devices));
        let named = [format!(".named({name:?})")].into_iter();
        statement(&mut out, &lead, &named.chain(cores.map(|n| format!(".cores({n})"))).collect::<Vec<_>>());
    }
    for UnitSpec { name, driver, .. } in &topology.units {
        let Some(driver) = driver else { continue };
        statement(&mut out, &of(&units, "unit", name)?, &[format!(".driven_by({})", of(&units, "unit", driver)?)]);
    }
    for group in topology.units.iter().filter(|u| u.is_group()) {
        let members = group.members.iter().map(|m| of(&units, "unit", m)).collect::<Result<Vec<_>, _>>()?;
        let used = graph.nodes.iter().any(|n| n.unit.as_ref() == Some(&group.name));
        let lead = format!("{}s.work_group(&[{}])", bound(used, of(&units, "unit", &group.name)?), members.join(", "));
        statement(&mut out, &lead, &[format!(".named({:?})", group.name)]);
    }
    if let Some(name) = &topology.default {
        statement(&mut out, &format!("s.default_unit({})", of(&units, "unit", name)?), &[]);
    }
    for i in &graph.inputs {
        let variable = bound(used.contains(i.name.as_str()), of(&objects, "input node", &i.name)?);
        let calls: Vec<String> = [format!(".named({:?})", i.name)].into_iter().chain(sets(".field", &i.fields)).collect();
        statement(&mut out, &format!("{variable}s.input({:?})", i.ty), &calls);
    }
    for n in &graph.nodes {
        let variable = bound(used.contains(n.id.as_str()), of(&objects, "node", &n.id)?);
        let mut calls = vec![format!(".named({:?})", n.id)];
        if let Some(k) = &n.unit {
            calls.push(format!(".within({})", of(&units, "unit", k)?));
        }
        calls.extend(n.api.iter().map(|a| format!(".api({a:?})")));
        if !n.on.is_empty() {
            calls.push(format!(".on({})", list(&n.on)));
        }
        calls.extend(sets(".knob", &n.knobs));
        statement(&mut out, &format!("{variable}s.node({:?})", n.component), &calls);
    }
    // A group given one stated later is given its members once every group is there.
    let mut later = vec![];
    for (k, g) in graph.groups.iter().enumerate() {
        let variable = of(&objects, "group", &g.name)?;
        let given = |(m, from): &(String, End)| Ok(format!(".member({m:?}, {})", read(from)?));
        let members = g.members.iter().map(given).collect::<Result<Vec<String>, String>>()?;
        let waits = g.members.iter().any(|(_, from)| graph.groups[k..].iter().any(|h| h.name == from.node));
        let lead = format!("{}s.group({:?})", bound(waits || used.contains(g.name.as_str()), variable.clone()), g.ty);
        let named = format!(".named({:?})", g.name);
        if waits {
            statement(&mut out, &lead, &[named]);
            later.push((variable, members));
        } else {
            statement(&mut out, &lead, &[vec![named], members].concat());
        }
    }
    for (variable, members) in &later {
        statement(&mut out, variable, members);
    }
    for e in &graph.edges {
        if is_group(&e.to.node) {
            return Err(format!("edge {} -> {}: a group reads nothing: its members are given where it is stated", e.from, e.to));
        }
        if is_input(&e.to.node) {
            return Err(format!("edge {} -> {}: an input node reads nothing", e.from, e.to));
        }
        let lead = format!("{}.read({:?}, {})", of(&objects, "node", &e.to.node)?, e.to.port, read(&e.from)?);
        let marks = [
            (e.fuse == Some(true), ".fuse()"),
            (e.fuse == Some(false), ".apart()"),
            (e.iterated, ".iterated()"),
            (e.late, ".late()"),
            (e.asynchronous, ".asynchronous()"),
        ];
        let mut calls: Vec<String> = marks.iter().filter(|m| m.0).map(|m| m.1.to_string()).collect();
        calls.extend(sets(".knob", &e.knobs));
        calls.extend(e.observe.iter().map(|n| format!(".observe({n:?})")));
        calls.extend(e.gates.iter().map(|g| format!(".gate(Gate::default(){})", sets(".knob", &g.knobs).collect::<String>())));
        statement(&mut out, &lead, &calls);
    }
    for (name, end) in &graph.outputs {
        statement(&mut out, &format!("s.output({})", read(end)?), &[format!(".named({name:?})")]);
    }
    writeln!(out, "}}").unwrap();
    Ok(out)
}
