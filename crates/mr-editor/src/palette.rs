//! The palette: every command of the script's table ([`COMMANDS`]) with what it does and the
//! keys of the Keys table running it, listed by the picker and narrowed by the words typed there
//! as any picker's entries are.
//! A command with arguments asks for each in turn, offering the choices the editor knows (the
//! panes, places, sides, groups of tabs, the words a command takes, the open graphs, the
//! commands, the log's kinds, edges' timings, fusions and knobs, gates' knobs, the compile options, the shown graph's nodes, inputs, outputs, ports, kernels, an
//! input's fields, a node's knobs and a knob's modes, the library's components, worlds and
//! their settings, APIs, devices and stored types) and what is typed;
//! whole, the line is made as the script makes it.
use crate::{
    choose::{Choice, Entry, Group, Offer},
    command::{Ask, Command},
    doc::{FUSIONS, Timing},
    docks::{self, Place, Side},
    said::Kind,
    script::{COMMANDS, Step},
    ui::{keys, panes::Pane},
};

/// The key of the entry that makes the command without its optional arguments left.
pub const AS_IT_IS: &str = "⏎";

/// The palette opened, nothing chosen yet.
pub fn open() -> Command {
    Command::Ask(Ask::pick(Choice::Palette { line: String::new(), args: 0 }, None))
}

/// An argument of a command as its table states it: its word, the words it may be instead
/// (`on/off`, `or -`), whether it may be left out (`[X]`).
#[derive(Clone, Debug, PartialEq)]
pub struct Arg {
    pub word: String,
    pub words: Vec<String>,
    pub optional: bool,
}

/// The arguments of a command's table entry.
pub fn args(spec: &str) -> Vec<Arg> {
    let mut out: Vec<Arg> = vec![];
    let (mut optional, mut or) = (false, false);
    for t in spec.split_whitespace() {
        if t == "or" {
            or = true;
            continue;
        }
        let opens = t.starts_with('[');
        let word = t.trim_matches(['[', ']']).to_string();
        if or && let Some(last) = out.last_mut() {
            last.words.push(word);
            or = false;
            continue;
        }
        optional |= opens;
        let words = match word.chars().all(|c| c.is_ascii_lowercase() || c == '/' || c == '-') && word.contains('/') {
            true => word.split('/').map(str::to_string).collect(),
            false => vec![],
        };
        out.push(Arg { word, words, optional });
        optional &= !t.ends_with(']');
    }
    out
}

/// The table's entry of the command `line` begins with.
fn command(line: &str) -> Option<&'static (&'static str, &'static str, &'static str)> {
    let name = line.split_whitespace().next()?;
    COMMANDS.iter().find(|c| c.0 == name)
}

/// The entry listing a command of the table.
fn listed((name, spec, does): &(&str, &str, &str)) -> Entry {
    let marks = keys::of(name);
    Entry { key: name.to_string(), text: format!("{name} {spec}").trim_end().into(), doc: does.to_string(), marks, ..Entry::default() }
}

/// What the palette lists: with nothing chosen every command; else the choices of its argument
/// at `at`.
pub fn groups(o: &Offer, line: &str, at: usize) -> Vec<Group> {
    let Some(c @ (_, spec, does)) = command(line) else {
        return vec![Group { name: "commands".into(), doc: "every command of the editor".into(), entries: COMMANDS.iter().map(listed).collect() }];
    };
    let Some(arg) = args(spec).into_iter().nth(at) else { return vec![] };
    let plain = |key: &str, doc: &str| Entry { key: key.into(), text: key.into(), doc: doc.into(), ..Entry::default() };
    let mut entries: Vec<Entry> = choices(o, line, &arg).into_iter().map(|(k, d)| plain(&k, &d)).collect();
    let typed = o.typed.trim();
    if !typed.is_empty() && !entries.iter().any(|e| e.key == typed) {
        entries.insert(0, plain(typed, "as typed"));
    }
    if arg.optional {
        entries.push(Entry { text: "without it".into(), ..plain(AS_IT_IS, &format!("{} as it is", c.0)) });
    }
    vec![Group { name: format!("{line} {}", arg.word), doc: does.to_string(), entries }]
}

/// The value `line` gives the argument `word` of its command (each argument one word).
fn given<'a>(line: &'a str, word: &str) -> Option<&'a str> {
    let at = args(command(line)?.1).iter().position(|a| a.word == word)?;
    line.split_whitespace().nth(at + 1)
}

