//! Everything the user can do, as commands: the UI pushes them into a [`Queue`], which the
//! editor drains once a frame, and a script plays them. Their text form, one per line, is
//! [`crate::script`]'s documentation.
use mr_core::graph::{End, INPUT_PORT};

use crate::{
    boundary::Change,
    choose::Choice,
    doc::{Edit, EdgeId, FUSIONS, Item, Timing},
    docks::{Group, Place, Side},
    gesture::{Drag, Held, Loose},
    said::Kind,
    ui::panes::Pane,
};

/// An open graph.
#[derive(Clone, Debug, PartialEq)]
pub enum Which {
    /// The one shown.
    Shown,
    /// By the number it was opened with.
    Id(u64),
    /// By its name.
    Named(String),
}

/// What of the graph its canvas shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Camera {
    /// All of it.
    #[default]
    Fit,
    /// The point `at` in its middle.
    At { at: [f32; 2], zoom: f32 },
    /// An item in its middle (`None`: the whole graph's middle).
    On { item: Option<Item>, zoom: f32 },
}

/// What a menu is of.
#[derive(Clone, Debug, PartialEq)]
pub enum Of {
    /// The canvas, at a place.
    Background([f32; 2]),
    Item(Item),
    /// A node's port.
    Port { end: End, output: bool },
}

/// A picker or a menu open.
#[derive(Clone, Debug, PartialEq)]
pub enum Asked {
    Pick(Choice),
    Menu(Of),
}

/// A picker or a menu to be opened.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    pub asked: Asked,
    /// Where on the canvas; `None`: at what it is of.
    pub at: Option<[f32; 2]>,
    /// What a picker's filter starts as.
    pub filter: String,
}

impl Ask {
    pub fn pick(choice: Choice, at: Option<[f32; 2]>) -> Ask {
        Ask { asked: Asked::Pick(choice), at, filter: String::new() }
    }

