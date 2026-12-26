//! What stands beside a program's lines in words: the marks drawn there, in one table, and what
//! is selected said in sentences built from the declarations and the compiled program's state. No
//! UI but the marks' colours.
use egui::Color32;
use mr_core::{BuiltStructure, EdgeHow, Need, structure::End};

use crate::{
    boundary::{self, Line},
    describe::Described,
    doc::{EdgeId, Item, OUTCOME, OUTCOME_SAID, Timing},
    editor::{Editor, Open},
    ui::{
        GREEN, ORANGE, RED,
        knobs::{BRIGHT, DIM},
    },
    values::number,
};

/// Which mark: what stands beside the lines is drawn by its mark's key, so that it has a row
/// ([`look`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Picked,
    LinePicked,
    LineWrong,
    Fault,
    Apart,
    Unknown,
    Wrong,
    ByHand,
    Choose,
    Reads,
    Readers,
    Typed,
    Observed,
    KnobDefault,
    KnobChanged,
    RowRefused,
    Cost,
    Building,
    Rounds,
    Unchanged,
    Several,
}

impl Key {
    /// How many marks there are: every key's row is [`MARKS`]`[key as usize]`.
    pub const COUNT: usize = Key::Several as usize + 1;
}

/// How a mark is drawn: the one place its colours live, read by what draws it and by the legend
/// alike.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub words: Color32,
    /// What is behind it.
    pub fill: Color32,
}

/// A mark drawn beside a program's lines: what it looks like and what it means.
pub struct Mark {
    pub key: Key,
    pub mark: &'static str,
    pub means: &'static str,
    /// The words the legend draws in its look.
    pub sample: &'static str,
    pub look: Look,
}

/// How the mark `key` is drawn.
pub fn look(key: Key) -> Look {
    MARKS[key as usize].look
}

/// A node a reason names.
pub(crate) const WARNING: &str = glyph!(warning);
/// A node the program has something to tell of.
pub(crate) const INFORMATION: &str = glyph!(information);
/// The name an edge is observed under follows it.
pub(crate) const OBSERVED: &str = glyph!(observed);
/// After what a click chooses another of.
pub(crate) const OPEN: &str = glyph!(open);
/// Before what is read, and before who reads.
pub(crate) const READS: &str = glyph!(reads);
pub(crate) const READERS: &str = glyph!(readers);
/// Of a node none of whose functions the last frame ran; of one run in rounds; of one whose code
/// is being built.
pub(crate) const UNCHANGED: &str = glyph!(unchanged);
pub(crate) const ROUNDS: &str = glyph!(rounds);
pub(crate) const BUILDING: &str = glyph!(building);
/// Before how many one call of the source makes, where they are folded and where they stand.
pub(crate) const FOLDED: &str = glyph!(folded);
pub(crate) const OPENED: &str = glyph!(opened);
/// Every glyph and text above, as the scan of the drawing's sources knows them.
pub const GLYPHS: &[&str] = &[WARNING, INFORMATION, OBSERVED, OPEN, READS, READERS, UNCHANGED, ROUNDS, BUILDING, FOLDED, OPENED];

const fn words(words: Color32) -> Look {
    Look { words, fill: Color32::TRANSPARENT }
}

/// Every mark drawn beside a program's lines, in the order the legend lists them (that of
/// [`Key`]).
pub static MARKS: &[Mark] = &[
    Mark { key: Key::Picked, mark: "a grey ground behind a node, input, output or unit and all of it", means: "selected", sample: "NAME", look: Look { words: BRIGHT, fill: Color32::from_gray(40) } },
    Mark { key: Key::LinePicked, mark: "a line of the source on orange", means: "it makes what is selected", sample: "s.add(..)", look: Look { words: BRIGHT, fill: Color32::from_rgba_premultiplied(38, 26, 10, 41) } },
    Mark { key: Key::LineWrong, mark: "a line of the source on red, red words after it", means: "a reason names what the line makes, or the build fails at it", sample: "why", look: Look { words: RED, fill: Color32::from_rgba_premultiplied(42, 16, 14, 46) } },
    Mark { key: Key::Fault, mark: concat!("a red `", glyph!(warning), "` before a name"), means: "a reason names it (hover: the reasons; selected, they stand under it)", sample: WARNING, look: words(RED) },
    Mark { key: Key::Apart, mark: concat!("a grey `", glyph!(information), "` before a name"), means: "two of its inputs are expected to be of the same data, and nothing guarantees it (hover: what each is of; selected, it stands under it): it works on what it is given", sample: INFORMATION, look: words(Color32::from_gray(150)) },
    Mark { key: Key::Unknown, mark: "a component in red", means: "the library has none of that name", sample: "component", look: words(RED) },
    Mark { key: Key::Wrong, mark: "an edge's other end in red, red words after it", means: "a reason names the edge", sample: "node.port", look: words(RED) },
    Mark { key: Key::ByHand, mark: "`by hand`", means: "it is changed in the source's text alone (hover: why; a click goes to the line)", sample: "by hand", look: words(DIM) },
    Mark { key: Key::Choose, mark: concat!("`", glyph!(open), "`"), means: "what stands before it is chosen: a click lists the others", sample: OPEN, look: words(BRIGHT) },
    Mark { key: Key::Reads, mark: concat!("`", glyph!(reads), "`"), means: "what it reads follows: a click goes to the line making that", sample: READS, look: words(DIM) },
    Mark { key: Key::Readers, mark: concat!("`", glyph!(readers), "`"), means: "who reads it follows: a click goes to the line making that", sample: READERS, look: words(DIM) },
    Mark { key: Key::Typed, mark: "a port's name or an input's type in its type's colour", means: "each type has one colour; grey where the type is not known", sample: "port", look: words(Color32::from_gray(150)) },
    Mark { key: Key::Observed, mark: concat!("`", glyph!(observed), " NAME`"), means: concat!("the edge is observed under NAME: a click ends it (`", glyph!(observed), "` alone: a click observes the edge)"), sample: concat!(glyph!(observed), " NAME"), look: words(BRIGHT) },
    Mark { key: Key::KnobDefault, mark: "a dim knob", means: "it is at its default", sample: "knob 1", look: words(DIM) },
    Mark { key: Key::KnobChanged, mark: "a bright knob", means: "it differs from its default", sample: "knob 2", look: words(BRIGHT) },
    Mark { key: Key::RowRefused, mark: "a knob's or a field's value in red, red text under its row", means: "its value is refused, or what is typed is not a value: the text says why", sample: "refused", look: words(RED) },
    Mark { key: Key::Cost, mark: "`N ms · N %` in orange", means: "its measured time in a frame and its share of all nodes' (the switch `🔥 cost` over the text)", sample: "1.20 ms · 30 %", look: words(ORANGE) },
    Mark { key: Key::Building, mark: concat!("`", glyph!(building), "` in green"), means: "code of it is being built", sample: BUILDING, look: words(GREEN) },
    Mark { key: Key::Rounds, mark: concat!("`", glyph!(rounds), " ×K` in orange"), means: "the last frame ran it K rounds", sample: concat!(glyph!(rounds), " ×3"), look: words(ORANGE) },
    Mark { key: Key::Unchanged, mark: concat!("`", glyph!(unchanged), "` in grey"), means: "the last frame ran nothing of it", sample: UNCHANGED, look: words(Color32::from_gray(150)) },
    Mark { key: Key::Several, mark: concat!("`", glyph!(folded), " N ×`, `", glyph!(opened), " N ×`"), means: "one call of the source makes these N (a loop): a click on the arrow opens or folds them, one on the count selects them all, a knob then set on each", sample: concat!(glyph!(folded), " 50 ×"), look: words(BRIGHT) },
];

