//! The canvas's language in words: the marks it draws, in one table, and what is selected said
//! in sentences built from the declarations and the compiled program's state. No UI but
//! the marks' colours.
use egui::Color32;
use mr_core::{Graph, Need, graph::End};

use crate::{
    boundary::{self, Line},
    doc::{EdgeId, Item, Timing},
    editor::{Editor, Open},
    ui::{
        ORANGE, RED,
        knobs::{BRIGHT, DIM},
    },
};

/// What a mark is drawn on: the legend draws it small with the canvas's own drawing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sample {
    /// An input port's dot, a hollow ring.
    Ring,
    /// A wire of a type, at this timing.
    Wire(Timing),
    /// A wire whose type is not known.
    Untyped,
    /// A wire a reason names.
    Wrong,
    /// A wire selected.
    Selected,
    /// A node a reason names.
    NodeWrong,
    /// The running program's failure, in the state line.
    Failed,
    /// A knob's value.
    Knob,
    /// A badge on a wire, its words.
    Badge(&'static str),
    /// An input port a dragged wire is over.
    Target,
    /// A wire's arrowhead.
    Arrow,
    /// The fold of a node's knobs.
    Fold,
}

/// Which mark: the canvas draws a mark by its key, so that it has a row ([`look`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Needed,
    Optional,
    OneOf,
    Undeclared,
    NodeWrong,
    Failed,
    KnobDefault,
    KnobChanged,
    Typed,
    InFrame,
    Late,
    Async,
    Wrong,
    Selected,
    Outcome,
    Fusion,
    Gates,
    Observed,
    Target,
    Arrow,
    Fold,
}

impl Key {
    /// How many marks there are: every key's row is [`MARKS`]`[key as usize]`.
    pub const COUNT: usize = Key::Fold as usize + 1;
}

/// How a mark is drawn, at a zoom of 1: the one place its colours and stroke live, read by the
/// canvas and the legend alike.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Its line: a ring's, an outline's, a wire's (a wire's own is its type's colour).
    pub line: Color32,
    /// The line's width.
    pub width: f32,
    /// Its words: a port's name, a node's reason, a knob's value.
    pub words: Color32,
    /// What it encloses: a ring's inside, a node's or a badge's box.
    pub fill: Color32,
}

impl Look {
    const NONE: Look = Look { line: Color32::TRANSPARENT, width: 0.0, words: Color32::TRANSPARENT, fill: Color32::TRANSPARENT };
}

/// A mark the canvas draws: what it looks like and what it means.
pub struct Mark {
    pub key: Key,
    pub mark: &'static str,
    pub means: &'static str,
    pub sample: Sample,
    pub look: Look,
}

/// The meaning of a mark nobody has stated yet.
pub const NOT_STATED: &str = "meaning not stated";

/// How the mark `key` is drawn.
pub fn look(key: Key) -> Look {
    MARKS[key as usize].look
}

const BACK: Color32 = Color32::from_gray(22);
const WHITE: Color32 = Color32::WHITE;
const RING: Look = Look { line: RED, width: 1.8, words: RED, fill: BACK };
const WIRE: Look = Look { width: 2.0, ..Look::NONE };
const BADGE: Look = Look { line: Color32::from_gray(84), width: 1.0, fill: Color32::from_gray(26), ..Look::NONE };