    pub fn menu(of: Of, at: Option<[f32; 2]>) -> Ask {
        Ask { asked: Asked::Menu(of), at, filter: String::new() }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Edit(Which, Edit),
    Undo,
    Redo,
    /// Opens a file; `beside`: another time even if it is open.
    Open { path: String, beside: bool },
    /// Opens a file as a copy: a graph of no file, saving asks where and never writes the file
    /// read.
    OpenCopy(String),
    /// A new program's source, its build empty, written to that file (`None`: the first free
    /// `new.rs` where the user's own programs are) and opened, not built yet.
    New(Option<String>),
    Save,
    SaveAs(String),
    /// Closes a graph, asking first if it has unsaved edits.
    Close(Which),
    /// Closes a graph, its unsaved edits dropped.
    Discard(Which),
    Select(Which),
    Restart(Which),
    /// A change of how a graph is fed, run and checked, and where its outputs go.
    Around(Which, Change),
    /// Writes an output of the frame shown to its file.
    WriteOne(Which, String),
    /// Checks the frame shown against the reference renderer.
    CheckNow(Which),
    /// No frames are asked for, or they are again.
    Pause(bool),
    /// The worlds' values are held, or go on.
    Hold(bool),
    /// Brings a pane in front, its dock opened.
    Show(Pane),
    /// Brings a pane's tab in front, its dock as it is.
    Front(Pane),
    /// Takes a pane to a place.
    Dock(Pane, Place),
    /// Takes a pane's tab into a group, before the tab now at a place there.
    Tab(Pane, Group, usize),
    /// A dock as a strip, or open.
    Collapse(Side, bool),
    /// The share of the window a dock has.
    DockSize(Side, f32),
    /// The share of the right dock its upper tabs have.
    Split(f32),
    /// The view in the centre and the graph where it was, or back.
    Swap,
    /// The scale of the interface.
    Scale(f32),
    /// The scale of the text, beside the interface's.
    TextScale(f32),
    /// The preferences shown or not.
    Preferences(bool),
    /// What the editor had to say at its start was read.
    Heard,
    Cap(Option<f64>),
    Want(Option<f64>),
    /// Moves the pose: lengths ahead, right and up, then turns it by a yaw and a pitch.
    Fly { go: [f64; 3], turn: [f64; 2] },
    /// Sets the pose (eye, yaw, pitch): a jump of the view, not a flight; post effects' histories
    /// restart.
    Place([f64; 3], [f64; 2]),
    /// The speed flown at, in lengths per second.
    Speed(f64),
    /// One tile large (counted from 0), or all.
    Large(Option<usize>),
    Fullscreen(bool),
    /// One frame pixel per screen pixel, or scaled to fit.
    Exact(bool),
    /// The tiles' texts shown or not.
    Overlays(bool),
    /// Selects items of the shown graph, alone or beside what is selected.
    Pick { items: Vec<Item>, add: bool },
    /// Shows a graph, an item of it selected.
    PickIn(Which, Item),
    /// A group of a pane, by its key, opened or folded.
    Section(String, bool),
    /// The words the library's entries shown have.
    Filter(String),
    /// The log's lines of a kind shown or not.
    LogKind(Kind, bool),
    /// The log's lines shown, to the clipboard.
    CopyLog,
    /// Removes every build the APIs keep on disk.
    ClearBuilds,
    /// Adds a node of a component at a place of the canvas.
    AddAt { component: String, at: [f32; 2] },
    /// Removes what is selected, as one edit.
    Delete,
    /// Puts a node of the canvas at a place of its own.
    Move { item: Item, to: [f32; 2] },
    /// Folds a node's knobs or fields away, or not.
    Fold { item: Item, on: bool },
    /// Every node to where the layout puts it.
    Tidy,
    /// What of the graph the canvas shows.
    Look(Camera),
    /// Opens a picker or a menu.
    Ask(Ask),
    /// Closes the one open.
    Dismiss,
    /// Picks an entry of the open picker, by its key.
    Choose(String),
    /// Binds an output to an input, in place of what is bound there ([`crate::gesture::connect`]).
    Connect(EdgeId),
    /// Takes an edge to other ends, in place of what is bound there.
    Rewire { edge: EdgeId, to: EdgeId },
    /// A wire is dragged, or none is.
    Drag(Option<Drag>),
    /// Keeps what is selected, to be pasted.
    Copy,
    /// Pastes the source lines copied last, or those given, into the program's source.
    Paste { text: Option<String> },
    /// Another of what is selected, beside it.
    Duplicate,
    /// Shows an edge in the view: observed, a tile its own.
    SeeEdge(EdgeId),
    /// Shows what an output port hands on in the view.
    SeePort(End),
    /// Saves the tile of an output or observed edge as it is shown (a PNG), the value's words
    /// beside it.
    SavePicture(Which, String, String),
    /// The element at a pixel of a tile's picture (counted from 0) is shown as if pointed at.
    Point(Option<(usize, [u32; 2])>),
    /// Closes the editor, asking first if a graph has unsaved edits.
    Quit,
    /// Closes the editor, unsaved edits dropped.
    Leave,
    /// Takes back a question asked before closing.
    Stay,
    /// The graph files listed (true) or as a tree of their kinds (false).
    PickerList(bool),
    /// The listed graph files ordered by name, change or number of nodes, up or down.
    PickerSort(crate::choose::Sort),
    /// The hint line along the canvas and the view shown or not.
    Hints(bool),
    /// A graph shown in the graph pane as its text (true) or its canvas (false).
    AsText(Which, bool),
    /// A change of a program's source in its document: typed, or which side kept when its file
    /// changed under unsaved text.
    Code(Which, crate::doc::Typing),
    /// Graphs opened shown as their text (true) or their canvas.
    OpenAsText(bool),
    /// The text form's notes saying all the canvas shows (true), or only what is wrong and how
    /// the edges came out.
    Notes(bool),
    /// A change of the chain of post effects.
    Chain(crate::chain::Change),
    /// A tour: started, its step done for the user, gone back, left.
    Tour(crate::tour::Touring),
}

/// Commands waiting for the editor.
#[derive(Default)]
pub struct Queue(Vec<Command>);

impl Queue {
    pub fn push(&mut self, c: Command) {
        self.0.push(c);
    }

