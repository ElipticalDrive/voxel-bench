//! A structure written as the Rust program building it.
use std::{collections::{BTreeMap, BTreeSet}, fmt::Write};

use super::{RENDERER, named_well};
use crate::{
    BuiltStructure, UnitSpec,
    structure::{End, INPUT_PORT},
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
        _ if v.is_nan() => "f64::NAN".into(),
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
    let line = format!("        {lead}{};", calls.concat());
    if line.len() <= 100 {
        writeln!(out, "{line}").unwrap();
    } else {
        writeln!(out, "        {lead}\n            {};", calls.join("\n            ")).unwrap();
    }
}

/// The `use` of `values` of `module`, on more lines where one is too long.
fn import(module: &str, values: &[&str]) -> String {
    if let [value] = values {
        return format!("use {module}::{value};");
    }
    let line = format!("use {module}::{{{}}};", values.join(", "));
    if line.len() <= 100 {
        return line;
    }
    let mut lines = vec![String::from("   ")];
    for value in values {
        if lines.last().is_some_and(|l| l.len() + value.len() + 2 > 100) {
            lines.push("   ".into());
        }
        write!(lines.last_mut().expect("one is there"), " {value},").unwrap();
    }
    format!("use {module}::{{\n{}\n}};", lines.join("\n"))
}

/// `devices` as a list of string literals.
fn list(devices: &[String]) -> String {
    format!("&{devices:?}")
}

/// A component as the Rust value a program places ([`Structure::add`](super::Structure::add)).
pub struct Typed {
    /// The value's path, in a module.
    pub path: String,
    /// The inputs its node type names: methods of the placed node.
    pub inputs: Vec<&'static str>,
    /// The outputs its node type names: fields of the placed node.
    pub outputs: Vec<&'static str>,
}

