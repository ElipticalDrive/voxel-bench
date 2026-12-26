//! An open program as a document: its structure, the leading comment lines of its file, every
//! change as an [`Edit`], undo and redo.
//!
//! An edit is made exactly as asked: nothing is filled in, dropped or rewritten beyond what it
//! says, and a structure that cannot run is as editable as any. An edit is refused, saying why,
//! only where there is nothing to make it on (no such node or edge), or where a name it gives is
//! taken (two things of one name could not be told apart). A document of a program's Rust source not built in, run by its host
//! ([`crate::session::Source`]), takes the node knobs live and writes them into its source; a
//! structural edit is written into the source alone, where its calls are plain, else refused
//! naming the line of the source that made what it edits (or the file): its structure comes
//! from the source ([`Document::rebuilt`]). Such a
//! document is its source's text ([`Code`]): saved, drafted and copied as that text, opened
//! where it does not build (its structure empty until it does); a shipped program's source is
//! shown, never written: an edit of it asks for the user's own copy
//! ([`Document::asks_own`]), which the editor makes and edits in its place.
use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

use mr_core::{
    BuiltStructure, UnitSpec,
    structure::{EdgeSpec, End, GateSpec, InputSpec, NodeSpec},
};

use mr_core::source::{Call, Place};
use mr_core::structure::Settings;

use crate::{
    editor::same_file,
    session::Source,
    splice::{self, Source as Text, Splice, Value},
};

/// What a program states: its head comment, as leading comment lines (each with its line end),
/// and the structure it builds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    pub header: String,
    pub graph: BuiltStructure,
}

impl Content {
    /// Read from `path`, a shipped program (its name, or its file) or a program's source, its
    /// head comment as the leading comment.
    pub fn read(path: &Path) -> Result<Content, String> {
        read(path, &Settings::default()).map(|(c, _, _)| c)
    }

    /// What the leading comment says, without its marks.
    pub fn description(&self) -> String {
        let lines = self.header.lines().map(|l| l.trim_start().strip_prefix('#').unwrap_or("").trim());
        lines.collect::<Vec<_>>().join("\n").trim().to_string()
    }
}

/// [`Content::read`], with the source of a program run by its host, and a program's text. A
/// program's description is its source's head comment, its structure what it built given
/// `settings`.
fn read(path: &Path, settings: &Settings) -> Result<(Content, Option<Source>, Option<String>), String> {
    read_built(path, settings, true)
}

/// [`read`]; a source not built where `build` is false, as one that does not build is.
fn read_built(path: &Path, settings: &Settings, build: bool) -> Result<(Content, Option<Source>, Option<String>), String> {
    match built(path, settings, build)? {
        Some(b) => Ok((Content { header: head(&b.text), graph: b.graph }, b.source, Some(b.text))),
        None => Err("no program: a program is a shipped one's name or a Rust source (.rs)".into()),
    }
}

/// The words of an open command: the path, then the settings given the program (the words
/// holding `=`, after it: [`Settings::parse`]).
pub fn opened(words: &str) -> Result<(PathBuf, Settings), String> {
    let all: Vec<&str> = words.split_whitespace().collect();
    let at = all.iter().position(|w| w.contains('=')).unwrap_or(all.len());
    let (path, set) = all.split_at(at);
    if path.is_empty() {
        return Err(format!("`{words}`: a path first, then the settings"));
    }
    Ok((PathBuf::from(path.join(" ")), Settings::parse(set.iter().copied())?))
}

/// The head comment of a program's source `text` (its `//!` lines), as a leading comment.
fn head(text: &str) -> String {
    text.lines().map_while(|l| l.strip_prefix("//!")).map(|l| format!("#{l}\n")).collect()
}

/// A program read: its text, the structure it builds, and how it runs where its host builds it.
struct Built {
    text: String,
    graph: BuiltStructure,
    source: Option<Source>,
}

/// The program at `at`: a shipped one as built in, any other `.rs` file as the worker of its
/// host reports it ([`mr_parts::host`], built and started here, the worker kept); `None`: `at`
/// is no program. A source that does not build, or whose program builds no structure, is read
/// all the same: its structure empty, nothing started, its reasons why ([`Source`]). Its
/// structure is given `settings` ([`mr_parts::set`]; a host's, by its worker); not built where
/// `build` is false.
fn built(at: &Path, settings: &Settings, build: bool) -> Result<Option<Built>, String> {
    if let Some(p) = mr_parts::program_at(at)? {
        return Ok(Some(Built { text: p.text.into(), graph: p.built_with(settings)?, source: None }));
    }
    if at.extension().is_none_or(|x| x != "rs") {
        return Ok(None);
    }
    let text = fs::read_to_string(at).map_err(|e| format!("{}: {e}", at.display()))?;
    let file = at.canonicalize().map_err(|e| format!("{}: {e}", at.display()))?;
    let none = mr_core::worker::Reported { structure: BuiltStructure::default(), own: vec![] };
    let mut source = Source { file: file.clone(), host: None, reported: none, started: None, settings: settings.clone(), text: text.clone(), reasons: vec![] };
    if !build {
        return Ok(Some(Built { text, graph: BuiltStructure::default(), source: Some(source) }));
    }
    match mr_parts::host::build(at) {
        Ok(host) => {
            let worker = mr_parts::host::start_with(&host, &mr_core::Options::default(), settings);
            match worker.structure().wait().map_err(|f| f.to_string()).and_then(|r| r) {
                Ok(reported) => (source.host, source.reported, source.started) = (Some(host), reported, Some(worker)),
                Err(why) => source.reasons = vec![mr_core::Invalid::new(file.display().to_string(), &why)],
            }
        }
        Err(diagnostics) => source.reasons = crate::session::diagnosed(&diagnostics),
    }
    if source.host.is_none() && source.reasons.is_empty() {
        source.reasons = vec![mr_core::Invalid::new(file.display().to_string(), "its build failed")];
    }
    Ok(Some(Built { text, graph: source.reported.structure.clone(), source: Some(source) }))
}

/// Whether `path` is a renderer written as a Rust program (a shipped one's name, or a program's
/// `.rs` file).
pub(crate) fn is_program(path: &Path) -> bool {
    is_shipped(path) || path.extension().is_some_and(|x| x == "rs")
}

/// Whether `path` is the name of a shipped renderer.
pub(crate) fn is_shipped(path: &Path) -> bool {
    path.to_str().is_some_and(|name| mr_parts::program(name).is_some())
}

/// `path` as it is kept to be read from anywhere: a shipped renderer's name as it is.
pub(crate) fn kept_as(path: &Path) -> PathBuf {
    if is_shipped(path) { path.into() } else { std::path::absolute(path).unwrap_or(path.into()) }
}

/// An edge, by its ends (the first with them).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EdgeId {
    pub from: End,
    pub to: End,
}

impl EdgeId {
    pub fn of(e: &EdgeSpec) -> EdgeId {
        EdgeId { from: e.from.clone(), to: e.to.clone() }
    }
}

impl std::fmt::Display for EdgeId {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{} -> {}", self.from, self.to)
    }
}

/// Something of a structure that can be pointed at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    Node(String),
    Input(String),
    Output(String),
    Edge(EdgeId),
}

impl Item {
    /// Whether `g` has it.
    pub(crate) fn is_in(&self, g: &BuiltStructure) -> bool {
        match self {
            Item::Node(id) => g.nodes.iter().any(|n| n.id == *id),
            Item::Input(name) => g.inputs.iter().any(|i| i.name == *name),
            Item::Output(name) => g.outputs.iter().any(|o| o.0 == *name),
            Item::Edge(id) => g.edges.iter().any(|e| EdgeId::of(e) == *id),
        }
    }

    /// The edit taking it out.
    pub(crate) fn removed(&self) -> Edit {
        match self.clone() {
            Item::Node(id) => Edit::RemoveNode { id },
            Item::Input(name) => Edit::RemoveInput { name },
            Item::Output(name) => Edit::RemoveOutput { name },
            Item::Edge(id) => Edit::Unbind(id),
        }
    }

    /// The edit naming it `to`; none of an edge, which has no name.
    pub(crate) fn renamed(&self, to: String) -> Option<Edit> {
        match self.clone() {
            Item::Node(id) => Some(Edit::RenameNode { id, to }),
            Item::Input(name) => Some(Edit::RenameInput { name, to }),
            Item::Output(name) => Some(Edit::RenameOutput { name, to }),
            Item::Edge(_) => None,
        }
    }
}

/// A row of a table of words (its word, what it is) as one label: `word: line`, the line's full
/// stop trimmed.
pub fn row_label(word: &str, line: &str) -> String {
    format!("{word}: {}", line.trim_end_matches('.'))
}

/// The words of how an edge came out compiled: the one home of the words.
pub struct Outcome {
    pub fused: &'static str,
    pub stored: &'static str,
    pub compiled_in: &'static str,
    pub called: &'static str,
}

impl Outcome {
    /// Every word, in the order of the fields.
    pub fn all(&self) -> [&'static str; 4] {
        [self.fused, self.stored, self.compiled_in, self.called]
    }
}

pub const OUTCOME: Outcome = Outcome { fused: "fused", stored: "stored", compiled_in: "compiled in", called: "called" };

/// What each word of [`OUTCOME`] means, a sentence each, for a reader of the editor.
pub const OUTCOME_SAID: Outcome = Outcome {
    fused: "the reader computes the value in place, its writer's code compiled into its own; the \
        value is still stored for any other reader, and a writer whose every read is fused \
        is not run",
    stored: "the writer's value is written to a buffer and the reader reads it from there; the \
        program's reason says why it is not fused",
    compiled_in: "the value is an open function (only called, never stored, such as one asked \
        along a ray), and its code is compiled into its caller's, running where the caller runs",
    called: "the value is an open function, and its caller calls it through the value while the \
        program runs, its code not compiled into the caller's",
};

impl Outcome {
    /// The field of `self` standing where `word` stands in [`OUTCOME`].
    pub fn of(&self, word: &str) -> Option<&'static str> {
        OUTCOME.all().iter().position(|w| *w == word).map(|i| self.all()[i])
    }
}

