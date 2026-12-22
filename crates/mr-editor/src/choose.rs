//! What a picker lists and what picking an entry makes: components, stored types, outputs,
//! kernels, APIs, devices, graph files. Entries that cannot fit come last, with why; they may
//! be picked all the same, the compile saying what is wrong.
use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
};

use mr_core::{Graph, graph::{End, NodeSpec}};

use mr_parts::sink::Sink;

use crate::{
    boundary::{self, Around, Change},
    command::{Command, Which},
    describe::{About, Described, PortAbout},
    doc::{Content, EdgeId, Edit, Item},
    editor::same_file,
    gesture::{self, Loose},
    sketch::{Kind, Sketch},
};

/// A choice to be made.
#[derive(Clone, Debug, PartialEq)]
pub enum Choice {
    /// The component of a new node at a place of the canvas, bound to a wire's end.
    Node { at: [f32; 2], wire: Option<Loose> },
    /// Another component of a node.
    Component { id: String },
    /// The type of a new input node; of one there.
    Input { at: [f32; 2] },
    InputType { name: String },
    /// What a new output node shows; one there.
    Output { at: [f32; 2] },
    OutputFrom { name: String },
    Kernel { id: String },
    Api { id: String },
    /// The devices a node runs on: each put in or taken out.
    Devices { id: String },
    KernelDevices { name: String },
    /// The first device of a new kernel.
    NewKernel { name: String },
    /// A graph file to open; `beside`: another time even if it is open.
    File { beside: bool },
    /// A graph file to open as a copy (no file of its own).
    Copy,
    /// A world feeding every input of the shown graph it can.
    Worlds,
    /// Where an output goes.
    Goes { output: String },
    /// The graph file frames are checked against.
    Reference,
    /// The palette: a command of the script's table, `line` its words chosen so far, `args` the
    /// argument asked for next.
    Palette { line: String, args: usize },
}

impl Choice {
    /// Whether an entry is put in or taken out, the picker staying open.
    pub fn several(&self) -> bool {
        matches!(self, Choice::Devices { .. } | Choice::KernelDevices { .. })
    }
}

/// What can be picked.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub key: String,
    pub text: String,
    pub doc: String,
    pub marks: Vec<String>,
    /// Whether it is what there is now.
    pub now: bool,
    /// Why it cannot fit.
    pub no: Option<String>,
    /// Whether the end of its text says most (a path's does): where the text is cut, its
    /// beginning gives way.
    pub tail: bool,
    /// A graph file's graph drawn small, each box's tint (an input's or output's type).
    pub sketch: Option<(Sketch, Vec<Option<String>>)>,
    /// A graph file's facts: each facet with a value it has.
    pub facts: Vec<(String, String)>,
    /// A graph file's leading comment; a world's doc and settings.
    pub description: String,
    /// A graph file's kind at each of [`RANKS`], as [`kinds`] derives it.
    pub kinds: Vec<String>,
    /// A world's picture.
    pub picture: Option<crate::describe::Picture>,
    /// A graph file's number of nodes, and when it last changed: what the list is sorted by.
    pub nodes: Option<usize>,
    pub changed: Option<std::time::SystemTime>,
}

/// What the list of graph files can be ordered by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum By {
    #[default]
    Name,
    Changed,
    Nodes,
}

impl By {
    pub const ALL: [By; 3] = [By::Name, By::Changed, By::Nodes];

    pub fn word(self) -> &'static str {
        match self {
            By::Name => "name",
            By::Changed => "changed",
            By::Nodes => "nodes",
        }
    }
}

/// How the list of graph files is ordered: by what, ascending or descending.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sort {
    pub by: By,
    pub down: bool,
}

impl Sort {
    /// The order after a click on the header of `by`: that one first ascending, again descending.
    pub fn clicked(self, by: By) -> Sort {
        Sort { by, down: self.by == by && !self.down }
    }

    pub fn is_default(self) -> bool {
        self == Sort::default()
    }
}

/// `groups` with each group's entries ordered by `sort`; entries without the fact (a file not
/// read) last whichever way it goes, ties by name.
pub fn sorted(groups: &[Group], sort: Sort) -> Vec<Group> {
    groups
        .iter()
        .map(|g| {
            let mut entries = g.entries.clone();
            entries.sort_by(|a, b| {
                let name = a.text.cmp(&b.text);
                let by = match sort.by {
                    By::Name => return if sort.down { name.reverse() } else { name },
                    By::Changed => (a.changed.is_some(), b.changed.is_some(), a.changed.cmp(&b.changed)),
                    By::Nodes => (a.nodes.is_some(), b.nodes.is_some(), a.nodes.cmp(&b.nodes)),
                };
                match (by.0, by.1) {
                    (false, false) => name,
                    (true, false) => std::cmp::Ordering::Less,
                    (false, true) => std::cmp::Ordering::Greater,
                    _ => (if sort.down { by.2.reverse() } else { by.2 }).then(name),
                }
            });
            Group { entries, ..g.clone() }
        })
        .collect()
}

/// What hovering a graph file shows: its whole description, its facts by facet, its graph drawn
/// larger with its boxes' names.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub description: String,
    /// Each facet with its values, in the order the file's facts give them.
    pub facets: Vec<(String, Vec<String>)>,
    pub sketch: Option<(Sketch, Vec<Option<String>>)>,
    pub picture: Option<crate::describe::Picture>,
}

/// A card's sketch placed: its rectangle (left, top, right, bottom), each box's rectangle and
/// name, the wires.
pub type CardSketch = ([f32; 4], Vec<([f32; 4], String)>, Vec<[[f32; 2]; 2]>);

impl Card {
    /// The card of `e`, if it is a graph file read or a world.
    pub fn of(e: &Entry) -> Option<Card> {
        if e.sketch.is_none() && e.picture.is_none() && e.description.is_empty() {
            return None;
        }
        let mut facets: Vec<(String, Vec<String>)> = vec![];
        for (facet, value) in &e.facts {
            match facets.iter_mut().find(|f| f.0 == *facet) {
                Some(f) => f.1.push(value.clone()),
                None => facets.push((facet.clone(), vec![value.clone()])),
            }
        }
        Some(Card { description: e.description.clone(), facets, sketch: e.sketch.clone(), picture: e.picture.clone() })
    }