/// The choices the editor knows for an argument, each with what it is.
fn choices(o: &Offer, line: &str, arg: &Arg) -> Vec<(String, String)> {
    let named = |names: &mut dyn Iterator<Item = String>, doc: &str| names.map(|n| (n, doc.to_string())).collect::<Vec<_>>();
    let taken_out = || ("-".to_string(), "the value taken out: its declared default, or none".to_string());
    let node = |id: Option<&str>| o.graph.nodes.iter().find(|n| Some(n.id.as_str()) == id);
    let ports = |output: bool| {
        let of = |n: &mr_core::graph::NodeSpec| {
            let about = o.library.node(o.graph, n);
            let list = if output { about.outputs } else { about.inputs };
            list.into_iter().map(|p| (format!("{}.{}", n.id, p.name), p.ty.unwrap_or_default())).collect::<Vec<_>>()
        };
        let inputs = o.graph.inputs.iter().filter(|_| output).map(|i| (i.name.clone(), format!("the input node, {}", i.ty)));
        o.graph.nodes.iter().flat_map(of).chain(inputs).collect::<Vec<_>>()
    };
    let mut out: Vec<(String, String)> = match arg.word.as_str() {
        w if w.contains('/') => arg.words.iter().map(|w| (w.clone(), String::new())).collect(),
        "PANE" => Pane::all().map(|p| (p.name().to_string(), p.about().title.to_string())).collect(),
        "PLACE" => named(&mut Place::ALL.iter().map(|p| p.name().to_string()), ""),
        "SIDE" => named(&mut Side::ALL.iter().map(|s| s.1.to_string()), "a dock"),
        "GROUP" => named(&mut docks::Group::ALL.iter().map(|g| g.1.to_string()), "a group of tabs"),
        "ID" => o.graph.nodes.iter().map(|n| (n.id.clone(), n.component.clone())).collect(),
        "INPUT" => o.graph.inputs.iter().map(|i| (i.name.clone(), i.ty.clone())).collect(),
        "OUTPUT" => named(&mut o.graph.outputs.iter().map(|p| p.0.clone()), "an output node"),
        "COMPONENT" => o.library.components().into_iter().map(|(n, a)| (n.to_string(), a.doc.to_string())).collect(),
        "WORLD" => o.library.worlds.iter().map(|w| (w.name.to_string(), w.doc.to_string())).collect(),
        "GRAPH" => {
            let file = |o: &crate::editor::Open| o.doc.path.as_ref().map_or("no file".into(), |p| p.display().to_string());
            o.open.iter().map(|g| (g.name(o.open), file(g))).collect()
        }
        "COMMAND" => COMMANDS.iter().map(|c| (c.0.to_string(), c.2.to_string())).collect(),
        "KIND" => Kind::ALL.iter().map(|k| (k.name().to_string(), k.doc().to_string())).collect(),
        "KERNEL" => o.graph.kernels.iter().map(|(k, on)| (k.clone(), format!("a kernel on {}", on.join(", ")))).collect(),
        "API" => o.library.apis.iter().map(|a| (a.to_string(), "an API a node's code may be in".to_string())).collect(),
        "DEV,DEV" => o.library.devices.iter().map(|d| (d.name.to_string(), format!("a device; APIs: {}", d.apis.join(", ")))).collect(),
        "TYPE" => o.library.stored_types().into_iter().map(|(t, f)| (t.to_string(), format!("fields: {}", f.join(", ")))).collect(),
        "T" => Timing::ALL.iter().map(|t| (t.1.to_string(), t.2.to_string())).collect(),
        "F" => FUSIONS.iter().map(|f| (f.1.to_string(), f.2.to_string())).collect(),
        "HOW" => crate::values::Look::WORDS.iter().map(|w| (w.0.to_string(), w.1.to_string())).collect(),
        "FEATURE" => o.library.features.iter().map(|(n, f)| (n.to_string(), f.doc.to_string())).collect(),
        // Where an output goes (after the output); else what a menu is opened on.
        "WHERE" if given(line, "OUTPUT").is_some() => crate::boundary::SINKS.iter().map(|s| (s.0.to_string(), s.1.to_string())).collect(),
        "OPTION" => mr_core::Options::KNOBS.iter().map(|k| (k.knob.name.to_string(), k.knob.doc.to_string())).collect(),
        // A gate's knob (after its N), else one the edge's timing declares.
        "KNOB" => {
            let end = |w: &str| given(line, w).and_then(|e| crate::command::end(e).ok());
            let edge = o.graph.edges.iter().find(|e| Some(&e.from) == end("A.out").as_ref() && Some(&e.to) == end("B.in").as_ref());
            let declared = match given(line, "N") {
                Some(_) => mr_core::gate::KNOBS,
                None => edge.map_or(&[][..], |e| e.declared_knobs()),
            };
            declared.iter().map(|k| (k.name.to_string(), k.doc.to_string())).collect()
        }
        "A.out" | "C.out" => ports(true),
        "B.in" | "D.in" => ports(false),
        // A field of the input named before it.
        "FIELD" => {
            let input = o.graph.inputs.iter().find(|i| Some(i.name.as_str()) == given(line, "INPUT"));
            input.map_or(vec![], |i| o.library.fields(i).into_iter().map(|f| (f.name, format!("now {}", f.value))).collect())
        }
        "ITEM" => {
            let nodes = o.graph.nodes.iter().map(|n| (format!("node {}", n.id), n.component.clone()));
            let inputs = o.graph.inputs.iter().map(|i| (format!("input {}", i.name), i.ty.clone()));
            let outputs = o.graph.outputs.iter().map(|p| (format!("output {}", p.0), String::new()));
            nodes.chain(inputs).chain(outputs).collect()
        }
        // A name after a node's id is one of its knobs; after a world, one of its settings.
        "NAME" if given(line, "ID").is_some() => knobs(o, node(given(line, "ID"))).iter().map(|k| (k.name.to_string(), k.doc.to_string())).collect(),
        "NAME" if given(line, "WORLD").is_some() => {
            let world = o.library.worlds.iter().find(|w| Some(w.name) == given(line, "WORLD"));
            world.map_or(vec![], |w| w.settings.iter().map(|s| (s.0.to_string(), s.2.to_string())).collect())
        }
        // A value of a node's knob: the knob's modes by name.
        "VALUE" if given(line, "ID").is_some() => {
            let knob = knobs(o, node(given(line, "ID"))).into_iter().find(|k| Some(k.name) == given(line, "NAME"));
            knob.map_or(vec![], |k| k.modes.iter().map(|m| (m.name.to_string(), format!("a mode of {}: {}", k.name, m.value))).collect())
        }
        "WHAT" if line.split_whitespace().next() == Some("ask") => forms(o, line, crate::command::ASKS),
        "WHERE" if line.split_whitespace().next() == Some("menu") => forms(o, line, crate::command::MENUS),
        "WHAT" if line.split_whitespace().next() == Some("drag") => forms(o, line, crate::command::DRAGS),
        _ => vec![],
    };
    out.extend((!arg.word.contains('/') && arg.words.iter().any(|w| w == "-")).then(taken_out));
    out
}