/// Whether an edge is fused (`Some(true)`), kept apart, or as the rules decide (`None`): each with
/// its word in a script and what it is.
pub const FUSIONS: [(Option<bool>, &str, &str); 3] = [
    (None, "rules", "fused or not as the rules decide"),
    (Some(true), "fuse", "its two nodes made in one piece of code"),
    (Some(false), "apart", "its two nodes kept in separate code"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Timing {
    InFrame,
    Late,
    Async,
    Iterated,
}

impl Timing {
    /// Each timing with its word in a script and what it is.
    pub const ALL: [(Timing, &str, &str); 4] = [
        (Timing::InFrame, "in-frame", "handed on within the frame it is made in"),
        (Timing::Late, "late", "handed on to the next frame"),
        (Timing::Async, "async", "handed on when it is ready, no frame waiting for it"),
        (Timing::Iterated, "iterated", "fed back to the node it comes from, round after round"),
    ];

    /// Its word in a script.
    pub fn word(self) -> &'static str {
        Timing::ALL.iter().find(|t| t.0 == self).expect("a timing has its row").1
    }

    /// Of an edge.
    pub fn of(e: &EdgeSpec) -> Timing {
        match e {
            _ if e.iterated => Timing::Iterated,
            _ if e.late => Timing::Late,
            _ if e.asynchronous => Timing::Async,
            _ => Timing::InFrame,
        }
    }
}

/// A change of a structure. A knob, field or gate knob set to `None` is taken out of the text: it
/// has its declared default.
#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    AddNode { id: String, component: String },
    /// The node and the edges at it; a group ([`mr_core::groups`]) is given nothing by it more.
    RemoveNode { id: String },
    /// The edges at it and the outputs of it follow.
    RenameNode { id: String, to: String },
    /// The node alone (its component, place and knobs), bound to nothing.
    DuplicateNode { id: String, to: String },
    SetComponent { id: String, component: String },
    SetUnit { id: String, unit: Option<String> },
    SetApi { id: String, api: Option<String> },
    SetDevices { id: String, on: Vec<String> },
    SetKnob { id: String, knob: String, value: Option<f64> },
    /// The knob given the value of one of its modes, by the mode's name.
    SetKnobMode { id: String, knob: String, mode: String },

    Bind(EdgeId),
    Unbind(EdgeId),
    /// The edge between other ends, its marks, knobs and gates kept.
    Rebind { edge: EdgeId, to: EdgeId },
    SetTiming { edge: EdgeId, timing: Timing },
    /// `Some(true)`: `fuse`; `Some(false)`: `apart`; `None`: as the rules decide.
    SetFusion { edge: EdgeId, fuse: Option<bool> },
    SetEdgeKnob { edge: EdgeId, knob: String, value: Option<f64> },
    AddGate { edge: EdgeId },
    RemoveGate { edge: EdgeId, gate: usize },
    SetGateKnob { edge: EdgeId, gate: usize, knob: String, value: Option<f64> },
    /// The program's own statement observing an edge, of one the editor adds ([`Edit::Insert`]):
    /// what the editor observes is its own ([`crate::boundary::Change::Observe`]).
    Observe { edge: EdgeId, name: Option<String> },

    AddUnit { name: String, devices: Vec<String> },
    /// The unit alone: a node in it still says so.
    RemoveUnit { name: String },
    /// The nodes in it follow.
    RenameUnit { name: String, to: String },
    SetUnitDevices { name: String, devices: Vec<String> },

    AddInput { name: String, ty: String },
    /// The input node and the edges from it.
    RemoveInput { name: String },
    /// The edges from it and the outputs of it follow.
    RenameInput { name: String, to: String },
    SetInputType { name: String, ty: String },
    /// The program's own value of a field, of an input the editor adds ([`Edit::Insert`]): what
    /// the editor sets is its own ([`crate::boundary::Change::Field`]).
    SetField { name: String, field: String, value: Option<f64> },

    AddOutput { name: String, from: End },
    RemoveOutput { name: String },
    RenameOutput { name: String, to: String },
    SetOutputFrom { name: String, from: End },

    /// The leading comment.
    Describe(String),
    /// A structure's units, nodes, groups, edges and outputs beside those there, none of a name
    /// taken.
    Insert(Box<BuiltStructure>),
    /// Source lines (statements calling on a structure, as copied from a program) pasted into
    /// a program's source ([`splice::Source::paste`]).
    Paste(String),
    /// Several in order, as one.
    Several(Vec<Edit>),
}

impl Edit {
    /// What it renames: from, to.
    pub(crate) fn renames(&self) -> Option<(Item, Item)> {
        let (item, from, to): (fn(String) -> Item, _, _) = match self {
            Edit::RenameNode { id, to } => (Item::Node, id, to),
            Edit::RenameInput { name, to } => (Item::Input, name, to),
            Edit::RenameOutput { name, to } => (Item::Output, name, to),
            _ => return None,
        };
        Some((item(from.clone()), item(to.clone())))
    }
}

/// `list`'s first entry `is` finds, or that there is no `what`.
fn found<'a, T>(list: &'a mut [T], what: &str, name: &str, is: impl Fn(&T) -> bool) -> Result<&'a mut T, String> {
    list.iter_mut().find(|t| is(t)).ok_or(format!("no {what} `{name}`"))
}

fn node<'a>(g: &'a mut BuiltStructure, id: &str) -> Result<&'a mut NodeSpec, String> {
    found(&mut g.nodes, "node", id, |n| n.id == id)
}

fn input<'a>(g: &'a mut BuiltStructure, name: &str) -> Result<&'a mut InputSpec, String> {
    found(&mut g.inputs, "input node", name, |i| i.name == name)
}

fn output<'a>(g: &'a mut BuiltStructure, name: &str) -> Result<&'a mut (String, End), String> {
    found(&mut g.outputs, "output node", name, |o| o.0 == name)
}

fn unit<'a>(g: &'a mut BuiltStructure, name: &str) -> Result<&'a mut UnitSpec, String> {
    found(&mut g.topology.units, "unit", name, |u| u.name == name)
}

fn edge<'a>(g: &'a mut BuiltStructure, id: &EdgeId) -> Result<&'a mut EdgeSpec, String> {
    found(&mut g.edges, "edge", &format!("{} -> {}", id.from, id.to), |e| e.from == id.from && e.to == id.to)
}

fn gate<'a>(g: &'a mut BuiltStructure, id: &EdgeId, i: usize) -> Result<&'a mut GateSpec, String> {
    let e = edge(g, id)?;
    let n = e.gates.len();
    e.gates.get_mut(i).ok_or(format!("the edge has {n} gates, no gate {i}"))
}

/// Sets `name` in `list` (its only entry of that name, at its place if it has one), or takes
/// it out.
fn set(list: &mut Vec<(String, f64)>, name: &str, value: Option<f64>) {
    let at = list.iter().position(|(n, _)| n == name);
    list.retain(|(n, _)| n != name);
    if let Some(v) = value {
        list.insert(at.unwrap_or(list.len()).min(list.len()), (name.into(), v));
    }
}

/// `name` is no node's, input node's or group's: an edge tells them apart by name.
fn free(g: &BuiltStructure, name: &str) -> Result<(), String> {
    if g.nodes.iter().any(|n| n.id == name) || g.inputs.iter().any(|i| i.name == name) {
        return Err(format!("`{name}` is the name of a node already"));
    }
    unused("a group", name, g.groups.iter().map(|g| &g.name))?;
    Ok(())
}

/// `name` is none of `taken`.
fn unused<'a>(what: &str, name: &str, mut taken: impl Iterator<Item = &'a String>) -> Result<(), String> {
    match taken.any(|t| t == name) {
        true => Err(format!("`{name}` is the name of {what} already")),
        false => Ok(()),
    }
}

/// Every end at node `id` named `to`.
fn rename_ends(g: &mut BuiltStructure, id: &str, to: &str) {
    let ends = g.edges.iter_mut().flat_map(|e| [&mut e.from, &mut e.to]).chain(g.outputs.iter_mut().map(|(_, e)| e));
    let ends = ends.chain(g.groups.iter_mut().flat_map(|g| &mut g.members).map(|(_, e)| e));
    for e in ends.filter(|e| e.node == id) {
        e.node = to.into();
    }
}

fn drop_edges(g: &mut BuiltStructure, id: &str) {
    g.edges.retain(|e| e.from.node != id && e.to.node != id);
    g.groups.iter_mut().for_each(|g| g.members.retain(|(_, from)| from.node != id));
}

/// `content` with `edit` made, or why it cannot be made.
pub fn apply(content: &Content, edit: &Edit) -> Result<Content, String> {
    let mut to = content.clone();
    make(&mut to, edit)?;
    Ok(to)
}