    /// Its sketch placed at `[left, top]`, `width` wide, as tall as its shape asks up to
    /// `high`.
    pub fn placed(&self, left: [f32; 2], width: f32, high: f32) -> Option<CardSketch> {
        let (sketch, _) = self.sketch.as_ref()?;
        let tall = (width * sketch.size[1] / sketch.size[0].max(1.0)).clamp(high / 3.0, high);
        let rect = [left[0], left[1], left[0] + width, left[1] + tall];
        let (boxes, wires) = sketch.placed(rect);
        let named = boxes.into_iter().zip(&sketch.boxes).map(|(r, b)| (r, b.name.clone())).collect();
        Some((rect, named, wires))
    }
}

/// The entry of world `w` feeding `inputs`: its doc, its picture, the inputs it feeds as facts,
/// its settings with their defaults in its card.
fn world(w: &crate::describe::WorldAbout, inputs: &[String], now: bool) -> Entry {
    let settings = w.settings.iter().map(|(name, default, what)| format!("{name} = {default}: {what}"));
    let description = std::iter::once(w.doc.to_string()).chain(settings).collect::<Vec<_>>().join("\n");
    let facts = inputs.iter().map(|i| ("feeds".to_string(), i.clone())).collect();
    let doc = w.doc.into();
    Entry { key: w.name.into(), text: w.name.into(), doc, now, facts, description, picture: w.picture(), ..Entry::default() }
}

/// `text` cut to `room` as `wide` measures it: whole if it fits, else as much of its end
/// (`tail`) or beginning as fits beside an ellipsis.
pub fn shortened(text: &str, room: f32, tail: bool, wide: impl Fn(&str) -> f32) -> String {
    if wide(text) <= room {
        return text.into();
    }
    let at: Vec<usize> = text.char_indices().map(|c| c.0).chain([text.len()]).collect();
    let n = at.len() - 1;
    let kept = |k: usize| match tail {
        true => format!("…{}", &text[at[n - k]..]),
        false => format!("{}…", &text[..at[k]]),
    };
    let (mut fits, mut not) = (0, n);
    while fits + 1 < not {
        let k = (fits + not) / 2;
        if wide(&kept(k)) <= room { fits = k } else { not = k }
    }
    kept(fits)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Group {
    pub name: String,
    pub doc: String,
    pub entries: Vec<Entry>,
}

/// What choices are made among.
pub struct Offer<'a> {
    pub library: &'a Described,
    pub graph: &'a Graph,
    pub recent: &'a [PathBuf],
    pub around: &'a Around,
    /// What is typed in the picker (a file may be named by its path).
    pub typed: &'a str,
    /// What was read of the graph files listed.
    pub heads: &'a Heads,
    /// The open graphs.
    pub open: &'a [crate::editor::Open],
}

/// What was read of each graph file, or why it does not read.
pub type Heads = HashMap<PathBuf, Result<Head, String>>;

/// What a graph file says of itself: its leading comment and its graph, laid out small.
#[derive(Clone, Debug, PartialEq)]
pub struct Head {
    /// When the file last changed, if the system says.
    pub changed: Option<std::time::SystemTime>,
    pub description: String,
    pub graph: Graph,
    pub sketch: Sketch,
}

/// What picking an entry makes.
pub struct Picked {
    pub commands: Vec<Command>,
    /// What it does not keep.
    pub said: Vec<String>,
}

/// The key of taking a value out, of opening an empty graph.
const NONE: &str = "-";
const NEW: &str = "New";
/// Before a file's path, the key of opening it as a copy.
pub const COPY: &str = "copy of ";

/// Where the renderers written as Rust programs are.
const PROGRAMS: &str = "crates/mr-parts/programs";

/// The graph files shipped.
fn shipped() -> Vec<PathBuf> {
    files_in("graphs", "graph")
}

/// The files of the shipped directory `dir` with the extension `kind`.
fn files_in(dir: &str, kind: &str) -> Vec<PathBuf> {
    let of = |p: &PathBuf| p.extension().is_some_and(|x| x == kind);
    let mut all: Vec<PathBuf> = std::fs::read_dir(mr_parts::pipeline::shipped(dir)).map_or(vec![], |d| d.flatten().map(|e| e.path()).filter(of).collect());
    all.sort();
    all
}

/// A file's modification time and size.
pub type Stamp = (std::time::SystemTime, u64);

/// The modification time and size of the file at `path`, if it has them.
pub fn stamp(path: &Path) -> Option<Stamp> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// What the graph file at `path` says of itself, or why it does not read; reads the file.
pub fn head(path: &Path) -> Result<Head, String> {
    let read = Content::read(path).map(|r| r.0);
    let changed = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    read.map(|c| Head { changed, description: c.description(), sketch: Sketch::of(&c.graph), graph: c.graph })
}

/// What a graph is made of, as the library knows its parts: the node types of its nodes, their
/// components, the types of its inputs, its kernels' devices and the APIs it states, each
/// sorted, once.
pub fn facts(library: &Described, graph: &Graph) -> String {
    let said = facets_of(library, graph).into_iter().map(|(what, names)| format!("{what}: {}", names.join(", ")));
    said.collect::<Vec<_>>().join("; ")
}

/// What a graph is made of, by facet (as `facts` says it): each facet's values, sorted, once;
/// facets of no value left out.
pub fn facets_of(library: &Described, graph: &Graph) -> Vec<(&'static str, Vec<String>)> {
    let of = |n: &NodeSpec| library.component(&n.component).and_then(|a| a.node_type).map(|t| t.0.to_string());
    let mut said = vec![];
    let mut say = |what: &'static str, mut names: Vec<String>| {
        names.sort();
        names.dedup();
        if !names.is_empty() {
            said.push((what, names));
        }
    };
    say("node types", graph.nodes.iter().filter_map(of).collect());
    say("components", graph.nodes.iter().map(|n| n.component.clone()).collect());
    say("inputs", graph.inputs.iter().map(|i| i.ty.clone()).collect());
    say("devices", graph.kernels.iter().flat_map(|k| k.1.iter().cloned()).chain(graph.nodes.iter().flat_map(|n| n.on.iter().cloned())).collect());
    say("APIs", graph.nodes.iter().filter_map(|n| n.api.clone()).collect());
    said
}