/// How an edge came out, in a word; none where its timing says it.
fn outcome(how: &EdgeHow) -> Option<&'static str> {
    match how {
        EdgeHow::Fused => Some(OUTCOME.fused),
        EdgeHow::Stored(_) => Some(OUTCOME.stored),
        EdgeHow::CompiledIn => Some(OUTCOME.compiled_in),
        EdgeHow::Called(_) => Some(OUTCOME.called),
        EdgeHow::Iterated | EdgeHow::Late | EdgeHow::Asynchronous { .. } => None,
    }
}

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

/// What the pointer is over: what the pane explains first.
#[derive(Clone, Debug, PartialEq)]
pub enum Pointed {
    /// A node, an edge, an input or output node.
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
    out.extend(reasons(&editor.library, open, &Item::Node(end.node.clone())).into_iter().map(|r| format!("The program says of its node: {r}")));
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
    let named = |v: f64| r.modes.iter().find(|m| m.value == v).map_or(number(v), |m| m.name.to_string());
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
            out.push(format!("It moves in steps of {}: a value between them is read as the nearest, here {}.", number(d.step), number(d.rounded(r.value))));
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
    format!("Its meaningful range is {} to {}; a value outside it is accepted as it is.", number(low), number(high))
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
            out.push(format!("The edge from `{}` to `{}` carries {}.", e.from, e.to, type_of(ty.as_deref())));
            let doc = ty.as_deref().and_then(|t| lib.edge_types.iter().find(|x| x.name == t)?.doc.clone());
            out.extend(doc.map(|d| format!("  {}: {d}", type_of(ty.as_deref()))));
            out.push(format!("It is {}.", timing(Timing::of(spec))));
            if lib.stands_unread(g, spec) {
                out.push(format!("It stands unread: `{}` is {}.", e.to, crate::describe::UNREAD));
            }
            let name = e.to_string();
            if let Some(how) = open.session.status().and_then(|s| s.edge_shown(&name)) {
                out.push(format!("Compiled: {how}."));
                if let Some(w) = outcome(&how.how)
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
    out.extend(reasons(lib, open, item).into_iter().map(|r| format!("The program says: {r}")));
    out.extend(information(open, item).into_iter().map(|i| format!("For information: {i}.")));
    out
}

/// What the program running tells of `item` for information, nothing being wrong: where a node's
/// inputs expected to be of the same data are not known to be ([`mr_core::identity`]). Nothing
/// while the structure shown does not compile, as what runs is of another.
pub fn information(open: &Open, item: &Item) -> Vec<String> {
    let status = open.session.status().filter(|_| open.session.reasons().is_empty());
    let apart = status.map_or(&[][..], |s| &s.apart);
    apart.iter().filter(|a| matches!(item, Item::Node(id) if *id == a.node)).map(|a| a.to_string()).collect()
}

/// The reasons that name `item`; of a node, why the library refuses its component's description too.
pub fn reasons(library: &Described, open: &Open, item: &Item) -> Vec<String> {
    let here = |at: &str| crate::describe::places(open.doc.graph(), at).iter().any(|p| matches!(p, crate::describe::Place::Item(i, _) if i == item));
    let failure = open.session.failure().filter(|f| here(&f.at)).map(|f| f.to_string());
    let reasons = open.session.reasons().iter().filter(|r| here(&r.at)).map(|r| r.to_string());
    let component = open.doc.graph().nodes.iter().find(|n| matches!(item, Item::Node(id) if n.id == *id)).and_then(|n| library.component(&n.component));
    reasons.chain(failure).chain(component.and_then(|c| c.refused.clone())).collect()
}