fn make(c: &mut Content, edit: &Edit) -> Result<(), String> {
    let g = &mut c.graph;
    match edit {
        Edit::AddNode { id, component } => {
            free(g, id)?;
            g.nodes.push(NodeSpec { id: id.clone(), component: component.clone(), knobs: vec![], unit: None, api: None, on: vec![], by: None, of: None, places: Default::default() });
        }
        Edit::RemoveNode { id } => {
            node(g, id)?;
            g.nodes.retain(|n| n.id != *id);
            drop_edges(g, id);
        }
        Edit::RenameNode { id, to } => {
            node(g, id)?;
            if id != to {
                free(g, to)?;
                node(g, id)?.id = to.clone();
                rename_ends(g, id, to);
            }
        }
        Edit::DuplicateNode { id, to } => {
            let spec = NodeSpec { id: to.clone(), places: Default::default(), ..node(g, id)?.clone() };
            free(g, to)?;
            let at = g.nodes.iter().position(|n| n.id == *id).expect("found");
            g.nodes.insert(at + 1, spec);
        }
        Edit::SetComponent { id, component } => node(g, id)?.component = component.clone(),
        Edit::SetUnit { id, unit } => node(g, id)?.unit = unit.clone(),
        Edit::SetApi { id, api } => node(g, id)?.api = api.clone(),
        Edit::SetDevices { id, on } => node(g, id)?.on = on.clone(),
        Edit::SetKnob { id, knob, value } => set(&mut node(g, id)?.knobs, knob, *value),
        Edit::SetKnobMode { id, knob, mode } => {
            let lib = mr_parts::library();
            let declared = mr_core::split::component_of(g, &lib, id);
            let spec = node(g, id)?;
            let decls = declared.map_or(vec![], |c| lib.node_knobs(&c));
            let value = mr_core::model::knob_value(&decls, knob, mode)?;
            set(&mut spec.knobs, knob, Some(value));
        }

        Edit::Bind(EdgeId { from, to }) => {
            if g.edges.iter().any(|e| e.from == *from && e.to == *to) {
                return Err(format!("`{from} -> {to}` is an edge already"));
            }
            g.edges.push(EdgeSpec {
                from: from.clone(),
                to: to.clone(),
                fuse: None,
                iterated: false,
                late: false,
                asynchronous: false,
                knobs: vec![],
                gates: vec![],
                observe: None,
                places: Default::default(),
            });
        }
        Edit::Unbind(id) => {
            edge(g, id)?;
            let at = g.edges.iter().position(|e| e.from == id.from && e.to == id.to).expect("found");
            g.edges.remove(at);
        }
        Edit::Rebind { edge: id, to } => {
            edge(g, id)?;
            if id != to && g.edges.iter().any(|e| e.from == to.from && e.to == to.to) {
                return Err(format!("`{} -> {}` is an edge already", to.from, to.to));
            }
            let e = edge(g, id)?;
            (e.from, e.to) = (to.from.clone(), to.to.clone());
        }
        Edit::SetTiming { edge: id, timing } => {
            let e = edge(g, id)?;
            if e.fuse.is_some() && *timing != Timing::InFrame {
                return Err("an edge marked `fuse` or `apart` is in the frame: take that mark off first".into());
            }
            e.iterated = *timing == Timing::Iterated;
            e.late = *timing == Timing::Late;
            e.asynchronous = *timing == Timing::Async;
        }
        Edit::SetFusion { edge: id, fuse } => {
            let e = edge(g, id)?;
            if fuse.is_some() && Timing::of(e) != Timing::InFrame {
                return Err(format!("the edge is marked `{}`: only an edge in the frame is marked `fuse` or `apart`", e.timing()));
            }
            e.fuse = *fuse;
        }
        Edit::SetEdgeKnob { edge: id, knob, value } => set(&mut edge(g, id)?.knobs, knob, *value),
        Edit::AddGate { edge: id } => edge(g, id)?.gates.push(GateSpec::default()),
        Edit::RemoveGate { edge: id, gate: i } => {
            gate(g, id, *i)?;
            edge(g, id)?.gates.remove(*i);
        }
        Edit::SetGateKnob { edge: id, gate: i, knob, value } => set(&mut gate(g, id, *i)?.knobs, knob, *value),
        Edit::Observe { edge: id, name } => edge(g, id)?.observe = name.clone(),

        Edit::AddUnit { name, devices } => {
            unused("a unit", name, g.topology.units.iter().map(|u| &u.name))?;
            g.topology.units.push(UnitSpec { name: name.clone(), devices: devices.clone(), ..UnitSpec::default() });
        }
        Edit::RemoveUnit { name } => {
            unit(g, name)?;
            g.topology.units.retain(|u| u.name != *name);
        }
        Edit::RenameUnit { name, to } => {
            unit(g, name)?;
            if name != to {
                unused("a unit", to, g.topology.units.iter().map(|u| &u.name))?;
                unit(g, name)?.name = to.clone();
                for n in g.nodes.iter_mut().filter(|n| n.unit.as_ref() == Some(name)) {
                    n.unit = Some(to.clone());
                }
                let named = g.topology.fallbacks.iter_mut().map(|f| &mut f.unit).chain(&mut g.topology.default);
                named.filter(|u| *u == name).for_each(|u| u.clone_from(to));
            }
        }
        Edit::SetUnitDevices { name, devices } => unit(g, name)?.devices = devices.clone(),

        Edit::AddInput { name, ty } => {
            free(g, name)?;
            g.inputs.push(InputSpec { name: name.clone(), ty: ty.clone(), fields: vec![], knobs: vec![], places: Default::default() });
        }
        Edit::RemoveInput { name } => {
            input(g, name)?;
            g.inputs.retain(|i| i.name != *name);
            drop_edges(g, name);
        }
        Edit::RenameInput { name, to } => {
            input(g, name)?;
            if name != to {
                free(g, to)?;
                input(g, name)?.name = to.clone();
                rename_ends(g, name, to);
            }
        }
        Edit::SetInputType { name, ty } => input(g, name)?.ty = ty.clone(),
        Edit::SetField { name, field, value } => set(&mut input(g, name)?.fields, field, *value),

        Edit::AddOutput { name, from } => {
            unused("an output node", name, g.outputs.iter().map(|o| &o.0))?;
            g.outputs.push((name.clone(), from.clone()));
        }
        Edit::RemoveOutput { name } => {
            output(g, name)?;
            g.outputs.retain(|o| o.0 != *name);
        }
        Edit::RenameOutput { name, to } => {
            output(g, name)?;
            if name != to {
                unused("an output node", to, g.outputs.iter().map(|o| &o.0))?;
                output(g, name)?.0 = to.clone();
            }
        }
        Edit::SetOutputFrom { name, from } => output(g, name)?.1 = from.clone(),

        Edit::Describe(text) => {
            let line = |l: &str| format!("# {l}").trim_end().to_string() + "\n";
            c.header = text.trim().lines().map(line).collect();
        }
        Edit::Insert(more) => {
            for k in &more.topology.units {
                unused("a unit", &k.name, g.topology.units.iter().map(|u| &u.name))?;
                g.topology.units.push(k.clone());
            }
            for i in &more.inputs {
                free(g, &i.name)?;
                g.inputs.push(i.clone());
            }
            for n in &more.nodes {
                free(g, &n.id)?;
                g.nodes.push(n.clone());
            }
            for m in &more.groups {
                free(g, &m.name)?;
                g.groups.push(m.clone());
            }
            for e in &more.edges {
                if g.edges.iter().any(|f| f.from == e.from && f.to == e.to) {
                    return Err(format!("`{}` is an edge already", EdgeId::of(e)));
                }
                g.edges.push(e.clone());
            }
            for o in &more.outputs {
                unused("an output node", &o.0, g.outputs.iter().map(|o| &o.0))?;
                g.outputs.push(o.clone());
            }
        }
        // Source lines: the structure they make is the one their source builds.
        Edit::Paste(_) => {}
        Edit::Several(edits) => {
            for e in edits {
                make(c, e)?;
            }
        }
    }
    Ok(())
}

/// An open program.
#[derive(Default)]
pub struct Document {
    /// Its file; `None`: not saved yet.
    pub path: Option<PathBuf>,
    /// The file it was read from as a copy (never its file, never written).
    pub from: Option<PathBuf>,
    content: Content,
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// Counts the structures a program run by its host was built to: a step of the history
    /// gives back its structure only where it is of the same.
    builds: u64,
    /// Counts the changes: what is made of it is as of one.
    version: u64,
    /// Of a program run by its host: the source's file, and how it runs until its session
    /// takes it.
    hosted: Option<PathBuf>,
    source: Option<Source>,
    /// Of a program: the settings its structure was given when it was opened.
    settings: Settings,
    /// Of a program: its source's text.
    code: Option<Code>,
    /// Of a program run by its host: its structure was edited since it was built.
    shaped: bool,
    /// What the editor sets beyond the boundary ([`Document::beyond`]), and the structure shown:
    /// its own with that over it.
    beyond: crate::boundary::Around,
    shown: BuiltStructure,
    /// Of a shipped program: an edit was asked of it since this was last taken.
    asks_own: bool,
}

/// What of `g` a program states, its parts in an order of their own: two programs building the
/// same structure state the same.
fn structure(g: &BuiltStructure) -> BuiltStructure {
    let mut g = BuiltStructure { topology: g.topology.clone(), inputs: g.inputs.clone(), nodes: g.nodes.clone(), groups: g.groups.clone(), edges: g.edges.clone(), outputs: g.outputs.clone(), ..BuiltStructure::default() };
    g.topology.units.sort_by_key(|u| u.name.clone());
    g.inputs.sort_by_key(|i| i.name.clone());
    g.nodes.sort_by_key(|n| n.id.clone());
    g.groups.sort_by_key(|n| n.name.clone());
    g.edges.sort_by_key(|e| EdgeId::of(e).to_string());
    g.outputs.sort_by_key(|o| o.0.clone());
    g
}

/// A new program's source: a renderer whose build is empty.
pub const NEW: &str = "//! A new program.
use mr_core::structure::{Build, Structure};

/// The renderer.
#[derive(Default)]
pub struct Renderer;

impl Build for Renderer {
    /// Builds it in `s`.
    fn build(&self, s: &Structure) {
    }
}
";

/// What an edit of a shipped program's document says: the editor makes it in the user's own copy.
const OF_OWN: &str = "a shipped program is edited as the user's own copy of it";

/// What an edit added to a program's source: what it made, the splice adding it, and where its
/// call is in that splice's text.
type Added = (Made, Splice, usize);

/// What a call of a program's source makes: an item, or a unit.
#[derive(Clone, Debug, PartialEq)]
pub enum Made {
    Item(Item),
    Unit(String),
}

impl Made {
    /// It with the node or input `from` named `to` (of an edge, at its ends).
    fn renamed(self, from: &Item, to: &Item) -> Made {
        let end = |e: &mut End, f: &str, t: &str| if e.node == f { e.node = t.into() };
        match (self, from, to) {
            (Made::Item(i), _, _) if i == *from => Made::Item(to.clone()),
            (Made::Item(Item::Edge(mut e)), Item::Node(f) | Item::Input(f), Item::Node(t) | Item::Input(t)) => {
                end(&mut e.from, f, t);
                end(&mut e.to, f, t);
                Made::Item(Item::Edge(e))
            }
            (m, _, _) => m,
        }
    }
}

/// A state of a document, to go back to: its structure, of the one built `build`th, and its
/// program's source.
#[derive(Clone)]
struct Step {
    content: Content,
    code: Option<Code>,
    build: u64,
}