    /// Before what is waiting.
    pub(crate) fn precede(&mut self, c: Command) {
        self.0.insert(0, c);
    }

    /// Puts `held` back before what waits, in its order.
    pub fn hold(&mut self, held: impl IntoIterator<Item = Command>) {
        self.0.splice(0..0, held);
    }

    pub(crate) fn drain(&mut self) -> Vec<Command> {
        std::mem::take(&mut self.0)
    }
}

/// `node.port`; a bare name is an input node's output.
pub fn end(word: &str) -> Result<End, String> {
    let (node, port) = word.split_once('.').unwrap_or((word, INPUT_PORT));
    if node.is_empty() || port.is_empty() {
        return Err(format!("`{word}` is not node.port"));
    }
    Ok(End { node: node.into(), port: port.into() })
}

fn edge(from: &str, to: &str) -> Result<EdgeId, String> {
    Ok(EdgeId { from: end(from)?, to: end(to)? })
}

/// A number, or `-`: none.
pub fn number(word: &str) -> Result<Option<f64>, String> {
    match word {
        "-" => Ok(None),
        _ => word.parse().map(Some).map_err(|_| format!("`{word}` is not a number")),
    }
}

pub fn given(word: &str) -> Result<f64, String> {
    number(word)?.ok_or("a number is needed".into())
}

fn index(word: &str) -> Result<usize, String> {
    word.parse().map_err(|_| format!("`{word}` is not a whole number"))
}

/// A name, or `-`: none.
fn name(word: &str) -> Option<String> {
    (word != "-").then(|| word.to_string())
}

/// Names between commas; `-`: none.
fn names(word: &str) -> Vec<String> {
    name(word).map_or(vec![], |w| w.split(',').map(str::to_string).collect())
}

/// A value's name as one word: a space in it is `\s`, a backslash `\\`.
pub fn word(name: &str) -> String {
    name.replace('\\', "\\\\").replace(' ', "\\s")
}

/// The name `word` says, as [`word`] wrote it.
pub fn named(word: &str) -> String {
    let mut out = String::new();
    let mut rest = word;
    while let Some((before, after)) = rest.split_once('\\') {
        out.push_str(before);
        let (c, skipped) = match after.chars().next() {
            Some('s') => (' ', 1),
            Some('\\') => ('\\', 1),
            _ => ('\\', 0),
        };
        out.push(c);
        rest = &after[skipped..];
    }
    out + rest
}

pub(crate) fn on_off(word: &str) -> Result<bool, String> {
    match word {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(format!("`{word}` is not on or off")),
    }
}

fn pane(word: &str) -> Result<Pane, String> {
    let all = || Pane::all().map(Pane::name).collect::<Vec<_>>().join(", ");
    Pane::named(word).ok_or_else(|| format!("no pane `{word}` (there are: {})", all()))
}

fn side(word: &str) -> Result<Side, String> {
    Side::named(word).ok_or_else(|| format!("`{word}` is not left, right or bottom"))
}

/// An item: its kind and its name, or an edge's two ends.
pub fn item(words: &[&str]) -> Result<Item, String> {
    Ok(match words {
        ["node", id] => Item::Node(id.to_string()),
        ["input", n] => Item::Input(n.to_string()),
        ["output", n] => Item::Output(n.to_string()),
        ["edge", a, b] => Item::Edge(edge(a, b)?),
        _ => return Err(format!("`{}` is not node ID, input NAME, output NAME or edge A.out B.in", words.join(" "))),
    })
}

/// A zoom that can be drawn.
fn zoom(word: &str) -> Result<f32, String> {
    let z = given(word)?;
    if !(0.05..=5.0).contains(&z) {
        return Err(format!("no zoom from 0.05 to 5: {word}"));
    }
    Ok(z as f32)
}

/// Text in one line: `\n` is a line end, `\\` a backslash.
fn lines(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('n') => out.push('\n'),
                Some(c) => out.push(c),
                None => out.push('\\'),
            },
            c => out.push(c),
        }
    }
    out
}