/// Every mark the canvas draws, in the order the legend lists them (that of [`Key`]).
pub static MARKS: &[Mark] = &[
    Mark { key: Key::Needed, mark: "a red hollow ring on an input port", means: "it needs a connection and has none", sample: Sample::Ring, look: RING },
    Mark { key: Key::Optional, mark: "a grey hollow ring", means: "it may go without one", sample: Sample::Ring, look: Look { line: Color32::from_gray(130), words: DIM, ..RING } },
    Mark { key: Key::OneOf, mark: "an orange hollow ring", means: "one of its group (`one_of`) is needed, none bound", sample: Sample::Ring, look: Look { line: ORANGE, words: ORANGE, ..RING } },
    Mark { key: Key::Undeclared, mark: "a red hollow ring on a port its component does not declare", means: NOT_STATED, sample: Sample::Ring, look: RING },
    Mark { key: Key::NodeWrong, mark: "a red outline, `⚠`, red text under the header", means: "a reason names the node (its whole text), or the library refuses its component's description (why)", sample: Sample::NodeWrong, look: Look { line: RED, width: 2.0, words: RED, fill: Color32::from_gray(36) } },
    Mark { key: Key::Failed, mark: "`failed at NODE: REASON` in white", means: "the running program failed in the node", sample: Sample::Failed, look: Look { words: WHITE, ..Look::NONE } },
    Mark { key: Key::KnobDefault, mark: "a dim knob", means: "it is at its default", sample: Sample::Knob, look: Look { words: DIM, ..Look::NONE } },
    Mark { key: Key::KnobChanged, mark: "a bright knob", means: "it differs from its default", sample: Sample::Knob, look: Look { words: BRIGHT, ..Look::NONE } },
    Mark { key: Key::Typed, mark: "a wire in its type's colour", means: "the edge carries that type; grey where the type is not known", sample: Sample::Untyped, look: Look { line: Color32::from_gray(150), ..WIRE } },
    Mark { key: Key::InFrame, mark: "a solid wire", means: "in the frame (also `iterated`, which has a `↻ iterated` badge)", sample: Sample::Wire(Timing::InFrame), look: WIRE },
    Mark { key: Key::Late, mark: "a dashed wire", means: "`late`", sample: Sample::Wire(Timing::Late), look: WIRE },
    Mark { key: Key::Async, mark: "a dotted wire", means: "`async`", sample: Sample::Wire(Timing::Async), look: WIRE },
    Mark { key: Key::Wrong, mark: "a red wire with the reason beside it", means: "a reason names the edge", sample: Sample::Wrong, look: Look { line: RED, words: RED, ..WIRE } },
    Mark { key: Key::Selected, mark: "a thick white-haloed wire", means: "selected", sample: Sample::Selected, look: Look { line: WHITE, width: 3.0, ..Look::NONE } },
    Mark { key: Key::Outcome, mark: "`fused`, `stored`, `compiled in`, `called`", means: "how it came out compiled, each once of an edge made once per way (hover: the program's reason, per way)", sample: Sample::Badge("fused · stored · compiled in · called"), look: BADGE },
    Mark { key: Key::Fusion, mark: "`fuse`, `apart`", means: "the user's own fusion mark", sample: Sample::Badge("fuse · apart"), look: BADGE },
    Mark { key: Key::Gates, mark: "`⛩ N`", means: "N gates on the edge", sample: Sample::Badge("⛩ 2"), look: BADGE },
    Mark { key: Key::Observed, mark: "`👁 NAME`", means: "the edge is observed under NAME", sample: Sample::Badge("👁 NAME"), look: BADGE },
    Mark { key: Key::Target, mark: "a white ring around an input port while a wire is dragged", means: NOT_STATED, sample: Sample::Target, look: Look { line: WHITE, width: 1.8, ..Look::NONE } },
    Mark { key: Key::Arrow, mark: "an arrowhead at a wire's end", means: NOT_STATED, sample: Sample::Arrow, look: Look::NONE },
    Mark { key: Key::Fold, mark: "`⏷`/`⏵` and a line over a node's knobs", means: NOT_STATED, sample: Sample::Fold, look: Look { line: Color32::from_gray(58), width: 1.0, words: DIM, ..Look::NONE } },
];

/// When an edge's value arrives, in words (docs/target-architecture.md, Timing).
pub fn timing(t: Timing) -> &'static str {
    match t {
        Timing::InFrame => "its value arrives in this frame",
        Timing::Late => "late: it carries the value its output held at the end of the frame before (the empty value in the first frame)",
        Timing::Async => "asynchronous: its arrival cannot be known at compile time relative to frames",
        Timing::Iterated => "iterated: it carries a set of items fed back, round after round, until it carries none",
    }
}

/// What the pointer is over, as the hint line learns it: what the pane explains first.
#[derive(Clone, Debug, PartialEq)]
pub enum Pointed {
    /// A node, a wire, an input or output node.
    Item(Item),
    /// A node's port, an input's (`true`) or an output's.
    Port(End, bool),
    /// Already in sentences: a value's row, said where it is drawn.
    Said(Vec<String>),
}