/// The Rust program building `structure`, headed by `description` (what it is): a module whose struct [`RENDERER`] builds it in the
/// [`Structure`](super::Structure) given ([`Build`](super::Build)). Refused where no program could build it: a structure
/// holding what only the system sets, a name that is none, an edge marked twice, or edges, nodes
/// and outputs naming what is not there. A node is placed as the Rust value `typed` gives of its
/// component's name, by that name where it gives none or its type names no output read of it.
pub fn written(structure: &BuiltStructure, description: &str, typed: impl Fn(&str) -> Option<Typed>) -> Result<String, String> {
    // Every field named: one added is either written below or the system's.
    let BuiltStructure { topology, inputs, nodes, groups, edges, outputs, without, held, asked, given, opened, stated, gated, refused, checked, unoffered, places: _ } = structure;
    let set = [!without.is_empty(), !held.is_empty(), !asked.is_empty(), given.is_some(), !opened.is_empty(), !stated.is_empty(), !gated.is_empty(), !refused.is_empty(), *checked, !unoffered.is_empty()];
    let holding = edges.iter().flat_map(|e| &e.gates).any(|g| g.holds.is_some());
    if set.contains(&true) || holding || inputs.iter().any(|i| !i.knobs.is_empty()) {
        return Err("it holds what only the system sets".into());
    }
    let mut taken = BTreeSet::new();
    let mut named = |what: &str, names: Vec<&String>| -> Result<Vec<(String, String)>, String> {
        let mut all: Vec<(String, String)> = vec![];
        for name in names {
            named_well(what, name)?;
            if all.iter().any(|(n, _)| n == name) {
                return Err(format!("more than one {what} named `{name}`"));
            }
            all.push((name.clone(), variable(name, &mut taken)));
        }
        Ok(all)
    };
    let objects = inputs.iter().map(|i| &i.name).chain(nodes.iter().map(|n| &n.id));
    let objects = objects.chain(groups.iter().map(|g| &g.name)).collect();
    let objects = named("input node, node or group", objects)?;
    let units = named("unit", topology.units.iter().map(|u| &u.name).collect())?;
    let of = |all: &[(String, String)], what: &str, name: &str| {
        let found = all.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone());
        found.ok_or_else(|| format!("no {what} is named `{name}`"))
    };
    let is_input = |name: &str| inputs.iter().any(|i| i.name == name);
    let is_group = |name: &str| groups.iter().any(|g| g.name == name);
    let given = || edges.iter().map(|e| &e.from).chain(outputs.iter().map(|o| &o.1)).chain(groups.iter().flat_map(|g| &g.members).map(|m| &m.1));
    let names_all_read = |id: &str, t: &Typed| given().filter(|e| e.node == id).all(|e| t.outputs.contains(&e.port.as_str()));
    let placed: BTreeMap<&str, Typed> = nodes
        .iter()
        .filter_map(|n| Some((n.id.as_str(), typed(&n.component).filter(|t| names_all_read(&n.id, t))?)))
        .collect();
    let read = |end: &End| match (is_input(&end.node), end.port == INPUT_PORT) {
        (true, true) => of(&objects, "input node", &end.node),
        (true, false) => Err(format!("input node `{}` gives `{INPUT_PORT}`, not `{}`", end.node, end.port)),
        (false, true) if is_group(&end.node) => of(&objects, "group", &end.node),
        (false, _) if placed.contains_key(end.node.as_str()) => Ok(format!("{}.{}", of(&objects, "node", &end.node)?, end.port)),
        (false, _) => Ok(format!("{}.out({:?})", of(&objects, "node", &end.node)?, end.port)),
    };
    // An object nothing refers to is held by no variable.
    let used: BTreeSet<&str> = given().chain(edges.iter().map(|e| &e.to)).map(|e| e.node.as_str()).collect();
    let bound = |used: bool, variable: String| if used { format!("let {variable} = ") } else { String::new() };

    let gated = edges.iter().any(|e| !e.gates.is_empty());
    let mut out = String::new();
    for line in description.lines() {
        writeln!(out, "{}", format!("//! {line}").trim_end()).unwrap();
    }
    writeln!(out, "use mr_core::structure::{{Build, {}Structure}};", if gated { "Gate, " } else { "" }).unwrap();
    let mut values: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (module, value) in placed.values().filter_map(|t| t.path.rsplit_once("::")) {
        values.entry(module).or_default().insert(value);
    }
    for (module, values) in values {
        writeln!(out, "{}", import(module, &values.into_iter().collect::<Vec<_>>())).unwrap();
    }
    writeln!(out).unwrap();
    writeln!(out, "/// The renderer.\n#[derive(Default)]\npub struct {RENDERER};\n").unwrap();
    writeln!(out, "impl Build for {RENDERER} {{\n    /// Builds it in `s`.\n    fn build(&self, s: &Structure) {{").unwrap();
    // A unit driven by one stated later is given it once every unit is there.
    for UnitSpec { name, machine, devices, cores, driver, .. } in topology.units.iter().filter(|u| !u.is_group()) {
        let refers = nodes.iter().map(|n| &n.unit).chain(topology.units.iter().map(|u| &u.driver)).chain([&topology.default]);
        let refers = refers.flatten().chain(topology.fallbacks.iter().map(|f| &f.unit));
        let used = refers.chain(topology.units.iter().flat_map(|u| &u.members)).any(|u| u == name) || driver.is_some();
        let lead = format!("{}s.unit({})", bound(used, of(&units, "unit", name)?), list(devices));
        let calls = [format!(".named({name:?})")].into_iter().chain(cores.map(|n| format!(".cores({n})")));
        statement(&mut out, &lead, &calls.chain(machine.far().map(|m| format!(".on_machine({m:?})"))).collect::<Vec<_>>());
    }
    for UnitSpec { name, driver, .. } in &topology.units {
        let Some(driver) = driver else { continue };
        statement(&mut out, &of(&units, "unit", name)?, &[format!(".driven_by({})", of(&units, "unit", driver)?)]);
    }
    for group in topology.units.iter().filter(|u| u.is_group()) {
        let members = group.members.iter().map(|m| of(&units, "unit", m)).collect::<Result<Vec<_>, _>>()?;
        let used = nodes.iter().any(|n| n.unit.as_ref() == Some(&group.name));
        let lead = format!("{}s.work_group(&[{}])", bound(used, of(&units, "unit", &group.name)?), members.join(", "));
        statement(&mut out, &lead, &[format!(".named({:?})", group.name)]);
    }
    if let Some(name) = &topology.default {
        statement(&mut out, &format!("s.default_unit({})", of(&units, "unit", name)?), &[]);
    }
    for f in &topology.fallbacks {
        statement(&mut out, &format!("s.fallback({:?}, {})", f.machine, of(&units, "unit", &f.unit)?), &[]);
    }
    for i in inputs {
        let variable = bound(used.contains(i.name.as_str()), of(&objects, "input node", &i.name)?);
        let calls: Vec<String> = [format!(".named({:?})", i.name)].into_iter().chain(sets(".field", &i.fields)).collect();
        statement(&mut out, &format!("{variable}s.input({:?})", i.ty), &calls);
    }
    for n in nodes {
        let variable = bound(used.contains(n.id.as_str()), of(&objects, "node", &n.id)?);
        let mut calls = vec![format!(".named({:?})", n.id)];
        if let Some(k) = &n.unit {
            calls.push(format!(".within({})", of(&units, "unit", k)?));
        }
        calls.extend(n.api.iter().map(|a| format!(".api({a:?})")));
        if !n.on.is_empty() {
            calls.push(format!(".on({})", list(&n.on)));
        }
        calls.extend(n.by.iter().map(|b| format!(".by({b:?})")));
        calls.extend(n.of.iter().map(|t| format!(".of({t:?})")));
        calls.extend(sets(".knob", &n.knobs));
        let value = placed.get(n.id.as_str()).map(|t| t.path.rsplit("::").next().unwrap_or(&t.path));
        let made = value.map_or_else(|| format!("node({:?})", n.component), |value| format!("add({value})"));
        statement(&mut out, &format!("{variable}s.{made}"), &calls);
    }
    // A group given one stated later is given its members once every group is there.
    let mut later = vec![];
    for (k, g) in groups.iter().enumerate() {
        let variable = of(&objects, "group", &g.name)?;
        let given = |(m, from): &(String, End)| Ok(format!(".member({m:?}, {})", read(from)?));
        let members = g.members.iter().map(given).collect::<Result<Vec<String>, String>>()?;
        let waits = g.members.iter().any(|(_, from)| groups[k..].iter().any(|h| h.name == from.node));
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
    for e in edges {
        if is_group(&e.to.node) {
            return Err(format!("edge {} -> {}: a group reads nothing: its members are given where it is stated", e.from, e.to));
        }
        if is_input(&e.to.node) {
            return Err(format!("edge {} -> {}: an input node reads nothing", e.from, e.to));
        }
        let (to, from) = (of(&objects, "node", &e.to.node)?, read(&e.from)?);
        let marks = [
            (e.fuse == Some(true), ".fuse()"),
            (e.fuse == Some(false), ".apart()"),
            (e.iterated, ".iterated()"),
            (e.late, ".late()"),
            (e.asynchronous, ".asynchronous()"),
        ];
        if marks.iter().filter(|m| m.0).count() > 1 {
            return Err(format!("edge {} -> {}: marked more than once", e.from, e.to));
        }
        let mut calls: Vec<String> = marks.iter().filter(|m| m.0).map(|m| m.1.to_string()).collect();
        calls.extend(sets(".knob", &e.knobs));
        calls.extend(e.observe.iter().map(|n| format!(".observe({n:?})")));
        calls.extend(e.gates.iter().map(|g| format!(".gate(Gate::default(){})", sets(".knob", &g.knobs).collect::<String>())));
        // An input its type names is a method, the marks on the value read; another is read by name.
        if placed.get(e.to.node.as_str()).is_some_and(|t| t.inputs.contains(&e.to.port.as_str())) {
            let mut lead = format!("{to}.{}({from}", e.to.port);
            calls.last_mut().unwrap_or(&mut lead).push(')');
            statement(&mut out, &lead, &calls);
        } else {
            statement(&mut out, &format!("{to}.read({:?}, {from})", e.to.port), &calls);
        }
    }
    let shown = outputs.iter().map(|o| &o.0).chain(edges.iter().filter_map(|e| e.observe.as_ref()));
    let mut taken = BTreeSet::new();
    for name in shown {
        named_well("output or observed edge", name)?;
        if !taken.insert(name) {
            return Err(format!("more than one output or observed edge named `{name}`"));
        }
    }
    for (name, end) in outputs {
        statement(&mut out, &format!("s.output({})", read(end)?), &[format!(".named({name:?})")]);
    }
    writeln!(out, "    }}\n}}").unwrap();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Structure;

    /// A node of a component given as a Rust value is placed as one: the inputs its type names
    /// methods, their marks on the value read, its outputs fields, another input by its name. One
    /// whose output read its type does not name, or given as none, is placed by name.
    #[test]
    fn a_node_is_written_as_the_rust_value_of_its_component() {
        let s = Structure::default();
        let eye = s.input("some category").named("eye");
        let walk = s.node("some_walk").named("walk").knob("far", 9);
        let more = s.node("other_walk").named("more");
        let odd = s.node("odd_walk").named("odd");
        let plain = s.node("plain").named("plain");
        let cut = s.node("split").named("cut").by("some way").of("some category");
        walk.read("rays", eye);
        walk.read("own", eye).late();
        more.read("rays", walk.out("hits")).asynchronous().knob("waiting", 2);
        odd.read("rays", more.out("hits"));
        plain.read("in", more.out("hits")).late();
        plain.read("truth", odd.out("truth"));
        cut.read("whole", more.out("hits"));
        s.output(more.out("hits")).named("shown");
        let values = [("some_walk", "SomeWalk"), ("other_walk", "OtherWalk"), ("odd_walk", "OddWalk")];
        let typed = |component: &str| {
            let (_, value) = values.iter().find(|(n, _)| *n == component)?;
            Some(Typed { path: format!("some_library::parts::{value}"), inputs: vec!["rays"], outputs: vec!["hits"] })
        };
        let program = written(&s.built().unwrap(), "", typed).unwrap();
        let (head, body) = program.split_once("\n\n").unwrap();
        assert_eq!(head, "use mr_core::structure::{Build, Structure};\nuse some_library::parts::{OtherWalk, SomeWalk};");
        let body: Vec<&str> = body.lines().map(str::trim).skip_while(|l| !l.starts_with("let eye")).skip(1).collect();
        assert_eq!(body, [
            "let walk = s.add(SomeWalk).named(\"walk\").knob(\"far\", 9);",
            "let more = s.add(OtherWalk).named(\"more\");",
            "let odd = s.node(\"odd_walk\").named(\"odd\");",
            "let plain = s.node(\"plain\").named(\"plain\");",
            "let cut = s.node(\"split\").named(\"cut\").by(\"some way\").of(\"some category\");",
            "walk.rays(eye);",
            "walk.read(\"own\", eye).late();",
            "more.rays(walk.hits.asynchronous().knob(\"waiting\", 2));",
            "odd.read(\"rays\", more.hits);",
            "plain.read(\"in\", more.hits).late();",
            "plain.read(\"truth\", odd.out(\"truth\"));",
            "cut.read(\"whole\", more.hits);",
            "s.output(more.hits).named(\"shown\");",
            "}",
            "}",
        ]);
    }
}