/// An edit of the text form.
fn edit(words: &[&str], rest: &str) -> Result<Option<Edit>, String> {
    let s = |w: &&str| w.to_string();
    Ok(Some(match words {
        ["add-node", id, component] => Edit::AddNode { id: s(id), component: s(component) },
        ["remove-node", id] => Edit::RemoveNode { id: s(id) },
        ["rename-node", id, to] => Edit::RenameNode { id: s(id), to: s(to) },
        ["duplicate-node", id, to] => Edit::DuplicateNode { id: s(id), to: s(to) },
        ["component", id, component] => Edit::SetComponent { id: s(id), component: s(component) },
        ["unit", id, k] => Edit::SetUnit { id: s(id), unit: name(k) },
        ["api", id, a] => Edit::SetApi { id: s(id), api: name(a) },
        ["on", id, devices] => Edit::SetDevices { id: s(id), on: names(devices) },
        ["knob", id, knob, v] => match number(v) {
            Ok(value) => Edit::SetKnob { id: s(id), knob: s(knob), value },
            // Not a number: the name of a mode of the knob, said when the edit is made.
            Err(_) => Edit::SetKnobMode { id: s(id), knob: s(knob), mode: s(v) },
        },
        ["bind", a, b] => Edit::Bind(edge(a, b)?),
        ["unbind", a, b] => Edit::Unbind(edge(a, b)?),
        ["rebind", a, b, c, d] => Edit::Rebind { edge: edge(a, b)?, to: edge(c, d)? },
        ["timing", a, b, t] => Edit::SetTiming {
            edge: edge(a, b)?,
            timing: Timing::ALL.iter().find(|w| w.1 == *t).map(|w| w.0).ok_or_else(|| {
                format!("`{t}` is not {}", Timing::ALL.iter().map(|w| w.1).collect::<Vec<_>>().join(", "))
            })?,
        },
        ["fusion", a, b, f] => Edit::SetFusion {
            edge: edge(a, b)?,
            fuse: FUSIONS.iter().find(|w| w.1 == *f).map(|w| w.0).ok_or_else(|| {
                format!("`{f}` is not {}", FUSIONS.iter().map(|w| w.1).collect::<Vec<_>>().join(", "))
            })?,
        },
        ["edge-knob", a, b, knob, v] => Edit::SetEdgeKnob { edge: edge(a, b)?, knob: s(knob), value: number(v)? },
        ["add-gate", a, b] => Edit::AddGate { edge: edge(a, b)? },
        ["remove-gate", a, b, i] => Edit::RemoveGate { edge: edge(a, b)?, gate: index(i)? },
        ["gate-knob", a, b, i, knob, v] => Edit::SetGateKnob { edge: edge(a, b)?, gate: index(i)?, knob: s(knob), value: number(v)? },
        ["observe", a, b, n] => Edit::Observe { edge: edge(a, b)?, name: name(n) },
        ["add-unit", n, devices] => Edit::AddUnit { name: s(n), devices: names(devices) },
        ["remove-unit", n] => Edit::RemoveUnit { name: s(n) },
        ["rename-unit", n, to] => Edit::RenameUnit { name: s(n), to: s(to) },
        ["devices", n, devices] => Edit::SetUnitDevices { name: s(n), devices: names(devices) },
        ["add-input", n, ty @ ..] if !ty.is_empty() => Edit::AddInput { name: s(n), ty: ty.join(" ") },
        ["remove-input", n] => Edit::RemoveInput { name: s(n) },
        ["rename-input", n, to] => Edit::RenameInput { name: s(n), to: s(to) },
        ["input-type", n, ty] => Edit::SetInputType { name: s(n), ty: s(ty) },
        ["input-field", n, field, v] => Edit::SetField { name: s(n), field: s(field), value: number(v)? },
        ["add-output", n, from] => Edit::AddOutput { name: s(n), from: end(from)? },
        ["remove-output", n] => Edit::RemoveOutput { name: s(n) },
        ["rename-output", n, to] => Edit::RenameOutput { name: s(n), to: s(to) },
        ["output-from", n, from] => Edit::SetOutputFrom { name: s(n), from: end(from)? },
        ["insert", ..] => Edit::Paste(lines(rest)),
        ["describe", ..] => Edit::Describe(lines(rest)),
        ["replace", ..] => Edit::Replace(lines(rest)),
        _ => return Ok(None),
    }))
}

