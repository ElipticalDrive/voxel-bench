//! The canvas's language in words: the marks it draws, in one table, and what is selected said
//! in sentences built from the declarations and the compiled program's state. No UI but
//! the marks' colours.
use std::sync::LazyLock;

use egui::Color32;
use mr_core::{BuiltStructure, Need, structure::End};

use crate::{
    boundary::{self, Line},
    doc::{EdgeId, Item, OUTCOME, OUTCOME_SAID, Timing, fusion_word},
    editor::{Editor, Open},
    ui::{
        GREEN, ORANGE, RED,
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
    /// A node's box.
    Node,
    /// A chip over a node's top edge, its words.
    Above(&'static str),
    /// A chip in a node's header, its words.
    Chip(&'static str),
    /// An input port's name.
    Port,
    /// Words beside a dragged wire's end.
    Beside(&'static str),
    /// Words alone.
    Words(&'static str),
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
    Picked,
    Hovered,
    PortHovered,
    Lasso,
    FailedNode,
    Dropped,
    Building,
    Rounds,
    Unchanged,
    Unit,
    Chip,
    Unfitting,
    Dragged,
    DropSaid,
    DropRefused,
    RowRefused,
    Nowhere,
}

impl Key {
    /// How many marks there are: every key's row is [`MARKS`]`[key as usize]`.
    pub const COUNT: usize = Key::Nowhere as usize + 1;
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
    /// What it encloses: a ring's inside, a node's or a badge's box, the veil over a node.
    pub fill: Color32,
    /// A node's header, where the mark colours it.
    pub head: Color32,
    /// Dots filled in the wire's colour in place of a stroke: each one's radius, in widths of
    /// the line (0: the line is stroked).
    pub dots: f32,
}

impl Look {
    const NONE: Look = Look { line: Color32::TRANSPARENT, width: 0.0, words: Color32::TRANSPARENT, fill: Color32::TRANSPARENT, head: Color32::TRANSPARENT, dots: 0.0 };
}

/// A mark the canvas draws: what it looks like and what it means.
pub struct Mark {
    pub key: Key,
    pub mark: &'static str,
    pub means: &'static str,
    pub sample: Sample,
    pub look: Look,
}

/// How the mark `key` is drawn.
pub fn look(key: Key) -> Look {
    MARKS[key as usize].look
}

const BACK: Color32 = Color32::from_gray(22);
const WHITE: Color32 = Color32::WHITE;
const RING: Look = Look { line: RED, width: 1.8, words: RED, fill: BACK, ..Look::NONE };
const WIRE: Look = Look { width: 2.0, ..Look::NONE };
/// How much wider than a selected wire its halo is.
pub(crate) const HALO: f32 = 4.0;
const WEAK: Color32 = Color32::from_gray(160);
/// A chip over a node's top edge, edged in its words' colour (its box is the background).
const ABOVE: Look = Look { width: 1.0, ..Look::NONE };
/// A chip in a node's header.
const HEADER_CHIP: Look = Look { width: 1.0, fill: Color32::from_black_alpha(110), ..Look::NONE };
/// Words beside a dragged wire's end, on a dark box edged in their colour.
const BESIDE: Look = Look { width: 1.0, fill: Color32::from_black_alpha(230), ..Look::NONE };
const BADGE: Look = Look { line: Color32::from_gray(84), width: 1.0, fill: Color32::from_gray(26), ..Look::NONE };

/// A text made once from the tables' words, kept for the program's life.
fn said(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

/// Every mark the canvas draws, in the order the legend lists them (that of [`Key`]).
pub static MARKS: LazyLock<Vec<Mark>> = LazyLock::new(|| vec![
    Mark { key: Key::Needed, mark: "a red hollow ring on an input port", means: "it needs a connection and has none", sample: Sample::Ring, look: RING },
    Mark { key: Key::Optional, mark: "a grey hollow ring", means: "it may go without one", sample: Sample::Ring, look: Look { line: Color32::from_gray(130), words: DIM, ..RING } },
    Mark { key: Key::OneOf, mark: "an orange hollow ring", means: "one of its group (`one_of`) is needed, none bound", sample: Sample::Ring, look: Look { line: ORANGE, words: ORANGE, ..RING } },
    Mark { key: Key::Undeclared, mark: "a red hollow ring on a port its component does not declare", means: "a wire names a port its component has not: its type and its need are not known from the component", sample: Sample::Ring, look: RING },
    Mark { key: Key::NodeWrong, mark: concat!("a red outline, `", glyph!(warning), "`, red text under the header"), means: "a reason names the node (its whole text), or the library refuses its component's description (why)", sample: Sample::NodeWrong, look: Look { line: RED, width: 2.0, words: RED, fill: Color32::from_gray(36), ..Look::NONE } },
    Mark { key: Key::Failed, mark: "`failed at NODE: REASON` in white", means: "the running program failed in the node", sample: Sample::Failed, look: Look { words: WHITE, ..Look::NONE } },
    Mark { key: Key::KnobDefault, mark: "a dim knob", means: "it is at its default", sample: Sample::Knob, look: Look { words: DIM, ..Look::NONE } },
    Mark { key: Key::KnobChanged, mark: "a bright knob", means: "it differs from its default", sample: Sample::Knob, look: Look { words: BRIGHT, ..Look::NONE } },
    Mark { key: Key::Typed, mark: "a wire in its type's colour", means: "the edge carries that type; grey where the type is not known", sample: Sample::Untyped, look: Look { line: Color32::from_gray(150), ..WIRE } },
    Mark { key: Key::InFrame, mark: "a solid wire", means: concat!("in the frame (also `iterated`, which has a `", glyph!(iterated), "` badge)"), sample: Sample::Wire(Timing::InFrame), look: WIRE },
    Mark { key: Key::Late, mark: "a dashed wire", means: said(format!("`{}`", Timing::Late.word())), sample: Sample::Wire(Timing::Late), look: WIRE },
    Mark { key: Key::Async, mark: "a dotted wire, its dots filled", means: said(format!("`{}`", Timing::Async.word())), sample: Sample::Wire(Timing::Async), look: Look { dots: 0.75, ..WIRE } },
    Mark { key: Key::Wrong, mark: "a red wire with the reason beside it", means: "a reason names the edge", sample: Sample::Wrong, look: Look { line: RED, words: RED, ..WIRE } },
    Mark { key: Key::Selected, mark: "a thick wire in its type's colour in a white halo", means: "selected", sample: Sample::Selected, look: Look { line: WHITE.gamma_multiply(0.45), width: 3.0 + HALO, ..Look::NONE } },
    Mark { key: Key::Outcome, mark: said(OUTCOME.all().map(|w| format!("`{w}`")).join(", ")), means: said(format!("how it came out compiled (hover: the program's reason). {}", OUTCOME.all().map(|w| format!("`{w}`: {}.", OUTCOME_SAID.of(w).unwrap_or_default())).join(" "))), sample: Sample::Badge(said(OUTCOME.all().join(" · "))), look: BADGE },
    Mark { key: Key::Fusion, mark: said(format!("`{}`, `{}`", fusion_word(true), fusion_word(false))), means: "the user's own fusion mark", sample: Sample::Badge(said(format!("{} · {}", fusion_word(true), fusion_word(false)))), look: BADGE },
    Mark { key: Key::Gates, mark: concat!("`", glyph!(gates), " N`"), means: "N gates on the edge", sample: Sample::Badge(concat!(glyph!(gates), " 2")), look: BADGE },
    Mark { key: Key::Observed, mark: concat!("`", glyph!(observed), " NAME`"), means: "the edge is observed under NAME", sample: Sample::Badge(concat!(glyph!(observed), " NAME")), look: BADGE },
    Mark { key: Key::Target, mark: "a white ring around a port while a wire is dragged", means: "the dragged wire fits that port: letting go on it binds it there", sample: Sample::Target, look: Look { line: WHITE, width: 1.8, ..Look::NONE } },
    Mark { key: Key::Arrow, mark: "an arrowhead at a wire's end", means: "the direction the value flows: from the output that gives it to the input that reads it", sample: Sample::Arrow, look: Look::NONE },
    Mark { key: Key::Fold, mark: concat!("`", glyph!(open), "`/`", glyph!(closed), "` and a line over a node's knobs"), means: said(format!("its knobs (an input or output node's rows) shown (`{}`) or folded away (`{}`) behind their count; a click shows or hides them", glyph!(open), glyph!(closed))), sample: Sample::Fold, look: Look { line: Color32::from_gray(58), width: 1.0, words: DIM, ..Look::NONE } },
    Mark { key: Key::Picked, mark: "a white outline and a soft white halo around a node", means: "selected", sample: Sample::Node, look: Look { line: WHITE, width: 2.0, ..Look::NONE } },
    Mark { key: Key::Hovered, mark: "a light grey outline around a node", means: "the pointer is over it", sample: Sample::Node, look: Look { line: Color32::from_gray(170), width: 1.0, ..Look::NONE } },
    Mark { key: Key::PortHovered, mark: "a white ring around a port's dot", means: "the pointer is over it: a wire is dragged from it", sample: Sample::Target, look: Look { line: WHITE, width: 1.5, ..Look::NONE } },
    Mark { key: Key::Lasso, mark: "a faint white box dragged on the background", means: "let go, it selects the nodes it touches and the wires within it", sample: Sample::Node, look: Look { line: WHITE, width: 1.0, fill: Color32::from_rgba_premultiplied(12, 12, 12, 12), ..Look::NONE } },
    Mark { key: Key::FailedNode, mark: "a dark red node, its header redder", means: "the running program failed in it (its failure inside in white)", sample: Sample::Node, look: Look { fill: Color32::from_rgb(96, 24, 22), head: Color32::from_rgb(122, 30, 27), ..Look::NONE } },
    Mark { key: Key::Dropped, mark: "a node dimmed by half", means: "it is left out when compiled: an input nothing reads", sample: Sample::Node, look: Look { fill: Color32::from_rgba_premultiplied(11, 11, 11, 128), ..Look::NONE } },
    Mark { key: Key::Building, mark: concat!("`", glyph!(building), "` in green over a node's top, edged in green at 0.6"), means: "code of it is being built", sample: Sample::Above(glyph!(building)), look: Look { line: GREEN.gamma_multiply(0.6), words: GREEN, ..ABOVE } },
    Mark { key: Key::Rounds, mark: concat!("`", glyph!(rounds), " ×K` in orange over a node's top, edged in orange at 0.6"), means: "the last frame ran it K rounds", sample: Sample::Above(concat!(glyph!(rounds), " ×3")), look: Look { line: ORANGE.gamma_multiply(0.6), words: ORANGE, ..ABOVE } },
    Mark { key: Key::Unchanged, mark: concat!("`", glyph!(unchanged), "` in grey over a node's top, edged in grey at 0.6, the node dimmed"), means: "the last frame ran nothing of it", sample: Sample::Above(glyph!(unchanged)), look: Look { line: Color32::from_gray(150).gamma_multiply(0.6), words: Color32::from_gray(150), fill: Color32::from_rgba_premultiplied(7, 7, 7, 77), ..ABOVE } },
    Mark { key: Key::Unit, mark: "a chip at the right of a node's header in its unit's colour", means: "the unit it runs (click: choose another)", sample: Sample::Chip("UNIT"), look: HEADER_CHIP },
    Mark { key: Key::Chip, mark: "grey chips beside it", means: "the API and the devices it runs on (click: choose), or `reference`", sample: Sample::Chip("on 0"), look: Look { line: WEAK, words: WEAK, ..HEADER_CHIP } },
    Mark { key: Key::Unfitting, mark: "a port's name in dark grey and its dot dimmed while a wire is dragged", means: "the dragged wire cannot be bound there", sample: Sample::Port, look: Look { words: Color32::from_gray(80), ..Look::NONE } },
    Mark { key: Key::Dragged, mark: "a wire from a port to the pointer in its type's colour, a dot at its end", means: "a wire being dragged", sample: Sample::Untyped, look: Look { width: 2.5, ..Look::NONE } },
    Mark { key: Key::DropSaid, mark: "grey words beside a dragged wire's end, edged in grey at 0.6", means: "what letting go there does", sample: Sample::Beside("bind"), look: Look { line: WEAK.gamma_multiply(0.6), words: WEAK, ..BESIDE } },
    Mark { key: Key::DropRefused, mark: "red words beside a dragged wire's end, edged in red at 0.6", means: "why it cannot be let go on that port", sample: Sample::Beside("why not"), look: Look { line: RED.gamma_multiply(0.6), words: RED, ..BESIDE } },
    Mark { key: Key::RowRefused, mark: "a knob's or a field's value in red, red text under its row, on black under what is typed", means: "its value is refused, the text says why; on black, why what is typed is not a value", sample: Sample::Words("refused"), look: Look { words: RED, fill: Color32::BLACK, ..Look::NONE } },
    Mark { key: Key::Nowhere, mark: "red text under the canvas's top edge", means: "a reason that names nothing drawn", sample: Sample::Words("reason"), look: Look { words: RED, ..Look::NONE } },
]);

/// The table of marks as docs/editor/ holds it: every row of [`MARKS`], in order.
pub fn table() -> String {
    let rows = MARKS.iter().map(|m| format!("| {} | {} |", m.mark, m.means));
    ["| Mark | Means |".to_string(), "|---|---|".to_string()].into_iter().chain(rows).collect::<Vec<_>>().join("\n")
}

/// When an edge's value arrives, in words (docs/architecture/timing.md).
pub fn timing(t: Timing) -> &'static str {
    match t {
        Timing::InFrame => "its value arrives in this frame",
        Timing::Late => "late: it carries the value its output held at the end of the frame before (in the first frame the empty value, or what its input says it starts as)",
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

/// What the Explain pane says of the shown program: its selection, else the legend.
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

/// Sentences of one port of the shown program: its type, what feeds or reads it, why it is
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

fn port_said(g: &BuiltStructure, end: &End, input: bool, p: &crate::describe::PortAbout) -> Vec<String> {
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
        out.extend(type_said(p));
        out.extend(p.notes.iter().map(|n| format!("  {n}")));
    } else {
        let read = listed(&ends_reading(g, end), "nobody");
        out.push(format!("Output `{}` gives {}, read by {read}.", p.name, type_of(p.ty.as_deref())));
        out.extend(type_said(p));
    }
    out
}

/// The sentence of a port's type, said under the port.
fn type_said(p: &crate::describe::PortAbout) -> Option<String> {
    Some(format!("  {}: {}", type_of(p.ty.as_deref()), p.ty_doc.as_ref()?))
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
    if let Some(d) = r.decl {
        if d.step > 0.0 {
            let n = crate::scene::number;
            out.push(format!("It moves in steps of {}: a value between them is read as the nearest, here {}.", n(d.step), n(d.rounded(r.value))));
        }
        if let Some(range) = d.range {
            out.push(range_said(range));
        }
        if d.range.is_some() && d.spacing == mr_core::Spacing::Logarithmic {
            out.push("Its slider walks the range evenly in ratio: its middle is the geometric mean of its ends.".into());
        }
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

/// The sentence saying a knob's declared range.
pub fn range_said((low, high): (f64, f64)) -> String {
    let n = crate::scene::number;
    format!("Its meaningful range is {} to {}; a value outside it is accepted as it is.", n(low), n(high))
}

fn end_feeding(g: &BuiltStructure, to: &End) -> Vec<String> {
    g.edges.iter().filter(|e| e.to == *to).map(|e| e.from.to_string()).collect()
}

fn ends_reading(g: &BuiltStructure, from: &End) -> Vec<String> {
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

/// Sentences of one item of the shown program.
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
            let Some(k) = g.edges.iter().position(|s| EdgeId::of(s) == *e) else { return out };
            let spec = &g.edges[k];
            let ty = lib.edge_type(g, spec);
            out.push(format!("The wire from `{}` to `{}` carries {}.", e.from, e.to, type_of(ty.as_deref())));
            let doc = ty.as_deref().and_then(|t| lib.edge_types.iter().find(|x| x.name == t)?.doc.clone());
            out.extend(doc.map(|d| format!("  {}: {d}", type_of(ty.as_deref()))));
            out.push(format!("It is {}.", timing(Timing::of(spec))));
            if !mr_core::meta::taken(g, open.session.library()).1.contains(&k) {
                out.push(format!("It is left out: `{}` is an optional input the component there does without.", e.to));
            }
            let name = e.to_string();
            if let Some(how) = open.session.status().and_then(|s| s.edge_shown(&name)) {
                out.push(format!("Compiled: {how}."));
                if let Some(w) = crate::scene::outcome(&how.how)
                    && let Some(means) = OUTCOME_SAID.of(w)
                {
                    out.push(format!("  `{w}`: {means}."));
                }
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