/// The kinds of a renderer written as a Rust program, of the kinds its graph has: all such are
/// one branch of their own, their first two ranks one, so a renderer shipped both ways is
/// counted once among the graph files.
fn program_kinds(of: Vec<String>) -> Vec<String> {
    let mut of = of.into_iter();
    let first: Vec<String> = of.by_ref().take(2).collect();
    ["written as a Rust program".into(), first.join(" · ")].into_iter().chain(of).collect()
}

/// A graph file, once read: its leading comment, else what it is made of, first; then what it is
/// made of (nothing shown before).
fn file(path: &Path, heads: &Heads, library: &Described) -> Entry {
    let kinds = match heads.get(path) {
        Some(Ok(head)) if crate::doc::is_program(path) => program_kinds(kinds(library, &head.graph)),
        Some(Ok(head)) => kinds(library, &head.graph),
        _ => vec![],
    };
    let (nodes, changed) = match heads.get(path) {
        Some(Ok(head)) => (Some(head.graph.nodes.len()), head.changed),
        _ => (None, None),
    };
    let (doc, no, sketch, facts, description) = match heads.get(path) {
        Some(Ok(head)) => {
            let said = facts(library, &head.graph);
            let doc = [head.description.as_str(), said.as_str()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>();
            // Tinted as the canvas tints them: an input or output by its type.
            let tints = head.sketch.boxes.iter().map(|b| match &b.kind {
                Kind::Node => None,
                Kind::Input(ty) => Some(ty.clone()),
                Kind::Output(end) => library.carried(&head.graph, end, true),
            });
            let facets = facets_of(library, &head.graph).into_iter().flat_map(|(what, names)| names.into_iter().map(move |n| (what.to_string(), n)));
            (doc.join("\n"), None, Some((head.sketch.clone(), tints.collect())), facets.collect(), head.description.clone())
        }
        Some(Err(e)) => (String::new(), Some(e.clone()), None, vec![], String::new()),
        None => (String::new(), None, None, vec![], String::new()),
    };
    let text = path.to_string_lossy().into_owned();
    Entry { key: text.clone(), text, doc, no, tail: true, sketch, facts, description, kinds, nodes, changed, ..Entry::default() }
}

/// The ranks graph files are classed by, the most telling first: how the image comes about
/// (the node type of what feeds the first node every input reaches, from where two inputs
/// meet), what stands between the inputs that reach it only through that and it (their nodes
/// fed by them alone, by component), where those run (devices, APIs), and the variant (a
/// reference among them, nodes after the image's, edges asynchronous, late, iterated or gated).
pub const RANKS: [&str; 4] = ["image by", "storage", "runs on", "variant"];

/// A graph's kind at each of [`RANKS`], derived from the graph and what its components
/// declare.
pub fn kinds(library: &Described, graph: &Graph) -> Vec<String> {
    let graph = &graph.ungrouped();
    let now: Vec<_> = graph.edges.iter().filter(|e| !e.late && !e.iterated).collect();
    fn reached_from<'g>(now: &[&'g mr_core::graph::EdgeSpec], from: &'g str) -> BTreeSet<&'g str> {
        let mut seen: BTreeSet<&str> = [from].into();
        loop {
            let n = seen.len();
            for e in now {
                if seen.contains(e.from.node.as_str()) {
                    seen.insert(&e.to.node);
                }
            }
            if seen.len() == n {
                return seen;
            }
        }
    }
    let reached: Vec<(&str, BTreeSet<&str>)> = graph.inputs.iter().map(|i| (i.name.as_str(), reached_from(&now, &i.name))).collect();
    let fed = |id: &str| reached.iter().filter(|r| r.1.contains(id)).map(|r| r.0).collect::<BTreeSet<_>>();
    // The nodes the outputs show, in an order where each comes after what feeds it now.
    let mut needed: BTreeSet<&str> = graph.outputs.iter().map(|o| o.1.node.as_str()).collect();
    loop {
        let n = needed.len();
        for e in &now {
            if needed.contains(e.to.node.as_str()) {
                needed.insert(&e.from.node);
            }
        }
        if needed.len() == n {
            break;
        }
    }
    let mut order: Vec<&str> = vec![];
    let nodes: Vec<&str> = graph.nodes.iter().map(|n| n.id.as_str()).filter(|n| needed.contains(n)).collect();
    while order.len() < nodes.len() {
        let ready = nodes.iter().find(|n| !order.contains(n) && now.iter().all(|e| e.to.node != **n || !nodes.contains(&e.from.node.as_str()) || order.contains(&e.from.node.as_str())));
        match ready {
            Some(n) => order.push(n),
            None => {
                let rest: Vec<&str> = nodes.iter().copied().filter(|n| !order.contains(n)).collect();
                order.extend(rest);
            }
        }
    }
    let used: BTreeSet<&str> = graph.outputs.iter().flat_map(|o| fed(&o.1.node)).collect();
    let Some(&meet) = order.iter().find(|n| fed(n).is_superset(&used)).or(order.last()) else { return vec![] };
    let feeds = |a: &str, b: &str| now.iter().any(|e| e.from.node == a && e.to.node == b);
    let seen = order.iter().copied().find(|n| feeds(n, meet) && fed(n).len() >= 2).unwrap_or(meet);
    let spec = |id: &str| graph.nodes.iter().find(|n| n.id == id);
    let about = |id: &str| spec(id).and_then(|n| library.component(&n.component));
    let image = about(seen).and_then(|a| a.node_type).map_or_else(|| spec(seen).map_or(String::new(), |n| n.component.clone()), |t| t.0.to_string());
    let mut through: BTreeSet<&str> = fed(seen).into_iter().filter(|i| !feeds(i, meet)).collect();
    if through.is_empty() {
        through = fed(seen);
    }
    let words = |list: Vec<String>, none: &str| if list.is_empty() { none.to_string() } else { list.join(" + ") };
    let once = |mut list: Vec<String>| {
        let mut out = vec![];
        list.retain(|x| if out.contains(x) { false } else { out.push(x.clone()); true });
        out
    };
    let chains = graph.inputs.iter().filter(|i| through.contains(i.name.as_str())).map(|i| {
        let alone = order.iter().filter(|n| fed(n) == [i.name.as_str()].into());
        once(alone.filter_map(|n| spec(n)).map(|n| n.component.clone()).collect()).join(" → ")
    });
    let storage = words(chains.filter(|c| !c.is_empty()).collect(), "none");
    let behind: Vec<&str> = order.iter().copied().filter(|n| fed(n).iter().any(|i| through.contains(i))).collect();
    let mut devices = BTreeSet::new();
    let mut apis = BTreeSet::new();
    for n in behind.iter().filter_map(|n| spec(n)) {
        let kernel = n.kernel.as_ref().map(|k| graph.kernels.iter().find(|g| g.0 == *k).map_or(vec![k.clone()], |g| g.1.clone()));
        let on: Vec<String> = kernel.unwrap_or_default().into_iter().chain(n.on.iter().cloned()).collect();
        devices.extend(if on.is_empty() { vec!["default kernel".to_string()] } else { on });
        apis.extend(n.api.clone());
    }
    let mut runs = words(devices.into_iter().collect(), "default kernel");
    if !apis.is_empty() {
        runs += &format!(" ({})", apis.into_iter().collect::<Vec<_>>().join(", "));
    }
    let after = reached_from(&now, meet);
    let flags = [
        ("reference", behind.iter().any(|n| about(n).is_some_and(|a| a.reference))),
        ("post", order.iter().any(|n| *n != meet && after.contains(n))),
        ("asynchronous", graph.edges.iter().any(|e| e.asynchronous)),
        ("late", graph.edges.iter().any(|e| e.late)),
        ("iterated", graph.edges.iter().any(|e| e.iterated)),
        ("gated", graph.edges.iter().any(|e| !e.gates.is_empty())),
    ];
    let variant = flags.iter().filter(|f| f.1).map(|f| f.0).collect::<Vec<_>>().join(", ");
    vec![image, storage, runs, if variant.is_empty() { "plain".into() } else { variant }]
}