/// What the pane says.
#[derive(Debug, PartialEq)]
pub enum Explained {
    /// Nothing selected: the legend of [`MARKS`].
    Legend,
    /// What is selected, in sentences.
    Said(Vec<String>),
}

/// What the Explain pane says of the shown graph: its selection, else the legend.
pub fn of(editor: &Editor) -> Explained {
    at(editor, None)
}

/// What the Explain pane says with the pointer over `pointed`: that, else the selection, else
/// the legend.
pub fn at(editor: &Editor, pointed: Option<&Pointed>) -> Explained {
    let open = editor.shown();
    let said = match (pointed, open) {
        (Some(Pointed::Said(lines)), _) => lines.clone(),
        (Some(Pointed::Item(i)), Some(open)) => item(editor, open, i),
        (Some(Pointed::Port(end, input)), Some(open)) => port(editor, open, end, *input),
        _ => vec![],
    };
    if !said.is_empty() {
        return Explained::Said(said);
    }
    let Some(open) = open else { return Explained::Legend };
    match open.selected.as_slice() {
        [] => Explained::Legend,
        items => Explained::Said(items.iter().flat_map(|i| item(editor, open, i)).collect()),
    }
}

/// Sentences of one port of the shown graph: its type, what feeds or reads it, why it is
/// unconnected; then the reasons naming its node.
pub fn port(editor: &Editor, open: &Open, end: &End, input: bool) -> Vec<String> {
    let g = open.doc.graph();
    let Some(n) = g.nodes.iter().find(|n| n.id == end.node) else { return vec![] };
    let about = editor.library.node(g, n);
    let ports = if input { &about.inputs } else { &about.outputs };
    let Some(p) = ports.iter().find(|p| p.name == end.port) else { return vec![] };
    let mut out = port_said(g, end, input, p);
    out.extend(reasons(open, &Item::Node(end.node.clone())).into_iter().map(|r| format!("The program says of its node: {r}")));
    out
}

fn port_said(g: &Graph, end: &End, input: bool, p: &crate::describe::PortAbout) -> Vec<String> {
    let mut out = vec![];
    if input {
        let fed = end_feeding(g, end);
        let lack = match p.need {
            _ if !fed.is_empty() => String::new(),
            Need::Always => " (it needs a connection and has none)".into(),
            Need::Optional => " (it may go without one)".into(),
            Need::OneOf(_) => " (one of its group is needed)".into(),
        };
        let fed = listed(&fed, "nothing");
        out.push(format!("Input `{}` takes {}, fed by {fed}{lack}.", p.name, type_of(p.ty.as_deref())));
        out.extend(p.notes.iter().map(|n| format!("  {n}")));
    } else {
        let read = listed(&ends_reading(g, end), "nobody");
        out.push(format!("Output `{}` gives {}, read by {read}.", p.name, type_of(p.ty.as_deref())));
    }
    out
}

/// Sentences of a value's row: its name, value and documentation, its default, the values it
/// takes by name, who sets it and what a click on the mark does, why it is refused.
pub fn row(r: &crate::ui::knobs::Row) -> Vec<String> {
    let named = |v: f64| r.modes.iter().find(|m| m.value == v).map_or(crate::scene::number(v), |m| m.name.to_string());
    let doc = if r.doc.is_empty() { String::new() } else { format!(": {}", r.doc.trim()) };
    let mut out = vec![format!("Value `{}` = {}{doc}.", r.name, named(r.value))];
    out.push(match r.default {
        Some(d) if d == r.value => format!("It is at its default, {}.", named(d)),
        Some(d) => format!("Its default is {}.", named(d)),
        None => "No default is declared.".into(),
    });
    if !r.modes.is_empty() {
        out.push(format!("It takes one of: {}.", r.modes.iter().map(|m| m.name).collect::<Vec<_>>().join(", ")));
    }
    if !r.mark.is_empty() {
        out.push(format!("{} Who sets it: {}.", r.mark, r.marked));
    }
    if r.switch {
        out.push(format!("A click on {} switches between what drives it and 🔒, {}; it then holds the value it had.", r.mark, crate::boundary::By::Typed.doc()));
    }
    out.extend(r.refused.iter().map(|w| format!("Refused: {w}")));
    out
}