/// A program's source as its document holds it: the text shown, and its file's. Of a program
/// run by its host, the text is the document: typed, saved, drafted and copied as it is; a
/// shipped program's is shown alone.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Code {
    /// As shown, typed or not.
    pub text: String,
    /// As its file held it when read or written last.
    pub saved: String,
    /// The file's text once it changed on disk under unsaved text: neither is written over the
    /// other until the user chooses ([`Typing`]).
    pub changed: Option<String>,
    /// Of a shipped program: shown, not edited; written to a file of the user's, that is opened.
    pub shipped: bool,
    /// When its file was looked at last, as the file said.
    stamp: Option<SystemTime>,
    /// The text the structure shown was built from, and the splices made since, in order:
    /// where a place it recorded is in the text now.
    pub(crate) built: String,
    moved: Vec<Splice>,
    /// What an edit added to the text since it was built, and where its call is now (the
    /// method's name): they are edited as those the structure recorded are.
    added: Vec<(Made, usize)>,
    /// The text what runs is the same as, its knobs set live and written into it.
    pub(crate) live: Option<String>,
    /// What the last edit of the structure could not write into the text, at which line.
    pub said: Option<String>,
    /// The line of the text where that is written, to go to.
    pub said_at: Option<u32>,
}

impl Code {
    /// Its text from now on `text`, how it moved kept.
    fn retext(&mut self, text: String) {
        let splice = Splice::between(&self.text, &text);
        self.spliced(text, splice.into_iter().collect());
    }

    /// Its text from now on `text`, made by `splices` in that order: how it moved kept, and
    /// where what was added is (gone where they took it out).
    fn spliced(&mut self, text: String, splices: Vec<Splice>) {
        let added = std::mem::take(&mut self.added).into_iter();
        self.added = added.filter_map(|(item, at)| splices.iter().try_fold(at, |a, s| s.moved(a)).map(|a| (item, a))).collect();
        self.moved.extend(splices);
        self.text = text;
    }

    /// The line of `was`, what it was before splices made since, that its line `line` is.
    fn line_in(&self, was: &Code, line: u32) -> u32 {
        let start = self.text.split_inclusive('\n').take(line.saturating_sub(1) as usize).map(str::len).sum();
        let at = self.moved[was.moved.len()..].iter().rev().fold(start, |at, s| s.before(at));
        was.text[..at].matches('\n').count() as u32 + 1
    }

    /// The line of its text the byte `at` is in.
    fn line_at(&self, at: usize) -> u32 {
        self.text[..at].matches('\n').count() as u32 + 1
    }

    /// Where `place`, recorded by the structure built from it, is in its text now, if its
    /// file is `file`; `None`: its text changed there since.
    fn here(&self, place: Place, file: &Path) -> Option<usize> {
        if !in_file(place.file, file) {
            return None;
        }
        let at = splice::offset_in(&self.built, place.line, place.column)?;
        self.moved.iter().try_fold(at, |at, s| s.moved(at))
    }
}

/// A change of a program's source in its document.
#[derive(Clone, Debug, PartialEq)]
pub enum Typing {
    /// The text as typed (not saved).
    Text(String),
    /// Its file changed under unsaved text: the file's taken, the text typed dropped.
    File,
    /// Its file changed under unsaved text: the text typed kept, to be saved over the file's.
    Mine,
}

/// Whether `place`, as the compiler gave its file, is in `file`.
fn in_file(place: &str, file: &Path) -> bool {
    same_file(Path::new(place), file)
}

/// The line of a place written `FILE:LINE:COLUMN` (or `FILE:LINE`) when its file is `file`.
pub fn line_in(at: &str, file: &Path) -> Option<u32> {
    let (rest, last) = at.rsplit_once(':')?;
    let last: u32 = last.parse().ok()?;
    let (path, line) = match rest.rsplit_once(':').map(|(p, l)| (p, l.parse::<u32>())) {
        Some((path, Ok(line))) => (path, line),
        _ => (rest, last),
    };
    in_file(path, file).then_some(line)
}

/// `edit` as the edits it makes in order, none several, a node duplicated written out as a node
/// added and what is set on it, by `c` as the edits before each leave it (made in it here). Of a
/// node no edit of those makes anew (its component the program's own, or split), the node and why.
fn flat(c: &mut Content, edit: &Edit) -> Result<Vec<Edit>, (String, String)> {
    if let Edit::Several(all) = edit {
        let all = all.iter().map(|e| flat(c, e)).collect::<Result<Vec<_>, _>>()?;
        return Ok(all.concat());
    }
    let parts = match edit {
        Edit::Insert(g) if plain(g) => made_by(g),
        Edit::DuplicateNode { id, to } => {
            let spec = node(&mut c.graph, id).map_err(|e| (id.clone(), e))?.clone();
            if mr_parts::library().component(&spec.component).is_none() {
                return Err((id.clone(), format!("`{}` is the program's own component: duplicated in the source", spec.component)));
            }
            if spec.by.is_some() || spec.of.is_some() {
                return Err((id.clone(), "a generic node: duplicated in the source".into()));
            }
            let nodes = vec![NodeSpec { id: to.clone(), ..spec }];
            made_by(&BuiltStructure { nodes, ..BuiltStructure::default() })
        }
        e => vec![e.clone()],
    };
    make(c, edit).map_err(|e| (String::new(), e))?;
    Ok(parts)
}

/// Whether the edits of a structure make all of `g`: no groups, no generic node told how it divides
/// or what it reads back, and units of devices alone, no fallback of a machine.
fn plain(g: &BuiltStructure) -> bool {
    let unit = |u: &UnitSpec| u.cores.is_none() && u.driver.is_none() && u.members.is_empty() && u.machine == mr_core::Machine::This;
    g.groups.is_empty() && g.nodes.iter().all(|n| n.by.is_none() && n.of.is_none()) && g.topology.units.iter().all(unit) && g.topology.fallbacks.is_empty()
}

/// The edits that make `g` ([`plain`]) beside what is there, in an order each finds
/// what it names made.
fn made_by(g: &BuiltStructure) -> Vec<Edit> {
    let mut all = vec![];
    for u in &g.topology.units {
        all.push(Edit::AddUnit { name: u.name.clone(), devices: u.devices.clone() });
    }
    for i in &g.inputs {
        all.push(Edit::AddInput { name: i.name.clone(), ty: i.ty.clone() });
        all.extend(i.fields.iter().map(|(f, v)| Edit::SetField { name: i.name.clone(), field: f.clone(), value: Some(*v) }));
    }
    for n in &g.nodes {
        all.push(Edit::AddNode { id: n.id.clone(), component: n.component.clone() });
        all.extend(n.knobs.iter().map(|(k, v)| Edit::SetKnob { id: n.id.clone(), knob: k.clone(), value: Some(*v) }));
        all.extend(n.unit.iter().map(|u| Edit::SetUnit { id: n.id.clone(), unit: Some(u.clone()) }));
        all.extend(n.api.iter().map(|a| Edit::SetApi { id: n.id.clone(), api: Some(a.clone()) }));
        all.extend((!n.on.is_empty()).then(|| Edit::SetDevices { id: n.id.clone(), on: n.on.clone() }));
    }
    for e in &g.edges {
        let id = EdgeId::of(e);
        all.push(Edit::Bind(id.clone()));
        all.extend((Timing::of(e) != Timing::InFrame).then(|| Edit::SetTiming { edge: id.clone(), timing: Timing::of(e) }));
        all.extend(e.fuse.map(|f| Edit::SetFusion { edge: id.clone(), fuse: Some(f) }));
        all.extend(e.knobs.iter().map(|(k, v)| Edit::SetEdgeKnob { edge: id.clone(), knob: k.clone(), value: Some(*v) }));
        all.extend(e.observe.iter().map(|o| Edit::Observe { edge: id.clone(), name: Some(o.clone()) }));
        for (k, gate) in e.gates.iter().enumerate() {
            all.push(Edit::AddGate { edge: id.clone() });
            all.extend(gate.knobs.iter().map(|(n, v)| Edit::SetGateKnob { edge: id.clone(), gate: k, knob: n.clone(), value: Some(*v) }));
        }
    }
    for (name, from) in &g.outputs {
        all.push(Edit::AddOutput { name: name.clone(), from: from.clone() });
    }
    all
}

/// Where the source made what `edit` changes in `g`, if it recorded that.
fn made_at(g: &BuiltStructure, edit: &Edit) -> Option<mr_core::source::Place> {
    let node = |id: &str| g.nodes.iter().find(|n| n.id == id).and_then(|n| n.places.made);
    let edge = |e: &EdgeId| g.edges.iter().find(|x| EdgeId::of(x) == *e).and_then(|x| x.places.made);
    let input = |name: &str| g.inputs.iter().find(|i| i.name == name).and_then(|i| i.places.made);
    let unit = |name: &str| g.topology.units.iter().find(|u| u.name == name).and_then(|u| u.places.made);
    match edit {
        Edit::RemoveNode { id } | Edit::RenameNode { id, .. } | Edit::DuplicateNode { id, .. } | Edit::SetComponent { id, .. } => node(id),
        Edit::SetUnit { id, .. } | Edit::SetApi { id, .. } | Edit::SetDevices { id, .. } => node(id),
        Edit::SetKnob { id, .. } | Edit::SetKnobMode { id, .. } => node(id),
        Edit::Unbind(e) | Edit::Rebind { edge: e, .. } | Edit::SetTiming { edge: e, .. } | Edit::SetFusion { edge: e, .. } => edge(e),
        Edit::SetEdgeKnob { edge: e, .. } | Edit::AddGate { edge: e } | Edit::RemoveGate { edge: e, .. } => edge(e),
        Edit::SetGateKnob { edge: e, .. } | Edit::Observe { edge: e, .. } => edge(e),
        Edit::RemoveUnit { name } | Edit::RenameUnit { name, .. } | Edit::SetUnitDevices { name, .. } => unit(name),
        Edit::RemoveInput { name } | Edit::RenameInput { name, .. } | Edit::SetInputType { name, .. } | Edit::SetField { name, .. } => input(name),
        Edit::Several(all) => all.iter().find_map(|e| made_at(g, e)),
        _ => None,
    }
}