/// A line of the tree of kinds: a branch (its path, its name, how many entries are under it,
/// whether it is open) or an entry.
#[derive(Clone, Debug, PartialEq)]
pub enum Twig<'a> {
    Branch { depth: usize, path: String, name: String, count: usize, open: bool },
    Leaf { depth: usize, entry: &'a Entry },
}

/// The entries of `groups` (each key once) as a tree of their kinds, rank by rank, branches by
/// name; a branch whose entries share their kind at the next rank takes it into its line.
/// Entries of no kind come first, at the top. A branch is open where its path is in `toggled`
/// unless `narrowed` (a filter typed or chips chosen), where it is open unless it is in it.
pub fn tree<'a>(groups: &'a [Group], toggled: &[String], narrowed: bool) -> Vec<Twig<'a>> {
    let mut entries: Vec<&Entry> = vec![];
    for e in groups.iter().flat_map(|g| &g.entries) {
        if !entries.iter().any(|x| x.key == e.key) {
            entries.push(e);
        }
    }
    let mut out = vec![];
    twigs(&entries, 0, 0, "", toggled, narrowed, &mut out);
    out
}

fn twigs<'a>(entries: &[&'a Entry], rank: usize, depth: usize, path: &str, toggled: &[String], narrowed: bool, out: &mut Vec<Twig<'a>>) {
    let (leaves, classed): (Vec<&Entry>, Vec<&Entry>) = entries.iter().partition(|e| e.kinds.len() <= rank);
    out.extend(leaves.into_iter().map(|entry| Twig::Leaf { depth, entry }));
    let names: BTreeSet<&str> = classed.iter().map(|e| e.kinds[rank].as_str()).collect();
    for name in names {
        let under: Vec<&Entry> = classed.iter().copied().filter(|e| e.kinds[rank] == name).collect();
        let (mut line, mut next) = (name.to_string(), rank + 1);
        while let Some(first) = under.first().and_then(|e| e.kinds.get(next)) {
            if !under.iter().all(|e| e.kinds.get(next) == Some(first)) {
                break;
            }
            line += &format!(" · {first}");
            next += 1;
        }
        let path = format!("{path}/{line}");
        let open = toggled.contains(&path) != narrowed;
        out.push(Twig::Branch { depth, path: path.clone(), name: line, count: under.len(), open });
        if open {
            twigs(&under, next, depth + 1, &path, toggled, narrowed, out);
        }
    }
}

/// The tree as text, a line each, indented by depth: a branch's name and count, an entry's text.
pub fn tree_text(twigs: &[Twig]) -> String {
    let line = |t: &Twig| match t {
        Twig::Branch { depth, name, count, open, .. } => format!("{}{} {name} ({count})", "  ".repeat(*depth), if *open { "▾" } else { "▸" }),
        Twig::Leaf { depth, entry } => format!("{}{}", "  ".repeat(*depth), entry.text),
    };
    twigs.iter().map(line).collect::<Vec<_>>().join("\n")
}

/// The first of `list` carrying `ty` (any, where it is not known).
fn port<'a>(list: &'a [PortAbout], ty: Option<&String>) -> Option<&'a PortAbout> {
    list.iter().find(|p| ty.is_none() || p.ty.as_ref() == ty)
}