/// The knobs of a node's component.
/// The forms of a table of first words over the loaded graph: a word taking nothing, else each
/// choice of its one argument after it; a word whose arguments are offered no choices (a place,
/// a new name, two ports) is left to be typed.
fn forms(o: &Offer, line: &str, table: &[(&str, &str, &str)]) -> Vec<(String, String)> {
    let one = |(first, spec, doc): &(&str, &str, &str)| -> Vec<(String, String)> {
        match spec.split_whitespace().collect::<Vec<_>>()[..] {
            [] => vec![(first.to_string(), doc.to_string())],
            [word] => {
                let arg = Arg { word: word.to_string(), words: vec![], optional: false };
                choices(o, line, &arg).into_iter().filter(|c| c.0 != "-").map(|(c, _)| (format!("{first} {c}"), doc.to_string())).collect()
            }
            _ => vec![],
        }
    };
    table.iter().flat_map(one).collect()
}

fn knobs(o: &Offer, node: Option<&mr_core::graph::NodeSpec>) -> Vec<mr_core::KnobDecl> {
    let about = node.and_then(|n| o.library.component(&n.component));
    about.map_or(vec![], |a| a.knobs.clone())
}

/// What picking `key` makes: the next argument asked for, or, the command whole, the command.
pub fn pick(line: &str, at: usize, key: &str) -> Result<Vec<Command>, String> {
    let whole = key == AS_IT_IS;
    let line = if whole { line.to_string() } else { format!("{line} {key}").trim().to_string() };
    let (name, spec, _) = command(&line).ok_or_else(|| format!("no such command: `{key}`"))?;
    let next = if line == *name { 0 } else { at + 1 };
    if !whole && next < args(spec).len() {
        return Ok(vec![Command::Ask(Ask::pick(Choice::Palette { line, args: next }, None))]);
    }
    match Step::parse(&line)? {
        Step::Command(c) => Ok(vec![c]),
        _ => Err(format!("`{name}` is a step of a script, not a command of the window")),
    }
}