impl Document {
    /// Read from a file. A shipped program is read as a copy, edited as the user's own (its source
    /// in a file of theirs, that is opened), and so is a graph kept as source
    /// ([`crate::graphs::kept`]); any other source run by its host is its file, its text saved ([`Code`]).
    pub fn open(path: impl Into<PathBuf>) -> Result<Document, String> {
        Document::open_with(path, &Settings::default())
    }

    /// [`Document::open`], a program's structure given `settings` (the editor's `open PATH
    /// SETTINGS...`: [`opened`]).
    pub fn open_with(path: impl Into<PathBuf>, settings: &Settings) -> Result<Document, String> {
        Document::opened_built(path.into(), settings, true)
    }

    /// A program's source opened not built: its structure empty, nothing runs until its
    /// file is written and it built.
    pub fn unbuilt(path: &Path) -> Result<Document, String> {
        Document::opened_built(path.into(), &Settings::default(), false)
    }

    fn opened_built(path: PathBuf, settings: &Settings, build: bool) -> Result<Document, String> {
        let said = |e: String| format!("{}: {e}", path.display());
        let (content, source, code) = read_built(&path, settings, build).map_err(said)?;
        let hosted = source.as_ref().map(|s| s.file.clone());
        // A source run by its host is its file; a shipped program is read as a copy, and so is a
        // graph kept as source.
        let copy = is_program(&path) && hosted.is_none() || crate::graphs::kept(&path);
        let (path, from) = if copy { (None, Some(path)) } else { (Some(path), None) };
        let stamp = hosted.as_deref().and_then(stamp);
        let code = code.map(|text| Code { saved: text.clone(), built: text.clone(), text, shipped: hosted.is_none(), stamp, ..Code::default() });
        let mut doc = Document { path, from, content, hosted, source, settings: settings.clone(), code, ..Document::default() };
        doc.reshow();
        Ok(doc)
    }

    /// The settings it was opened with ([`Document::open_with`]).
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Of a program, its source's text.
    pub fn code(&self) -> Option<&Code> {
        self.code.as_ref()
    }

    /// Changes its source's text, a step of its history as an edit of its structure is; refused where it
    /// is a shipped program's (it asks for the user's own copy, [`Document::asks_own`]) or there
    /// is no change of the file to choose by.
    pub fn type_code(&mut self, typing: &Typing) -> Result<(), String> {
        let before = Step { content: self.content.clone(), code: self.code.clone(), build: self.builds };
        let Some(code) = self.code.as_mut() else { return Err("it has no source".into()) };
        match typing {
            Typing::Text(text) if *text == code.text => return Ok(()),
            Typing::Text(_) if code.shipped => {
                self.asks_own = true;
                return Err(OF_OWN.into());
            }
            Typing::Text(text) => code.retext(text.clone()),
            Typing::File | Typing::Mine => {
                let file = code.changed.take().ok_or("its file did not change under the text typed")?;
                if *typing == Typing::File {
                    code.retext(file.clone());
                }
                code.saved = file;
            }
        }
        if before.code.as_ref().is_some_and(|c| c.text != code.text) {
            code.said = None;
            self.undo.push(before);
            self.redo.clear();
        }
        self.version += 1;
        Ok(())
    }

    /// Looks at its source's file, if it changed: taken where nothing is typed unsaved, else
    /// held beside the text typed ([`Code::changed`]). Whether it changed under unsaved text
    /// now.
    pub fn look(&mut self) -> bool {
        let (Some(file), Some(code)) = (self.path.as_ref().filter(|_| self.hosted.is_some()), self.code.as_mut()) else { return false };
        let now = stamp(file);
        if now == code.stamp {
            return false;
        }
        code.stamp = now;
        // Not a plain file (a pipe): not read here, where reading it could wait.
        if !fs::metadata(file).is_ok_and(|m| m.is_file()) {
            return false;
        }
        let Ok(text) = fs::read_to_string(file) else { return false };
        let on_disk = code.changed.as_ref().unwrap_or(&code.saved);
        if text == *on_disk {
            return false;
        }
        if text == code.text || code.text == code.saved {
            // Written from here, or nothing typed: the file's.
            code.retext(text.clone());
            (code.saved, code.changed) = (text, None);
            self.version += 1;
            return false;
        }
        code.changed = Some(text);
        true
    }

    /// Whether the file of a place, `file`, is its source's: a hosted program's file, or the
    /// shipped program's own.
    fn of_source(&self, file: &str) -> bool {
        match (self.hosted(), self.shipped()) {
            (Some(own), _) => in_file(file, own),
            (None, Some(name)) => Path::new(file).ends_with(Path::new("programs").join(format!("{name}.rs"))),
            (None, None) => false,
        }
    }

    /// Where the call that made `made` was in the source the structure was built from; none of
    /// what was added since.
    pub fn place_of(&self, made: &Made) -> Option<Place> {
        let g = self.graph();
        match made {
            Made::Item(Item::Node(id)) => g.nodes.iter().find(|n| n.id == *id)?.places.made,
            Made::Item(Item::Input(name)) => g.inputs.iter().find(|i| i.name == *name)?.places.made,
            Made::Item(Item::Edge(id)) => g.edges.iter().find(|e| EdgeId::of(e) == *id)?.places.made,
            Made::Item(Item::Output(name)) => g.places.said(Call::Output, name),
            Made::Unit(name) => g.topology.units.iter().find(|u| u.name == *name)?.places.made,
        }
    }

    /// The line of its source as it is now whose call made `made`; none where that is another
    /// file's or its text changed there since it was built.
    pub fn line_of(&self, made: &Made) -> Option<u32> {
        let code = self.code.as_ref()?;
        let at = match (self.place_of(made), self.hosted()) {
            (Some(place), Some(file)) => code.here(place, file)?,
            // A shipped program's text is as it was built.
            (Some(place), None) => return self.of_source(place.file).then_some(place.line),
            (None, _) => code.added.iter().find(|a| a.0 == *made)?.1,
        };
        Some(code.line_at(at))
    }

    /// Why what `made` is cannot be changed beside its line, so that its source is edited by hand:
    /// made in another file, or by a call that makes several (a loop, a helper called again).
    pub fn by_hand(&self, made: &Made) -> Option<String> {
        self.by_hand_at(self.place_of(made)?)
    }

    fn by_hand_at(&self, place: Place) -> Option<String> {
        if !self.of_source(place.file) {
            return Some(format!("{place}: made in another file: edited there"));
        }
        let g = self.graph();
        let nodes = g.nodes.iter().map(|n| n.places.made).chain(g.inputs.iter().map(|i| i.places.made));
        let edges = g.edges.iter().map(|e| e.places.made);
        let outputs = g.outputs.iter().map(|o| g.places.said(Call::Output, &o.0));
        let units = g.topology.units.iter().map(|u| u.places.made);
        let there = nodes.chain(edges).chain(outputs).chain(units).filter(|p| *p == Some(place)).count();
        let name = self.hosted().map_or(place.file.to_string(), |f| f.display().to_string());
        (there > 1).then(|| format!("{name}:{}: one call there makes several (a loop): how many and what each is, is edited in the source", place.line))
    }

    /// What its source makes, but for its edges: units, inputs, nodes and outputs.
    pub fn stands(&self) -> Vec<Made> {
        let g = self.graph();
        let units = g.topology.units.iter().map(|u| Made::Unit(u.name.clone()));
        let inputs = g.inputs.iter().map(|i| Item::Input(i.name.clone()));
        let nodes = g.nodes.iter().map(|n| Item::Node(n.id.clone()));
        let outputs = g.outputs.iter().map(|o| Item::Output(o.0.clone()));
        units.chain(inputs.chain(nodes).chain(outputs).map(Made::Item)).collect()
    }

    /// What its source makes ([`Document::stands`]), what one call of it made together, in the
    /// order made: one thing, or the several of a loop.
    pub fn together(&self) -> Vec<Vec<Made>> {
        let mut all: Vec<(Option<Place>, Vec<Made>)> = vec![];
        for made in self.stands() {
            let at = self.place_of(&made);
            match all.iter_mut().find(|g| at.is_some() && g.0 == at) {
                Some(g) => g.1.push(made),
                None => all.push((at, vec![made])),
            }
        }
        all.into_iter().map(|g| g.1).collect()
    }

    /// The items its source made at `line` of its text: nodes, inputs, outputs and edges.
    pub fn made_on(&self, line: u32) -> Vec<Item> {
        let edges = self.graph().edges.iter().map(|e| Made::Item(Item::Edge(EdgeId::of(e))));
        let here = self.stands().into_iter().chain(edges).filter(|m| self.line_of(m) == Some(line));
        here.filter_map(|m| if let Made::Item(i) = m { Some(i) } else { None }).collect()
    }

    /// The lines of its source that made `items`, in order, each once.
    pub fn lines_of(&self, items: &[Item]) -> Vec<u32> {
        let mut lines: Vec<u32> = items.iter().filter_map(|i| self.line_of(&Made::Item(i.clone()))).collect();
        lines.sort_unstable();
        lines.dedup();
        lines
    }

    /// Of `reasons` those at a line of its source, by line: a build's diagnostic at its own, one
    /// naming a node, an edge or a unit at the line that made it; what is said alike of several
    /// made there, once.
    pub fn diagnosed(&self, reasons: &[mr_core::Invalid]) -> Vec<(u32, String)> {
        use crate::describe::{Place as Named, places};
        let made = |p: Named| match p {
            Named::Item(item, _) => self.line_of(&Made::Item(item)),
            Named::Unit(name) => self.line_of(&Made::Unit(name)),
        };
        let lines = |at: &str| -> Vec<u32> {
            let own = self.hosted().and_then(|file| line_in(at, file));
            let mut all = own.map_or_else(|| places(self.graph(), at).into_iter().filter_map(made).collect(), |l| vec![l]);
            all.sort_unstable();
            all.dedup();
            all
        };
        let mut all = vec![];
        for said in reasons.iter().flat_map(|r| lines(&r.at).into_iter().map(|l| (l, r.reason.clone()))) {
            if !all.contains(&said) {
                all.push(said);
            }
        }
        all
    }