pub fn place(x: &str, y: &str) -> Result<[f32; 2], String> {
    Ok([given(x)? as f32, given(y)? as f32])
}

fn loose(words: &[&str]) -> Result<Loose, String> {
    match words {
        ["from", e] => Ok(Loose::From(end(e)?)),
        ["into", e] => Ok(Loose::Into(end(e)?)),
        _ => Err(format!("`{}` is not from A.out or into B.in", words.join(" "))),
    }
}

/// A wire held, as `drag` names it before the place.
fn held(words: &[&str]) -> Result<Held, String> {
    match words {
        ["edge", a, b, which @ ("from" | "into")] => Ok(Held::Edge { edge: edge(a, b)?, target: *which == "into" }),
        ["output", n] => Ok(Held::Shown { output: n.to_string() }),
        w => loose(w).map(Held::New).map_err(|_| format!("`{}` holds no wire: one of {} with its arguments", w.join(" "), firsts(DRAGS))),
    }
}

/// A picker to be opened: what is chosen, then `filter` and what it starts as.
/// The pickers `ask` opens: the first word, the arguments after it (the palette's words for
/// them, `X Y` a place) and what is picked.
pub const ASKS: &[(&str, &str, &str)] = &[
    ("node", "X Y", "a component for a new node at a place (then `from A.out` or `into B.in`: wired)"),
    ("component", "ID", "another component for a node"),
    ("input", "X Y", "a type for a new input node at a place"),
    ("input-type", "INPUT", "another type for an input node"),
    ("output", "X Y", "what a new output node at a place shows"),
    ("output-from", "OUTPUT", "what an output node shows"),
    ("unit", "ID", "the unit a node runs"),
    ("api", "ID", "the API a node's code is in"),
    ("on", "ID", "the devices a node runs on"),
    ("devices", "UNIT", "the devices driving a unit"),
    ("new-unit", "NEW", "the devices of a new unit of that name"),
    ("file", "", "a graph file to open"),
    ("file-beside", "", "a graph file to open beside the shown one"),
    ("copy", "", "a graph to copy into the shown one"),
    ("worlds", "", "a world to see"),
    ("goes", "OUTPUT", "where an output goes"),
    ("reference", "", "a reference to compare with"),
];

/// The menus `menu` opens: the first word, the arguments after it and what the menu is of.
pub const MENUS: &[(&str, &str, &str)] = &[
    ("background", "X Y", "the canvas's background at a place"),
    ("node", "ID", "a node"),
    ("input", "INPUT", "an input node"),
    ("output", "OUTPUT", "an output node"),
    ("edge", "A.out B.in", "a wire"),
    ("out", "A.out", "an output port"),
    ("in", "B.in", "an input port"),
];

/// The wires `drag` holds: the first word, the arguments after it (before the place) and what
/// is held.
pub const DRAGS: &[(&str, &str, &str)] = &[
    ("from", "A.out", "a new wire from an output port"),
    ("into", "B.in", "a new wire into an input port"),
    ("output", "OUTPUT", "what an output node shows"),
    ("edge", "A.out B.in from/into", "a wire by its start or its end"),
];