fn end_feeding(g: &Graph, to: &End) -> Vec<String> {
    g.edges.iter().filter(|e| e.to == *to).map(|e| e.from.to_string()).collect()
}

fn ends_reading(g: &Graph, from: &End) -> Vec<String> {
    let edges = g.edges.iter().filter(|e| e.from == *from).map(|e| e.to.to_string());
    let shown = g.outputs.iter().filter(|o| o.1 == *from).map(|o| format!("the output `{}`", o.0));
    edges.chain(shown).collect()
}

fn listed(what: &[String], none: &str) -> String {
    if what.is_empty() { none.to_string() } else { what.join(", ") }
}

fn type_of(ty: Option<&str>) -> String {
    ty.map_or("a type not known".into(), |t| format!("`{t}`"))
}

/// Sentences of one item of the shown graph.
pub fn item(editor: &Editor, open: &Open, item: &Item) -> Vec<String> {
    let g = open.doc.graph();
    let lib = &editor.library;
    let mut out = vec![];
    match item {
        Item::Node(id) => {
            let Some(n) = g.nodes.iter().find(|n| n.id == *id) else { return out };
            let about = lib.node(g, n);
            match &about.component {
                Some(c) => out.push(format!("Node `{id}` is a `{}`: {}", n.component, c.doc.trim())),
                None => out.push(format!("Node `{id}`: the library has no component `{}`.", n.component)),
            }
            for (ports, input) in [(&about.inputs, true), (&about.outputs, false)] {
                for p in ports {
                    out.extend(port_said(g, &End { node: id.clone(), port: p.name.clone() }, input, p));
                }
            }
        }
        Item::Edge(e) => {
            let Some(spec) = g.edges.iter().find(|s| EdgeId::of(s) == *e) else { return out };
            let ty = lib.edge_type(g, spec);
            out.push(format!("The wire from `{}` to `{}` carries {}.", e.from, e.to, type_of(ty.as_deref())));
            out.push(format!("It is {}.", timing(Timing::of(spec))));
            let name = e.to_string();
            if let Some(s) = open.session.status() {
                out.extend(s.edges_of(&name).map(|how| format!("Compiled: {how}.")));
            }
        }
        Item::Input(name) => {
            let Some(i) = g.inputs.iter().find(|i| i.name == *name) else { return out };
            let lines = boundary::input(g, lib, &editor.outside(open), i);
            out.push(format!("Input node `{name}` of type `{}`: {}.", i.ty, boundary::summary(&lines)));
            for l in &lines {
                match l {
                    Line::Row(r) => {
                        let by = r.by.map_or(String::new(), |b| format!(": {}", b.doc()));
                        out.push(format!("Field `{}` = {}{by}.", r.name, r.value));
                    }
                    Line::Said(t) | Line::Pick { text: t, .. } | Line::Act { text: t, .. } => out.push(t.clone()),
                }
            }
        }
        Item::Output(name) => {
            let Some((_, from)) = g.outputs.iter().find(|o| o.0 == *name) else { return out };
            out.push(format!("Output node `{name}` shows `{from}`."));
        }
    }
    out.extend(reasons(open, item).into_iter().map(|r| format!("The program says: {r}")));
    out
}

/// The reasons that name `item`.
pub fn reasons(open: &Open, item: &Item) -> Vec<String> {
    let here = |at: &str| crate::describe::places(open.doc.graph(), at).iter().any(|p| matches!(p, crate::describe::Place::Item(i, _) if i == item));
    let failure = open.session.failure().filter(|f| here(&f.at)).map(|f| f.to_string());
    let reasons = open.session.reasons().iter().filter(|r| here(&r.at)).map(|r| r.to_string());
    reasons.chain(failure).collect()
}

impl crate::gesture::Target {
    /// The port a wire is dropped on, as the pane explains it.
    pub fn pointed(&self) -> Pointed {
        match self {
            crate::gesture::Target::Out(end) => Pointed::Port(end.clone(), false),
            crate::gesture::Target::In(end) => Pointed::Port(end.clone(), true),
            crate::gesture::Target::Shown(output) => Pointed::Item(Item::Output(output.clone())),
        }
    }
}