/// Every component by node type, with why one does not fit, or else why the library refuses
/// its description.
pub fn components(library: &Described, now: Option<&str>, no: &dyn Fn(&About) -> Option<String>) -> Vec<Group> {
    let mut out: Vec<Group> = vec![];
    for (name, about) in library.components() {
        let (ty, doc) = about.node_type.unwrap_or(("no node type declared", ""));
        let marks = about.reference.then(|| "reference".to_string()).into_iter().collect();
        let entry = Entry { key: name.into(), text: name.into(), doc: about.doc.into(), marks, now: now == Some(name), no: no(about).or_else(|| about.refused.clone()), ..Entry::default() };
        match out.iter_mut().find(|g| g.name == ty) {
            Some(g) => g.entries.push(entry),
            None => out.push(Group { name: ty.into(), doc: doc.into(), entries: vec![entry] }),
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Every output of the graph, by node.
fn outputs(o: &Offer, now: Option<&End>) -> Vec<Group> {
    let mut out = vec![];
    let entry = |end: End, name: &str, ty: &str| Entry {
        key: end.to_string(),
        text: name.into(),
        doc: ty.into(),
        now: now == Some(&end),
        no: gesture::handed_out(o.library, o.graph, &end).err(),
        ..Entry::default()
    };
    for n in &o.graph.nodes {
        let about = o.library.node(o.graph, n);
        let end = |p: &PortAbout| End { node: n.id.clone(), port: p.name.clone() };
        let entries = about.outputs.iter().map(|p| entry(end(p), &format!("{}.{}", n.id, p.name), p.ty.as_deref().unwrap_or("")));
        out.push(Group { name: format!("{} ({})", n.id, n.component), doc: about.component.map_or("", |c| c.doc).into(), entries: entries.collect() });
    }
    let end = |name: &String| End { node: name.clone(), port: mr_core::graph::INPUT_PORT.into() };
    let inputs = o.graph.inputs.iter().map(|i| entry(end(&i.name), &i.name, &i.ty)).collect();
    out.push(Group { name: "inputs".into(), doc: "the values given to the graph".into(), entries: inputs });
    out
}

/// The graph files listed: the one typed (if not listed otherwise), those opened last, those
/// shipped (`copies`: every one, else those not opened last), the Rust programs after them.
fn paths(o: &Offer, copies: bool) -> (Option<PathBuf>, Vec<PathBuf>) {
    let typed = Path::new(o.typed.trim());
    let shipped: Vec<PathBuf> = shipped().into_iter().chain(files_in(PROGRAMS, "rs")).collect();
    let listed = |p: &Path| o.recent.iter().any(|r| same_file(r, p)) || !copies && shipped.iter().any(|s| same_file(s, p));
    let typed = (typed.is_file() && !listed(typed)).then(|| typed.to_path_buf());
    (typed, shipped.into_iter().filter(|p| copies || !o.recent.iter().any(|r| same_file(r, p))).collect())
}

/// Whether a choice is of graph files: its picker is a window of its own.
pub fn of_files(choice: &Choice) -> bool {
    matches!(choice, Choice::File { .. } | Choice::Copy | Choice::Reference)
}

/// The graph files a choice lists, whose leading comments it shows.
pub fn listed(o: &Offer, choice: &Choice) -> Vec<PathBuf> {
    let copies = match choice {
        Choice::File { .. } => true,
        Choice::Copy | Choice::Reference => false,
        _ => return vec![],
    };
    let (typed, rest) = paths(o, copies);
    typed.into_iter().chain(o.recent.iter().cloned()).chain(rest).collect()
}

/// The graph files: the one typed, those opened last, those shipped. `copies`: the shipped
/// ones, the basic graphs, are opened as copies (their keys say so), every one of them listed.
fn files(o: &Offer, copies: bool) -> Vec<Group> {
    let mut out = vec![];
    let (typed, rest) = paths(o, copies);
    if let Some(typed) = typed {
        out.push(Group { name: "the file typed".into(), entries: vec![file(&typed, o.heads, o.library)], ..Group::default() });
    }
    out.push(Group { name: "recent".into(), doc: "opened last".into(), entries: o.recent.iter().map(|p| file(p, o.heads, o.library)).collect() });
    let entry = |p: &PathBuf| match file(p, o.heads, o.library) {
        e if copies => Entry { key: format!("{COPY}{}", e.key), ..e },
        e => e,
    };
    let (programs, graphs): (Vec<PathBuf>, Vec<PathBuf>) = rest.into_iter().partition(|p| crate::doc::is_program(p));
    let doc = if copies { "the graphs shipped, each opened as a copy: saving never writes it" } else { "the graphs shipped" };
    out.push(Group { name: "graphs/".into(), doc: doc.into(), entries: graphs.iter().map(entry).collect() });
    let doc = "the renderers written as Rust programs, each opened as a copy of the structure it builds: saving writes a graph file";
    out.push(Group { name: "programs/".into(), doc: doc.into(), entries: programs.iter().map(entry).collect() });
    out
}

fn node<'a>(graph: &'a Graph, id: &str) -> Option<&'a NodeSpec> {
    graph.nodes.iter().find(|n| n.id == id)
}

fn one(name: &str, doc: &str, entries: Vec<Entry>) -> Vec<Group> {
    vec![Group { name: name.into(), doc: doc.into(), entries }]
}

/// Everything the choice is among, what fits first.
pub fn groups(o: &Offer, choice: &Choice) -> Vec<Group> {
    let plain = |key: &str, text: String, doc: String| Entry { key: key.into(), text, doc, ..Entry::default() };
    let all = match choice {
        Choice::Palette { line, args } => crate::palette::groups(o, line, *args),
        Choice::Node { wire, .. } => {
            let no = |about: &About| {
                let (list, end, output, what) = match wire.as_ref()? {
                    Loose::From(end) => (&about.inputs, end, true, "takes"),
                    Loose::Into(end) => (&about.outputs, end, false, "gives"),
                };
                let ty = o.library.carried(o.graph, end, output);
                match port(list, ty.as_ref()) {
                    Some(_) => None,
                    None => Some(format!("no port of it {what} {}", ty.unwrap_or("anything".into()))),
                }
            };
            components(o.library, None, &no)
        }
        Choice::Component { id } => {
            let now = node(o.graph, id).map(|n| n.component.as_str());
            let of = now.and_then(|n| o.library.component(n)).and_then(|a| a.node_type).map(|t| t.0);
            let no = |about: &About| match (of, about.node_type.map(|t| t.0)) {
                (Some(a), Some(b)) if a != b => Some(format!("of node type {b}; the node is of type {a}")),
                _ => None,
            };
            components(o.library, now, &no)
        }
        Choice::Input { .. } | Choice::InputType { .. } => {
            let now = match choice {
                Choice::InputType { name } => o.graph.inputs.iter().find(|i| i.name == *name).map(|i| i.ty.as_str()),
                _ => None,
            };
            let entry = |(name, fields): (&str, Vec<&str>)| {
                let doc = if fields.is_empty() { "no fields: its value is given whole".into() } else { format!("fields: {}", fields.join(", ")) };
                Entry { now: now == Some(name), ..plain(name, name.into(), doc) }
            };
            one("stored types", "what an input node may carry", o.library.stored_types().into_iter().map(entry).collect())
        }
        Choice::Output { .. } => outputs(o, None),
        Choice::OutputFrom { name } => outputs(o, o.graph.outputs.iter().find(|p| p.0 == *name).map(|p| &p.1)),
        Choice::Kernel { id } => {
            let Some(n) = node(o.graph, id) else { return vec![] };
            let about = o.library.component(&n.component);
            let no = |kernel: Option<&str>| {
                let devices = o.library.devices_of(o.graph, kernel);
                let has = |a: &About| devices.iter().any(|d| d.apis.iter().any(|api| a.apis.contains(api)));
                let of = devices.iter().map(|d| format!("{}: {}", d.name, d.apis.join(", "))).collect::<Vec<_>>().join("; ");
                about.filter(|a| !has(a)).map(|_| format!("`{}` has code in none of its devices' APIs ({of})", n.component))
            };
            let host = o.library.host().map_or("", |d| d.name);
            let default = Entry { now: n.kernel.is_none(), no: no(None), ..plain(NONE, "the default kernel".into(), format!("lives on the host's device, {host}")) };
            let named = o.graph.kernels.iter().map(|(k, on)| Entry { now: n.kernel.as_ref() == Some(k), no: no(Some(k)), ..plain(k, k.clone(), format!("on {}", on.join(", "))) });
            one("kernels", "a domain of separate control, on one or more devices", std::iter::once(default).chain(named).collect())
        }
        Choice::Api { id } => {
            let Some(n) = node(o.graph, id) else { return vec![] };
            let about = o.library.component(&n.component);
            let devices = o.library.devices_of(o.graph, n.kernel.as_deref());
            let no = |api: &&str| match () {
                _ if about.is_some_and(|a| !a.apis.contains(api)) => Some(format!("`{}` has no code in it", n.component)),
                _ if !devices.iter().any(|d| d.apis.contains(api)) => Some("no device of its kernel supports it".into()),
                _ => None,
            };
            let default = Entry { now: n.api.is_none(), ..plain(NONE, "not stated".into(), "the one that fits, where one does".into()) };
            let reached = |api: &&str| o.library.devices.iter().filter(|d| d.apis.contains(api)).map(|d| d.name).collect::<Vec<_>>().join(", ");
            let named = o.library.apis.iter().map(|a| Entry { now: n.api.as_deref() == Some(a), no: no(a), ..plain(a, a.to_string(), format!("reaches {}", reached(a))) });
            one("APIs", "what a node's code is in", std::iter::once(default).chain(named).collect())
        }
        Choice::Devices { id } => {
            let Some(n) = node(o.graph, id) else { return vec![] };
            let devices = o.library.devices_of(o.graph, n.kernel.as_deref());
            let about = o.library.component(&n.component);
            let entry = |d: &crate::describe::Device| {
                let no = match () {
                    _ if !devices.iter().any(|e| e.name == d.name) => Some("not a device of its kernel".into()),
                    _ if about.is_some_and(|a| !d.apis.iter().any(|api| a.apis.contains(api))) => Some(format!("`{}` has code in none of its APIs", n.component)),
                    _ => None,
                };
                Entry { now: n.on.iter().any(|e| e == d.name), no, ..plain(d.name, d.name.into(), format!("APIs: {}", d.apis.join(", "))) }
            };
            let default = Entry { now: n.on.is_empty(), ..plain(NONE, "not stated".into(), "the one that fits, where one does".into()) };
            one("devices", "several: its calls are split across them", std::iter::once(default).chain(o.library.devices.iter().map(entry)).collect())
        }
        Choice::KernelDevices { .. } | Choice::NewKernel { .. } => {
            let now = match choice {
                Choice::KernelDevices { name } => o.graph.kernels.iter().find(|k| k.0 == *name).map(|k| &k.1[..]),
                _ => None,
            };
            let now = now.unwrap_or(&[]);
            let entry = |d: &crate::describe::Device| Entry { now: now.iter().any(|n| n == d.name), ..plain(d.name, d.name.into(), format!("APIs: {}", d.apis.join(", "))) };
            let known = o.library.devices.iter().map(entry);
            // Those it names that this host has not stay to be taken out.
            let missing = now.iter().filter(|n| !o.library.devices.iter().any(|d| d.name == **n));
            let missing = missing.map(|n| Entry { now: true, no: Some("no API of the library reaches it here".into()), ..plain(n, n.clone(), String::new()) });
            one("devices", "the device slots the library's APIs reach here", known.chain(missing).collect())
        }
        Choice::File { .. } => {
            let mut out = one("", "", vec![plain(NEW, NEW.into(), "an empty graph".into())]);
            out.extend(files(o, true));
            out
        }
        Choice::Copy => files(o, false),
        Choice::Reference => {
            let now = o.around.reference();
            let default = Entry { now: o.around.reference.is_none(), ..plain(NONE, "the default".into(), mr_parts::pipeline::REFERENCE.into()) };
            let mut out = one("", "", vec![default]);
            out.extend(files(o, false));
            out.iter_mut().skip(1).flat_map(|g| &mut g.entries).for_each(|e| e.now = e.key == now && o.around.reference.is_some());
            out
        }
        Choice::Worlds => {
            let chosen = |w: &str| o.around.world.as_deref() == Some(w);
            let entry = |(w, inputs): &(&crate::describe::WorldAbout, Vec<String>)| world(w, inputs, chosen(w.name));
            one("worlds", "each feeds every input of the graph it can", boundary::feeders(o.graph, o.library).iter().map(entry).collect())
        }
        Choice::Goes { output } => {
            let Some((_, end)) = o.graph.outputs.iter().find(|p| p.0 == *output) else { return vec![] };
            let ty = o.library.carried(o.graph, end, true);
            let shown = ty.as_ref().is_some_and(|ty| o.library.shows(ty));
            let now = o.around.goes(output);
            let entry = |to: Sink, doc: &str| Entry { now: to == now, ..plain(&boundary::sink(&to), boundary::sink(&to), doc.into()) };
            let view = entry(Sink::Window, "a tile of the view");
            let typed = o.typed.trim().trim_start_matches("file ").trim();
            let mut paths: Vec<PathBuf> = vec![];
            for p in [now.clone(), Sink::File(typed.into()), Sink::File(boundary::file_of(output, shown))] {
                match p {
                    Sink::File(p) if p != Path::new("") && !paths.contains(&p) => paths.push(p),
                    _ => {}
                }
            }
            let doc = "a .ppm path: its picture; any other: its words. Another path is typed above";
            let files = paths.into_iter().map(|p| entry(Sink::File(p), doc));
            let all = std::iter::once(view).chain(files).chain([entry(Sink::Nowhere, "dropped")]).collect();
            one("", "", all)
        }
    };
    let part = |fitting: bool| {
        let of = |g: &Group| Group { entries: g.entries.iter().filter(|e| e.no.is_none() == fitting).cloned().collect(), ..g.clone() };
        all.iter().map(of).filter(|g| !g.entries.is_empty()).collect::<Vec<_>>()
    };
    part(true).into_iter().chain(part(false)).collect()
}

/// The entries of `groups` whose text has each word of `filter`, anywhere, in any case.
pub fn filtered(groups: &[Group], filter: &str) -> Vec<Group> {
    let words: Vec<String> = filter.split_whitespace().map(str::to_lowercase).collect();
    let shows = |g: &Group, e: &Entry| {
        let text = format!("{} {} {} {}", g.name, e.text, e.marks.join(" "), e.doc).to_lowercase();
        words.iter().all(|w| text.contains(w))
    };
    let of = |g: &Group| Group { entries: g.entries.iter().filter(|e| shows(g, e)).cloned().collect(), ..g.clone() };
    groups.iter().map(of).filter(|g| !g.entries.is_empty()).collect()
}

/// A value of a facet the entries listed have, how many of those left have it, how many of all.
#[derive(Clone, Debug, PartialEq)]
pub struct Chip {
    pub facet: String,
    pub value: String,
    pub count: usize,
    pub all: usize,
}

/// Every facet value of `all`'s entries, each counted over `left`'s entries; the telling facets
/// first, and in each facet its telling values first, then by name: a value tells the more the
/// more evenly it splits the entries having facts (half of them having it, best), a facet by the
/// mean of its values; facets alike stay in the order first met.
pub fn chips(all: &[Group], left: &[Group]) -> Vec<Chip> {
    let having = |gs: &[Group], f: &(String, String)| gs.iter().flat_map(|g| &g.entries).filter(|e| e.facts.contains(f)).count();
    let mut out: Vec<Chip> = vec![];
    for f in all.iter().flat_map(|g| &g.entries).flat_map(|e| &e.facts) {
        if !out.iter().any(|c| c.facet == f.0 && c.value == f.1) {
            out.push(Chip { facet: f.0.clone(), value: f.1.clone(), count: having(left, f), all: having(all, f) });
        }
    }
    let n = all.iter().flat_map(|g| &g.entries).filter(|e| !e.facts.is_empty()).count();
    let off = |c: &Chip| (2 * c.all).abs_diff(n);
    let mut facets: Vec<(String, f32)> = vec![];
    for c in &out {
        if !facets.iter().any(|f| f.0 == c.facet) {
            let of: Vec<usize> = out.iter().filter(|d| d.facet == c.facet).map(off).collect();
            facets.push((c.facet.clone(), of.iter().sum::<usize>() as f32 / of.len() as f32));
        }
    }
    facets.sort_by(|a, b| a.1.total_cmp(&b.1));
    out.sort_by_key(|c| (facets.iter().position(|f| f.0 == c.facet), off(c), c.value.clone()));
    out
}

/// Which entry's card the picker shows: once the keys moved since the pointer last did
/// (`keyed`), the one they are `at`; else the one `hovered`.
pub fn carded(hovered: Option<usize>, at: usize, keyed: bool) -> Option<usize> {
    match keyed {
        true => Some(at),
        false => hovered,
    }
}

/// The most values a facet shows folded.
pub const FOLDED: usize = 6;

/// What the chips row shows of a facet.
#[derive(Clone, Debug, PartialEq)]
pub enum Shown<'a> {
    Chip(&'a Chip),
    /// The facet's values not shown, by how many: a click opens the facet.
    More(String, usize),
    /// An opened facet: a click folds it again.
    Fold(String),
}

/// `chips` as shown: a facet of more than `FOLDED` values folded to its first `FOLDED` and any
/// chosen, then a chip of how many more, unless it is in `open`.
pub fn shown<'a>(chips: &'a [Chip], open: &[String], chosen: &[(String, String)]) -> Vec<Shown<'a>> {
    let mut out = vec![];
    let mut k = 0;
    while k < chips.len() {
        let facet = &chips[k].facet;
        let n = chips[k..].iter().take_while(|c| c.facet == *facet).count();
        let of = &chips[k..k + n];
        if n <= FOLDED {
            out.extend(of.iter().map(Shown::Chip));
        } else if open.contains(facet) {
            out.extend(of.iter().map(Shown::Chip));
            out.push(Shown::Fold(facet.clone()));
        } else {
            let on = |c: &Chip| chosen.iter().any(|x| x.0 == c.facet && x.1 == c.value);
            let kept: Vec<&Chip> = of.iter().enumerate().filter(|(j, c)| *j < FOLDED || on(c)).map(|(_, c)| c).collect();
            let more = n - kept.len();
            out.extend(kept.into_iter().map(Shown::Chip));
            out.push(Shown::More(facet.clone(), more));
        }
        k += n;
    }
    out
}