/// The first words of `table`, for a refusal.
fn firsts(table: &[(&str, &str, &str)]) -> String {
    table.iter().map(|t| t.0).collect::<Vec<_>>().join(", ")
}

fn ask(words: &[&str]) -> Result<Ask, String> {
    let at = words.iter().position(|w| *w == "filter").unwrap_or(words.len());
    let filter = words.get(at + 1..).map_or(String::new(), |f| f.join(" "));
    let s = |w: &&str| w.to_string();
    let choice = match &words[..at] {
        ["node", x, y] => Choice::Node { at: place(x, y)?, wire: None },
        ["node", x, y, w @ ..] => Choice::Node { at: place(x, y)?, wire: Some(loose(w)?) },
        ["component", id] => Choice::Component { id: s(id) },
        ["input", x, y] => Choice::Input { at: place(x, y)? },
        ["input-type", n] => Choice::InputType { name: s(n) },
        ["output", x, y] => Choice::Output { at: place(x, y)? },
        ["output-from", n] => Choice::OutputFrom { name: s(n) },
        ["unit", id] => Choice::Unit { id: s(id) },
        ["api", id] => Choice::Api { id: s(id) },
        ["on", id] => Choice::Devices { id: s(id) },
        ["devices", n] => Choice::UnitDevices { name: s(n) },
        ["new-unit", n] => Choice::NewUnit { name: s(n) },
        ["file"] => Choice::File { beside: false },
        ["file-beside"] => Choice::File { beside: true },
        ["copy"] => Choice::Copy,
        ["worlds"] => Choice::Worlds,
        ["goes", n] => Choice::Goes { output: named(n) },
        ["reference"] => Choice::Reference,
        w => return Err(format!("nothing to choose: `{}` (one of {} with its arguments)", w.join(" "), firsts(ASKS))),
    };
    let at = match choice {
        Choice::Node { at, .. } | Choice::Input { at } | Choice::Output { at } => Some(at),
        _ => None,
    };
    Ok(Ask { filter, ..Ask::pick(choice, at) })
}

fn drag(words: &[&str]) -> Result<Drag, String> {
    let [w @ .., x, y] = words else { return Err(format!("`{}` is no wire dragged to X Y", words.join(" "))) };
    Ok(Drag { held: held(w)?, to: place(x, y)? })
}

impl Command {
    /// Whether it asks whether a graph is saved: it waits for a graph being written.
    pub(crate) fn asks_saved(&self) -> bool {
        matches!(self, Command::Close(_) | Command::Quit)
    }