    /// The text of the lines of its source that made `items`, as copied (of a shipped program
    /// too); `None`: it has no source.
    pub fn source_lines(&self, items: &[Item]) -> Option<String> {
        let code = self.code.as_ref()?;
        let text: Vec<&str> = code.text.lines().collect();
        let lines = self.lines_of(items).into_iter().filter_map(|l| text.get(l as usize - 1).copied());
        Some(lines.collect::<Vec<_>>().join("\n"))
    }

    /// Of a shipped program, its name.
    pub fn shipped(&self) -> Option<&'static str> {
        self.code.as_ref().filter(|c| c.shipped)?;
        mr_parts::program_at(self.from.as_ref()?).ok().flatten().map(|p| p.name)
    }

    /// Whether an edit was asked of it, a shipped program, since this was last asked: one to be
    /// made in the user's own copy of it.
    pub(crate) fn asks_own(&mut self) -> bool {
        std::mem::take(&mut self.asks_own)
    }

    /// Whether it is of a source that did not build as it was opened (before its session takes
    /// how it runs).
    pub(crate) fn did_not_build(&self) -> bool {
        self.source.as_ref().is_some_and(|s| s.host.is_none())
    }

    /// The file of the source it is the program of, run by its host.
    pub fn hosted(&self) -> Option<&Path> {
        self.hosted.as_deref()
    }

    /// How its program runs, taken once (by its session).
    pub fn take_source(&mut self) -> Option<Source> {
        self.source.take()
    }

    /// The structure its source builds now, built from the source's text `text`, its program
    /// shown: its structure from now on, saved as it is; a step of the history before gives back
    /// its source's text alone.
    /// Where the structure was edited since it was built and the build gives another,
    /// that is said (once): the build's is shown whatever was.
    pub fn rebuilt(&mut self, graph: BuiltStructure, text: &str) -> Option<String> {
        let edited = std::mem::take(&mut self.shaped);
        let other = edited && structure(&graph) != structure(&self.content.graph);
        self.content.graph = graph;
        self.reshow();
        self.builds += 1;
        if let Some(code) = self.code.as_mut() {
            code.built = text.into();
            code.moved = Splice::between(text, &code.text).into_iter().collect();
            (code.live, code.added) = (None, vec![]);
        }
        self.version += 1;
        other.then(|| "the source builds another structure than the edits made: the one it builds is shown".into())
    }

    /// This one as a copy of what it was read from: of no file of its own, saving it as that file
    /// refused.
    pub(crate) fn into_copy(mut self) -> Document {
        self.from = self.path.take().or(self.from);
        self
    }

    /// Of the program's source `path`, given `settings`, with `text` in place of its own, typed.
    pub(crate) fn draft(path: &Path, settings: &Settings, text: &str) -> Result<Document, String> {
        let mut doc = Document::open_with(path, settings)?;
        doc.type_code(&Typing::Text(text.into()))?;
        Ok(doc)
    }

    /// What its draft keeps: its source's text.
    pub(crate) fn draft_text(&self) -> String {
        self.text()
    }

    pub fn content(&self) -> &Content {
        &self.content
    }

    /// The structure shown and run: its own, what the editor sets beyond the boundary over it
    /// ([`Document::beyond`]).
    pub fn graph(&self) -> &BuiltStructure {
        &self.shown
    }

    /// Takes what the editor sets beyond the boundary of its structure ([`crate::boundary::Around`]:
    /// the values of input nodes' fields, the edges observed), shown over what the program says;
    /// none of it is in the program's source.
    pub fn beyond(&mut self, around: &crate::boundary::Around) {
        if (&around.fields, &around.observed) != (&self.beyond.fields, &self.beyond.observed) {
            (self.beyond.fields, self.beyond.observed) = (around.fields.clone(), around.observed.clone());
            self.reshow();
            self.version += 1;
        }
    }

    /// Makes the structure shown anew of its own and what the editor sets.
    fn reshow(&mut self) {
        self.shown = self.content.graph.clone();
        self.beyond.over(&mut self.shown);
    }

    /// Its program's source's text (empty: it has none).
    pub fn text(&self) -> String {
        self.code.as_ref().map_or(String::new(), |c| c.text.clone())
    }

    /// Changes with every change of it.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Whether it differs from its file (an empty graph never saved does not); of a program
    /// run by its host, whether its source's text does.
    pub fn dirty(&self) -> bool {
        self.code.as_ref().is_some_and(|c| self.hosted.is_some() && c.text != c.saved)
    }

    /// How a list of open programs names it: its file's name, or that it has none.
    pub fn name(&self) -> String {
        let stem = |p: &PathBuf| p.file_stem().map(|s| s.to_string_lossy().into_owned());
        match (self.path.as_ref().and_then(stem), self.from.as_ref().and_then(stem)) {
            (Some(stem), _) => stem,
            (None, Some(from)) => format!("{from} (copy)"),
            (None, None) => "new program".into(),
        }
    }

    /// Makes `edit`; refused, nothing is changed. Of a program run by its host, it is made in
    /// its source's text ([`Document::edit_source`]); of a shipped program, one that can be made
    /// asks for the user's own copy, where it is made ([`Document::asks_own`]).
    pub fn edit(&mut self, edit: &Edit) -> Result<(), String> {
        // Applied to the structure shown at once, and spliced into its source: refused by
        // either, neither changes.
        let to = apply(&self.content, edit)?;
        if self.code.as_ref().is_some_and(|c| c.shipped) {
            if to == self.content && !matches!(edit, Edit::Paste(_)) {
                return Ok(());
            }
            self.asks_own = true;
            return Err(OF_OWN.into());
        }
        let code = match self.hosted.clone() {
            Some(file) => Some(self.edit_source(&file, edit)?),
            None if matches!(edit, Edit::Paste(_)) => return Err("source lines are pasted into a program's source; this has none".into()),
            None => self.code.clone(),
        };
        if to != self.content || code != self.code {
            let code = std::mem::replace(&mut self.code, code);
            self.undo.push(Step { content: std::mem::replace(&mut self.content, to), code, build: self.builds });
            self.reshow();
            self.redo.clear();
            self.version += 1;
            self.shaped |= self.hosted.is_some();
        }
        Ok(())
    }

    /// `edit` made in its source's text (the structure shown takes it as any does): a
    /// built node's knob, set live, is written into the literal of the call setting it (a call
    /// added where none does); where it can be set alone (a value computed, a call in a loop) it
    /// is set live alone and [`Code::said`] says at which line. A structural edit (and a knob of
    /// a node not built yet) is written into the text ([`Document::structure_splices`]), the
    /// next build's structure shown in place of the one shown. Anything else is refused at its
    /// line.
    fn edit_source(&self, file: &Path, edit: &Edit) -> Result<Code, String> {
        let mut code = self.code.clone().ok_or("a program run by its host without its source")?;
        (code.said, code.said_at) = (None, None);
        let mut cut = vec![];
        let mut unwritten = vec![];
        // The content the whole edit leaves.
        let mut after = self.content.clone();
        let all = flat(&mut after, edit).map_err(|(id, why)| {
            let made = self.content.graph.nodes.iter().find(|n| n.id == id).and_then(|n| n.places.made);
            let at = made.and_then(|p| code.here(p, file)).map(|at| format!(":{}", code.text[..at].matches('\n').count() + 1));
            format!("{}{}: {why}", file.display(), at.unwrap_or_default())
        })?;
        for e in &all {
            let knob = match e {
                Edit::SetKnob { id, knob, value } => Some((id, knob, value.map(Value::Number))),
                Edit::SetKnobMode { id, knob, mode } => Some((id, knob, Some(Value::Word(mode.clone())))),
                _ => None,
            };
            // A node's knob is set live where the node runs (it is built); else written alone.
            let built = |id: &String| self.content.graph.nodes.iter().any(|n| n.id == *id && n.places.made.is_some());
            let Some((id, knob, value)) = knob.filter(|k| built(k.0)) else {
                let (splices, new) = self.structure_splices(&code, file, e, &after.graph, &mut cut)?;
                let (text, made) = splice::made(&code.text, splices);
                // Where what it adds is in the text made.
                let new = new.and_then(|(item, by, within)| {
                    let k = made.iter().position(|s| *s == by)?;
                    made[k + 1..].iter().try_fold(by.at.start + within, |a, s| s.moved(a)).map(|a| (item, a))
                });
                code.spliced(text, made);
                if let Some((from, to)) = e.renames() {
                    code.added = std::mem::take(&mut code.added).into_iter().map(|(m, at)| (m.renamed(&from, &to), at)).collect();
                }
                if let Edit::RenameUnit { name, to } = e {
                    code.added.iter_mut().filter(|a| a.0 == Made::Unit(name.clone())).for_each(|a| a.0 = Made::Unit(to.clone()));
                }
                code.added.extend(new);
                code.live = None;
                continue;
            };
            let live = code.text == code.built || code.live.as_ref() == Some(&code.text);
            match self.knob_splices(&code, file, id, knob, value.as_ref()) {
                Ok(splices) => {
                    let (text, made) = splice::made(&code.text, splices);
                    code.spliced(text, made);
                    code.live = live.then(|| code.text.clone());
                }
                Err(why) => unwritten.push((id, knob, why)),
            }
        }
        let set = |of: String, knob: &str, why: &str| format!("knob {knob} of {of} is set live, not written into the source: {why}");
        code.said = match &unwritten[..] {
            [] => None,
            // Of several alike, once.
            [(first, knob, why), .., (last, ..)] if unwritten.iter().all(|u| (u.1, &u.2) == (*knob, why)) => {
                Some(set(format!("{} nodes ({first} to {last})", unwritten.len()), knob, why))
            }
            all => Some(all.iter().map(|(id, knob, why)| set(format!("node {id}"), knob, why)).collect::<Vec<_>>().join("; ")),
        };
        code.said_at = unwritten.first().and_then(|(id, knob, _)| {
            let places = &self.content.graph.nodes.iter().find(|n| n.id == **id)?.places;
            Some(code.line_at(code.here(places.said(Call::Knob, knob).or(places.made)?, file)?))
        });
        Ok(code)
    }

    /// The splices writing knob `knob` of node `id` into `code` (`None`: its default), by the
    /// places its structure recorded: refused, at which line.
    fn knob_splices(&self, code: &Code, file: &Path, id: &str, knob: &str, value: Option<&Value>) -> Result<Vec<Splice>, String> {
        let g = self.graph();
        let node = g.nodes.iter().find(|n| n.id == id).ok_or(format!("no node `{id}`"))?;
        let made = node.places.made.ok_or("it was made by no recorded call")?;
        let said = node.places.said(Call::Knob, knob);
        let shared = |p: Option<Place>| g.nodes.iter().filter(|n| p.is_some() && [n.places.made, n.places.said(Call::Knob, knob)].contains(&p)).count() > 1;
        if shared(Some(made)) || shared(said) {
            return Err(format!("line {}: one call there makes several nodes (a loop)", said.unwrap_or(made).line));
        }
        let moved = |p: Place| code.here(p, file).ok_or(format!("line {}: the text changed there since it was built", p.line));
        let source = Text::read(&code.text)?;
        let at = |(line, why): splice::Refused| format!("line {}: {why}", if line == 0 { made.line } else { line });
        source.set(moved(made)?, said.map(moved).transpose()?, Call::Knob, Some(knob), value).map_err(at)
    }

    /// The splices making the structural edit `edit` in `code`, where the calls concerned are
    /// plain: each made once (no loop), by a call in `file` the structure recorded or by an
    /// edit made here since it was built ([`Code::added`]); `cut`: the edges taken out by the
    /// edit so far. What is added goes at the end of the function building the structure, by the
    /// rule of a paste ([`splice::Source::paste`]). With them what it adds: what it made, the
    /// splice adding it and where its call is in that splice's text. Refused at its line.
    /// `after`: the structure the whole edit leaves.
    fn structure_splices(&self, code: &Code, file: &Path, edit: &Edit, after: &BuiltStructure, cut: &mut Vec<EdgeId>) -> Result<(Vec<Splice>, Option<Added>), String> {
        use mr_core::source::Places;
        let (g, name) = (&self.content.graph, file.display().to_string());
        let source = Text::read(&code.text).map_err(|e| format!("{name}: {e}"))?;
        // The line as the text stood before this edit, some of which may be made in `code`.
        let shown = |line| self.code.as_ref().map_or(line, |was| code.line_in(was, line));
        let at = |(line, why): splice::Refused| format!("{name}:{}: {why}", shown(line));
        let moved = |p: Place| code.here(p, file).ok_or(format!("{name}:{}: the text changed there since it was built: save it to build it", p.line));
        let added = |m: &Made| code.added.iter().find(|a| a.0 == *m).map(|a| a.1);
        let item = |i: Item| Made::Item(i);
        // Where the call that made it is now: one the structure recorded, or one added since.
        let plain = |m: Made, made: Option<Place>| -> Result<usize, String> {
            let Some(made) = made else {
                return added(&m).ok_or(format!("{name}: made by no call the source recorded: edited in the source"));
            };
            self.by_hand_at(made).map_or_else(|| moved(made), Err)
        };
        let said = |p: Option<&Places>, call: Call, of: &str| p.and_then(|p| p.said(call, of)).map(moved).transpose();
        let places = |id: &str| g.nodes.iter().find(|n| n.id == id).map(|n| &n.places);
        let node = |id: &str| plain(item(Item::Node(id.into())), places(id).and_then(|p| p.made));
        let inputs = |n: &str| g.inputs.iter().find(|i| i.name == n).map(|i| &i.places);
        let input = |n: &str| plain(item(Item::Input(n.into())), inputs(n).and_then(|p| p.made));
        let output = |n: &str| plain(item(Item::Output(n.into())), g.places.said(Call::Output, n));
        let unit = |n: &str| plain(Made::Unit(n.into()), g.topology.units.iter().find(|u| u.name == n).and_then(|u| u.places.made));
        // What an end is made by: an input's value, or a node's output.
        let from = |e: &End| match g.inputs.iter().any(|i| i.name == e.node) || added(&item(Item::Input(e.node.clone()))).is_some() {
            true => Ok((input(&e.node)?, None)),
            false => Ok::<_, String>((node(&e.node)?, Some(e.port.clone()))),
        };
        let taken = |n: &str| free(g, n).is_err() || [Item::Node(n.into()), Item::Input(n.into())].into_iter().any(|i| added(&item(i)).is_some());
        let unused = |n: &str| match taken(n) {
            true => Err(format!("`{n}` is the name of a node or an input already")),
            false => Ok(()),
        };
        let bare = |e: &EdgeSpec| e.fuse.is_none() && !(e.iterated || e.late || e.asynchronous) && e.knobs.is_empty() && e.gates.is_empty() && e.observe.is_none();
        // The edges there are now: built and not taken out since, or added since.
        let kept = g.edges.iter().filter(|e| e.places.made.is_none_or(|m| code.here(m, file).is_some()));
        let mut edges: Vec<(EdgeId, Option<Place>)> = kept.map(|e| (EdgeId::of(e), e.places.made)).collect();
        let since: Vec<_> = code.added.iter().filter_map(|a| match &a.0 {
            Made::Item(Item::Edge(e)) if !edges.iter().any(|x| x.0 == *e) => Some((e.clone(), None)),
            _ => None,
        }).collect();
        edges.extend(since);
        edges.retain(|e| !cut.contains(&e.0));
        let edge = |id: &EdgeId| edges.iter().find(|e| e.0 == *id).ok_or(format!("no edge {id}")).and_then(|e| plain(item(Item::Edge(id.clone())), e.1));
        // The splices, and what they made by the call `call` in their text.
        let making = |splices: Vec<Splice>, m: Made, call: &str| {
            let new = splices.iter().find_map(|s| s.with.find(call).map(|i| (m.clone(), s.clone(), i + 1)));
            Ok((splices, new))
        };
        // The call at `made` of node `id` is not taken out or changed while it defines the
        // component of another node: nothing else would define it.
        let kept_defined = |id: &str, made: usize| -> Result<(), String> {
            let Some(spec) = g.nodes.iter().find(|n| n.id == id) else { return Ok(()) };
            let component = &spec.component;
            let other = after.nodes.iter().find(|n| n.id != id && n.component == *component);
            match other {
                Some(other) if source.defines(made, component).map_err(at)? => Err(at((source.line(made), format!("`{}` is a node of `{component}`, which is defined there: edited in the source", other.id)))),
                _ => Ok(()),
            }
        };
        match edit {
            Edit::AddNode { id, component } => {
                unused(id)?;
                making(source.add_node(component, id).map_err(at)?, item(Item::Node(id.clone())), &format!(".{}", source.placing(component)))
            }
            Edit::AddInput { name: n, ty } => {
                unused(n)?;
                making(source.add_input(ty, n, &[]).map_err(at)?, item(Item::Input(n.clone())), ".input(")
            }
            Edit::AddUnit { name: n, devices } => {
                if g.topology.units.iter().any(|u| u.name == *n) || added(&Made::Unit(n.clone())).is_some() {
                    return Err(format!("`{n}` is the name of a unit already"));
                }
                making(source.add_unit(devices, n).map_err(at)?, Made::Unit(n.clone()), ".unit(")
            }
            Edit::AddOutput { name: n, from: end } => {
                if g.outputs.iter().any(|o| o.0 == *n) || added(&item(Item::Output(n.clone()))).is_some() {
                    return Err(format!("`{n}` is the name of an output already"));
                }
                let (made, out) = from(end)?;
                making(source.add_output(made, out.as_deref(), n).map_err(at)?, item(Item::Output(n.clone())), ".output(")
            }
            Edit::SetField { name: n, field, value } => {
                if inputs(n).is_some_and(|p| p.made.is_some()) {
                    return Err(format!("`{n}`'s fields are set by the editor beside the program (`input-field`), not in its source"));
                }
                let value = value.map(Value::Number);
                Ok((source.set(input(n)?, said(inputs(n), Call::Field, field)?, Call::Field, Some(field), value.as_ref()).map_err(at)?, None))
            }
            Edit::SetUnit { id, unit: u } => {
                let value = u.as_deref().map(unit).transpose()?.map(Value::Bound);
                Ok((source.set(node(id)?, said(places(id), Call::Within, "")?, Call::Within, None, value.as_ref()).map_err(at)?, None))
            }
            // Of a node added since it was built (one built is set live).
            Edit::SetKnob { id, knob, value } => {
                let value = value.map(Value::Number);
                Ok((source.set(node(id)?, None, Call::Knob, Some(knob), value.as_ref()).map_err(at)?, None))
            }
            Edit::SetKnobMode { id, knob, mode } => {
                Ok((source.set(node(id)?, None, Call::Knob, Some(knob), Some(&Value::Word(mode.clone()))).map_err(at)?, None))
            }
            Edit::SetApi { id, api } => {
                let value = api.clone().map(Value::Word);
                Ok((source.set(node(id)?, said(places(id), Call::Api, "")?, Call::Api, None, value.as_ref()).map_err(at)?, None))
            }
            Edit::SetDevices { id, on } => {
                let value = (!on.is_empty()).then(|| Value::Words(on.clone()));
                Ok((source.set(node(id)?, said(places(id), Call::On, "")?, Call::On, None, value.as_ref()).map_err(at)?, None))
            }
            Edit::SetUnitDevices { name: n, devices } => Ok((source.devices(unit(n)?, devices).map_err(at)?, None)),
            Edit::SetTiming { edge: id, timing } => {
                let made = edge(id)?;
                let mut splices = vec![];
                for (call, is) in [(Call::Iterated, Timing::Iterated), (Call::Late, Timing::Late), (Call::Asynchronous, Timing::Async)] {
                    let value = (*timing == is).then_some(Value::Nothing);
                    splices.extend(source.set(made, None, call, None, value.as_ref()).map_err(at)?);
                }
                Ok((splices, None))
            }
            Edit::SetFusion { edge: id, fuse } => {
                let made = edge(id)?;
                let mut splices = vec![];
                for (call, is) in [(Call::Fuse, true), (Call::Apart, false)] {
                    let value = (*fuse == Some(is)).then_some(Value::Nothing);
                    splices.extend(source.set(made, None, call, None, value.as_ref()).map_err(at)?);
                }
                Ok((splices, None))
            }
            Edit::SetEdgeKnob { edge: id, knob, value } => {
                let value = value.map(Value::Number);
                Ok((source.set(edge(id)?, None, Call::Knob, Some(knob), value.as_ref()).map_err(at)?, None))
            }
            Edit::Observe { edge: id, name: n } => {
                if g.edges.iter().any(|e| EdgeId::of(e) == *id && e.places.made.is_some()) {
                    return Err(format!("{id} is observed by the editor beside the program (`observe`), not in its source"));
                }
                let value = n.clone().map(Value::Word);
                Ok((source.set(edge(id)?, None, Call::Observe, None, value.as_ref()).map_err(at)?, None))
            }
            Edit::AddGate { edge: id } => Ok((source.add_gate(edge(id)?).map_err(at)?, None)),
            Edit::SetGateKnob { edge: id, gate, knob, value } => {
                let value = value.map(Value::Number);
                Ok((source.gate_knob(edge(id)?, *gate, knob, value.as_ref()).map_err(at)?, None))
            }
            Edit::RemoveGate { edge: id, gate } => Ok((source.remove_gate(edge(id)?, *gate).map_err(at)?, None)),
            Edit::RemoveUnit { name: n } => Ok((source.remove(unit(n)?, &[]).map_err(at)?, None)),
            Edit::RenameUnit { name: n, to } => {
                if to == n {
                    return Ok((vec![], None));
                }
                if g.topology.units.iter().any(|u| u.name == *to) || added(&Made::Unit(to.clone())).is_some() {
                    return Err(format!("`{to}` is the name of a unit already"));
                }
                let places = g.topology.units.iter().find(|u| u.name == *n).map(|u| &u.places);
                Ok((source.rename(unit(n)?, said(places, Call::Named, "")?, to).map_err(at)?, None))
            }
            Edit::SetOutputFrom { name: n, from: end } => {
                let (made, out) = from(end)?;
                Ok((source.output_from(output(n)?, made, out.as_deref()).map_err(at)?, None))
            }
            Edit::Describe(words) => Ok((vec![source.describe(words)], None)),
            Edit::RemoveNode { id } => {
                let made = node(id)?;
                kept_defined(id, made)?;
                let touching: Vec<_> = edges.iter().filter(|e| e.0.from.node == *id || e.0.to.node == *id).cloned().collect();
                let at_it = touching.iter().map(|e| plain(item(Item::Edge(e.0.clone())), e.1)).collect::<Result<Vec<_>, _>>()?;
                cut.extend(touching.into_iter().map(|e| e.0));
                Ok((source.remove(made, &at_it).map_err(at)?, None))
            }
            Edit::RemoveInput { name: n } => {
                let made = input(n)?;
                let touching: Vec<_> = edges.iter().filter(|e| e.0.from.node == *n).cloned().collect();
                let at_it = touching.iter().map(|e| plain(item(Item::Edge(e.0.clone())), e.1)).collect::<Result<Vec<_>, _>>()?;
                cut.extend(touching.into_iter().map(|e| e.0));
                Ok((source.remove(made, &at_it).map_err(at)?, None))
            }
            Edit::SetComponent { id, component } => {
                let made = node(id)?;
                kept_defined(id, made)?;
                Ok((source.argument(made, component).map_err(at)?, None))
            }
            Edit::SetInputType { name: n, ty } => Ok((source.argument(input(n)?, ty).map_err(at)?, None)),
            Edit::RemoveOutput { name: n } => Ok((source.remove(output(n)?, &[]).map_err(at)?, None)),
            Edit::RenameNode { id, to } => {
                if to == id {
                    return Ok((vec![], None));
                }
                unused(to)?;
                Ok((source.rename(node(id)?, said(places(id), Call::Named, "")?, to).map_err(at)?, None))
            }
            Edit::RenameInput { name: n, to } => {
                if to == n {
                    return Ok((vec![], None));
                }
                unused(to)?;
                Ok((source.rename(input(n)?, said(inputs(n), Call::Named, "")?, to).map_err(at)?, None))
            }
            Edit::RenameOutput { name: n, to } => {
                if to == n {
                    return Ok((vec![], None));
                }
                if g.outputs.iter().any(|o| o.0 == *to) || added(&item(Item::Output(to.clone()))).is_some() {
                    return Err(format!("`{to}` is the name of an output already"));
                }
                let named = g.places.said(Call::Named, n).map(moved).transpose()?;
                Ok((source.rename(output(n)?, named, to).map_err(at)?, None))
            }
            Edit::Paste(lines) => {
                let given = |n: &str| taken(n) || g.outputs.iter().any(|o| o.0 == n);
                let splice = source.paste(lines, given).map_err(|(line, why)| format!("line {line} of what is pasted: {why}"))?;
                Ok((vec![splice], None))
            }
            Edit::Bind(id) => {
                let to = node(&id.to.node)?;
                let (made, out) = from(&id.from)?;
                making(source.bind(to, &id.to.port, made, out.as_deref()).map_err(at)?, item(Item::Edge(id.clone())), &format!(".{}", source.reading(to, &id.to.port).map_err(at)?))
            }
            Edit::Unbind(id) | Edit::Rebind { edge: id, .. } => {
                let e = edges.iter().find(|e| e.0 == *id).ok_or(format!("no edge {id}"))?;
                let spec = g.edges.iter().find(|x| EdgeId::of(x) == *id).filter(|_| e.1.is_some());
                if matches!(edit, Edit::Rebind { .. }) && spec.is_some_and(|x| !bare(x)) {
                    return Err(format!("{}: its marks, knobs or gates are stated there: it is bound anew in the source", spec.and_then(|x| x.places.made).map_or(name.clone(), |p| p.to_string())));
                }
                let mut splices = source.unbind(plain(item(Item::Edge(id.clone())), e.1)?).map_err(at)?;
                cut.push(id.clone());
                let mut new = None;
                if let Edit::Rebind { to, .. } = edit {
                    // Both of the same text, apart: made as one.
                    let (bound, added) = self.structure_splices(code, file, &Edit::Bind(to.clone()), after, cut)?;
                    splices.extend(bound);
                    new = added;
                }
                Ok((splices, new))
            }
            _ => {
                let at = made_at(g, edit).map_or(name, |p| p.to_string());
                Err(format!("{at}: groups, splits and units of more than devices are written in the source, as pasted lines"))
            }
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub(crate) fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Takes the last edit back; false: there is none.
    pub fn undo(&mut self) -> bool {
        let Some(to) = self.undo.pop() else { return false };
        let back = self.went(to);
        self.redo.push(back);
        true
    }

    /// Makes the edit taken back last again; false: there is none.
    pub fn redo(&mut self) -> bool {
        let Some(to) = self.redo.pop() else { return false };
        let back = self.went(to);
        self.undo.push(back);
        true
    }

    /// Goes to `step`: its structure where it is of the one shown, its source's text (the
    /// file's as it is); the step back to where it was.
    fn went(&mut self, step: Step) -> Step {
        let back = Step { content: self.content.clone(), code: self.code.clone(), build: self.builds };
        if step.build == self.builds {
            self.content = step.content;
            self.reshow();
        }
        if let (Some(code), Some(to)) = (self.code.as_mut(), step.code) {
            // Of the same structure built, how it moved from the text built is the step's.
            match step.build == self.builds {
                true => (code.text, code.moved, code.live, code.added) = (to.text, to.moved, to.live, to.added),
                false => code.retext(to.text),
            }
            code.said = None;
        }
        self.version += 1;
        back
    }

    /// Writes it to its file.
    pub fn save(&mut self) -> Result<(), String> {
        let (path, text, _) = self.to_write(None)?;
        fs::write(&path, &text).map_err(|e| format!("{}: {e}", path.display()))?;
        self.written(path, text, false);
        Ok(())
    }

    /// What writing it to `to` (`None`: its file) writes, and where, and whether that file is
    /// opened once written (a program's source written to another file); refused as saving is.
    pub(crate) fn to_write(&self, to: Option<&Path>) -> Result<(PathBuf, String, bool), String> {
        let path = match to {
            Some(to) => {
                if let Some(from) = self.from.as_ref().filter(|f| same_file(f, to)) {
                    return Err(format!("{}: the file this copy was read from; a copy never writes it", from.display()));
                }
                to.to_path_buf()
            }
            None => self.path.clone().ok_or("it has no file yet: save it as one")?,
        };
        let rust = path.extension().is_some_and(|x| x == "rs");
        if let Some(code) = &self.code {
            // By its path, and a graph by the index beside it: a save reads no other file here.
            let shipped = is_shipped(&path) || mr_parts::program_file(&path).is_some();
            if shipped {
                return Err(format!("{}: a shipped program; a copy never writes it", path.display()));
            }
            if crate::graphs::kept(&path) {
                return Err(format!("{}: a graph kept as source; a copy never writes it", path.display()));
            }
            let own = self.path.as_ref().is_some_and(|p| same_file(p, &path));
            match (self.hosted.is_some(), rust) {
                (true, _) if own && code.changed.is_some() => {
                    return Err(format!("{}: changed on disk under the text typed: take the file's or keep yours first", path.display()));
                }
                (true, _) if own => return Ok((path, code.text.clone(), false)),
                (_, false) => return Err(format!("{}: a program's source is saved as a Rust file (.rs)", path.display())),
                (_, true) => return Ok((path, code.text.clone(), true)),
            }
        }
        Err(format!("{}: it has no source to write", path.display()))
    }

    /// `text` was written to `path` (`as_new`: saved as that file, its file from then on); it is
    /// saved as of `text`, whatever was edited since.
    pub fn written(&mut self, path: PathBuf, text: String, as_new: bool) {
        if as_new {
            (self.path, self.from) = (Some(path), None);
        } else if self.path.as_ref() != Some(&path) {
            return;
        }
        if let Some(code) = self.code.as_mut().filter(|_| self.hosted.is_some()) {
            (code.saved, code.stamp) = (text, None);
        }
    }
}

/// When the file at `path` was changed last.
fn stamp(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|m| m.modified()).ok()
}