/// The entries of `groups` having every facet value `chosen` (each facet with a value).
pub fn having(groups: &[Group], chosen: &[(String, String)]) -> Vec<Group> {
    let of = |g: &Group| Group { entries: g.entries.iter().filter(|e| chosen.iter().all(|c| e.facts.contains(c))).cloned().collect(), ..g.clone() };
    groups.iter().map(of).filter(|g| !g.entries.is_empty()).collect()
}

/// `list` with `x` put in or taken out.
pub fn toggled<T: Clone + PartialEq>(list: &[T], x: &T) -> Vec<T> {
    match list.contains(x) {
        true => list.iter().filter(|n| *n != x).cloned().collect(),
        false => list.iter().cloned().chain([x.clone()]).collect(),
    }
}

/// What picking `key` makes.
pub fn pick(o: &Offer, choice: &Choice, key: &str) -> Result<Picked, String> {
    // The palette's arguments are any words: the command made of them says what is wrong.
    if !matches!(choice, Choice::Palette { .. }) && !groups(o, choice).iter().any(|g| g.entries.iter().any(|e| e.key == key)) {
        return Err(format!("the picker has no `{key}`"));
    }
    let name = (key != NONE).then(|| key.to_string());
    let edit = |e| Command::Edit(Which::Shown, e);
    let around = |c| Command::Around(Which::Shown, c);
    let placed = |item: Item, at: [f32; 2], e| vec![edit(e), Command::Move { item: item.clone(), to: at }, Command::Pick { items: vec![item], add: false }];
    let end = || {
        let (node, port) = key.split_once('.').unwrap_or((key, mr_core::graph::INPUT_PORT));
        End { node: node.into(), port: port.into() }
    };
    let mut said = vec![];
    let commands = match choice {
        Choice::Node { at, wire } => {
            let id = gesture::new_id(o.graph, key);
            let about = o.library.component(key);
            let mut edits = vec![Edit::AddNode { id: id.clone(), component: key.into() }];
            let mut at = *at;
            let ty = |end: &End, output| o.library.carried(o.graph, end, output);
            let new = |p: &PortAbout| End { node: id.clone(), port: p.name.clone() };
            match wire {
                Some(Loose::From(from)) => {
                    let p = about.and_then(|a| port(&a.inputs, ty(from, true).as_ref()));
                    edits.extend(p.map(|p| Edit::Bind(EdgeId { from: from.clone(), to: new(p) })));
                    at[1] -= crate::scene::HEAD;
                }
                Some(Loose::Into(to)) => {
                    let p = about.and_then(|a| port(&a.outputs, ty(to, false).as_ref()));
                    edits.extend(p.map(|p| gesture::connect(o.graph, EdgeId { from: new(p), to: to.clone() })));
                    at = [at[0] - 150.0, at[1] - crate::scene::HEAD];
                }
                None => {}
            }
            placed(Item::Node(id), at, Edit::Several(edits))
        }
        Choice::Component { id } => {
            let (e, not_kept) = gesture::change_component(o.library, o.graph, id, key);
            said = not_kept;
            vec![edit(e)]
        }
        Choice::Input { at } => {
            let name = gesture::new_input(o.graph, key);
            placed(Item::Input(name.clone()), *at, Edit::AddInput { name, ty: key.into() })
        }
        Choice::InputType { name } => vec![edit(Edit::SetInputType { name: name.clone(), ty: key.into() })],
        Choice::Output { at } => {
            let name = gesture::new_output(o.graph, &end());
            placed(Item::Output(name.clone()), *at, Edit::AddOutput { name, from: end() })
        }
        Choice::OutputFrom { name } => vec![edit(Edit::SetOutputFrom { name: name.clone(), from: end() })],
        Choice::Kernel { id } => vec![edit(Edit::SetKernel { id: id.clone(), kernel: name })],
        Choice::Api { id } => vec![edit(Edit::SetApi { id: id.clone(), api: name })],
        Choice::Devices { id } => {
            let on = node(o.graph, id).map_or(&[][..], |n| &n.on);
            let on = name.map_or(vec![], |d| toggled(on, &d));
            vec![edit(Edit::SetDevices { id: id.clone(), on })]
        }
        Choice::KernelDevices { name } => {
            let on = o.graph.kernels.iter().find(|k| k.0 == *name).map_or(&[][..], |k| &k.1);
            vec![edit(Edit::SetKernelDevices { name: name.clone(), devices: toggled(on, &key.to_string()) })]
        }
        Choice::NewKernel { name } => vec![edit(Edit::AddKernel { name: name.clone(), devices: vec![key.into()] })],
        Choice::File { .. } if key == NEW => vec![Command::New],
        Choice::File { .. } if key.starts_with(COPY) => vec![Command::OpenCopy(key[COPY.len()..].into())],
        Choice::File { beside } => vec![Command::Open { path: key.into(), beside: *beside }],
        Choice::Copy => vec![Command::OpenCopy(key.into())],
        Choice::Worlds => vec![around(Change::World(key.into()))],
        Choice::Goes { output } => vec![around(Change::Goes { output: output.clone(), to: boundary::parse_sink(key)? })],
        Choice::Reference => vec![around(Change::Reference(name))],
        Choice::Palette { line, args } => crate::palette::pick(line, *args, key)?,
    };
    Ok(Picked { commands, said })
}