    /// Reads the text form of one command ([`crate::script`]).
    pub fn parse(line: &str) -> Result<Command, String> {
        let line = line.trim();
        let words: Vec<&str> = line.split_whitespace().collect();
        let rest = line.split_once(char::is_whitespace).map_or("", |(_, r)| r.trim());
        let numbers = |w: &[&str]| w.iter().map(|w| given(w)).collect::<Result<Vec<_>, _>>();
        if let Some(e) = edit(&words, rest)? {
            return Ok(Command::Edit(Which::Shown, e));
        }
        if let Some(c) = Change::parse(&words, rest)? {
            return Ok(Command::Around(Which::Shown, c));
        }
        if let Some(c) = crate::chain::Change::parse(&words)? {
            return Ok(Command::Chain(c));
        }
        Ok(match words.as_slice() {
            ["undo"] => Command::Undo,
            ["redo"] => Command::Redo,
            ["open", _, ..] => Command::Open { path: rest.into(), beside: false },
            ["open-beside", _, ..] => Command::Open { path: rest.into(), beside: true },
            ["open-copy", _, ..] => Command::OpenCopy(rest.into()),
            ["new"] => Command::New(None),
            ["new", _, ..] => Command::New(Some(rest.into())),
            ["save"] => Command::Save,
            ["save-as", _, ..] => Command::SaveAs(rest.into()),
            ["close"] => Command::Close(Which::Shown),
            ["discard"] => Command::Discard(Which::Shown),
            ["select", _, ..] => Command::Select(Which::Named(rest.into())),
            ["restart"] => Command::Restart(Which::Shown),
            ["show-edge", a, b] => Command::SeeEdge(edge(a, b)?),
            ["show-port", a] => Command::SeePort(end(a)?),
            ["save-picture", o, _, ..] => Command::SavePicture(Which::Shown, named(o), rest.split_once(char::is_whitespace).map_or("", |r| r.1).trim().into()),
            ["point", "-"] => Command::Point(None),
            ["point", tile, x, y] => {
                let pixel = |w: &str| w.parse().map_err(|_| format!("`{w}` is no pixel's place"));
                Command::Point(Some((index(tile)?, [pixel(x)?, pixel(y)?])))
            }
            ["write-one", o] => Command::WriteOne(Which::Shown, named(o)),
            ["check", "now"] => Command::CheckNow(Which::Shown),
            ["pause"] => Command::Pause(true),
            ["run"] => Command::Pause(false),
            ["hold", w] => Command::Hold(on_off(w)?),
            ["show", p] => Command::Show(pane(p)?),
            ["front", p] => Command::Front(pane(p)?),
            ["dock", p, to] => {
                let all = || Place::ALL.map(Place::name).join(", ");
                Command::Dock(pane(p)?, Place::named(to).ok_or_else(|| format!("`{to}` is none of {}", all()))?)
            }
            ["tab", p, g, at] => {
                let all = || Group::ALL.map(|g| g.1).join(", ");
                let g = Group::named(g).ok_or_else(|| format!("`{g}` is none of {}", all()))?;
                Command::Tab(pane(p)?, g, at.parse().map_err(|_| format!("`{at}` is no place among tabs"))?)
            }
            ["collapse", s, w] => Command::Collapse(side(s)?, on_off(w)?),
            ["dock-size", s, v] => Command::DockSize(side(s)?, given(v)? as f32),
            ["split", v] => Command::Split(given(v)? as f32),
            ["swap"] => Command::Swap,
            ["scale", v] => Command::Scale(given(v)? as f32),
            ["picker", w @ ("tree" | "list")] => Command::PickerList(*w == "list"),
            ["picker-sort", by, dir @ ("up" | "down")] => {
                let by = crate::choose::By::ALL.into_iter().find(|b| b.word() == *by).ok_or(format!("`{by}` is no order: name, changed or nodes"))?;
                Command::PickerSort(crate::choose::Sort { by, down: *dir == "down" })
            }
            ["hints", w @ ("on" | "off")] => Command::Hints(*w == "on"),
            ["form", w @ ("text" | "graph")] => Command::AsText(Which::Shown, *w == "text"),
            ["source", ..] => Command::Code(Which::Shown, crate::doc::Typing::Text(lines(rest))),
            ["source-keep", "file"] => Command::Code(Which::Shown, crate::doc::Typing::File),
            ["source-keep", "mine"] => Command::Code(Which::Shown, crate::doc::Typing::Mine),
            ["open-as-text", w @ ("on" | "off")] => Command::OpenAsText(*w == "on"),
            ["notes", w @ ("all" | "first")] => Command::Notes(*w == "all"),
            ["text-scale", v] => Command::TextScale(given(v)? as f32),
            ["preferences", w] => Command::Preferences(on_off(w)?),
            ["heard"] => Command::Heard,
            ["pick", "-"] => Command::Pick { items: vec![], add: false },
            ["pick", w @ ..] if w.iter().skip(2).any(|w| *w == "of") => {
                let (picked, graph) = rest.split_once(" of ").ok_or("no graph is named after `of`")?;
                Command::PickIn(Which::Named(graph.trim().into()), item(&picked.split_whitespace().collect::<Vec<_>>())?)
            }
            ["pick", w @ ..] => Command::Pick { items: vec![item(w)?], add: false },
            ["pick-also", w @ ..] => Command::Pick { items: vec![item(w)?], add: true },
            ["section", w] if on_off(w).is_ok() => return Err("a section's key is needed".into()),
            ["section", .., on] => Command::Section(rest.strip_suffix(on).unwrap_or(rest).trim().into(), on_off(on)?),
            ["filter", ..] => Command::Filter(rest.into()),
            ["log-kind", k, on] => {
                let all = || Kind::ALL.iter().map(|k| k.name()).collect::<Vec<_>>().join(", ");
                Command::LogKind(Kind::named(k).ok_or_else(|| format!("no kind `{k}` (there are: {})", all()))?, on_off(on)?)
            }
            ["copy-log"] => Command::CopyLog,
            ["clear-builds"] => Command::ClearBuilds,
            ["add-at", c, x, y] => Command::AddAt { component: c.to_string(), at: place(x, y)? },
            ["delete"] => Command::Delete,
            ["move", w @ .., x, y] => Command::Move { item: item(w)?, to: [given(x)? as f32, given(y)? as f32] },
            ["fold", w @ .., on] => Command::Fold { item: item(w)?, on: on_off(on)? },
            ["tidy"] => Command::Tidy,
            ["fit"] => Command::Look(Camera::Fit),
            ["look", x, y, z] => Command::Look(Camera::At { at: [given(x)? as f32, given(y)? as f32], zoom: zoom(z)? }),
            ["zoom", z] => Command::Look(Camera::On { item: None, zoom: zoom(z)? }),
            ["zoom", z, w @ ..] => Command::Look(Camera::On { item: Some(item(w)?), zoom: zoom(z)? }),
            ["ask", w @ ..] => Command::Ask(ask(w)?),
            ["menu", "out", e] => Command::Ask(Ask::menu(Of::Port { end: end(e)?, output: true }, None)),
            ["menu", "in", e] => Command::Ask(Ask::menu(Of::Port { end: end(e)?, output: false }, None)),
            ["menu", "background", x, y] => Command::Ask(Ask::menu(Of::Background(place(x, y)?), Some(place(x, y)?))),
            ["menu", w @ ..] => Command::Ask(Ask::menu(Of::Item(item(w).map_err(|_| format!("no menu of `{}`: one of {} with its arguments", w.join(" "), firsts(MENUS)))?), None)),
            ["dismiss"] => Command::Dismiss,
            ["palette", w @ ..] => Command::Ask(Ask::pick(Choice::Palette { line: w.join(" "), args: w.len().saturating_sub(1) }, None)),
            ["choose", _, ..] => Command::Choose(rest.into()),
            ["connect", a, b] => Command::Connect(edge(a, b)?),
            ["rewire", a, b, c, d] => Command::Rewire { edge: edge(a, b)?, to: edge(c, d)? },
            ["drag", "-"] => Command::Drag(None),
            ["drag", w @ ..] => Command::Drag(Some(drag(w)?)),
            ["copy"] => Command::Copy,
            ["paste"] => Command::Paste { text: None },
            ["duplicate"] => Command::Duplicate,
            ["cap", v] => Command::Cap(number(v)?),
            ["want", v] => Command::Want(number(v)?),
            ["fly", w @ ..] if w.len() == 5 => {
                let n = numbers(w)?;
                Command::Fly { go: [n[0], n[1], n[2]], turn: [n[3], n[4]] }
            }
            ["place", w @ ..] if w.len() == 5 => {
                let n = numbers(w)?;
                Command::Place([n[0], n[1], n[2]], [n[3], n[4]])
            }
            ["speed", v] => Command::Speed(given(v)?),
            ["large", "-"] => Command::Large(None),
            ["large", n] => Command::Large(Some(index(n)?)),
            ["fullscreen", w] => Command::Fullscreen(on_off(w)?),
            ["exact", w] => Command::Exact(on_off(w)?),
            ["overlays", w] => Command::Overlays(on_off(w)?),
            ["tour", w @ ..] => Command::Tour(crate::tour::Touring::parse(w)?),
            _ => return Err(format!("no such command: `{line}`")),
        })
    }
}
