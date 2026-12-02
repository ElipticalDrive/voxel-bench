//! Everything the user can do, as commands: the UI pushes them into a [`Queue`], which the
//! editor drains once a frame, and a script plays them. Their text form, one per line, is
//! [`crate::script`]'s documentation.
use mr_core::graph::{End, INPUT_PORT};

use crate::doc::{Edit, EdgeId, Item, Timing};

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Pane {
    Graph,
    View,
    Inspector,
    Text,
    Log,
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

impl Pane {
    pub const ALL: [(Pane, &'static str); 5] =
        [(Pane::Graph, "graph"), (Pane::View, "view"), (Pane::Inspector, "inspector"), (Pane::Text, "text"), (Pane::Log, "log")];
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Edit(Which, Edit),
    Undo,
    Redo,
    /// Opens a file; `beside`: another time even if it is open.
    Open { path: String, beside: bool },
    New,
    Save,
    SaveAs(String),
    /// Closes a graph, asking first if it has unsaved edits.
    Close(Which),
    /// Closes a graph, its unsaved edits dropped.
    Discard(Which),
    Select(Which),
    Restart(Which),
    /// No frames are asked for, or they are again.
    Pause(bool),
    /// The worlds' values are held, or go on.
    Hold(bool),
    /// Shows or hides a pane.
    Show(Pane, bool),
    Cap(Option<f64>),
    Want(Option<f64>),
    /// Moves the pose: lengths ahead, right and up, then turns it by a yaw and a pitch.
    Fly { go: [f64; 3], turn: [f64; 2] },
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
    /// Closes the editor, asking first if a graph has unsaved edits.
    Quit,
    /// Closes the editor, unsaved edits dropped.
    Leave,
    /// Takes back a question asked before closing.
    Stay,
}

/// Commands waiting for the editor.
#[derive(Default)]
pub struct Queue(Vec<Command>);

impl Queue {
    pub fn push(&mut self, c: Command) {
        self.0.push(c);
    }

    pub fn drain(&mut self) -> Vec<Command> {
        std::mem::take(&mut self.0)
    }
}

/// `node.port`; a bare name is an input node's output.
fn end(word: &str) -> Result<End, String> {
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
fn number(word: &str) -> Result<Option<f64>, String> {
    match word {
        "-" => Ok(None),
        _ => word.parse().map(Some).map_err(|_| format!("`{word}` is not a number")),
    }
}

fn given(word: &str) -> Result<f64, String> {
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

fn on_off(word: &str) -> Result<bool, String> {
    match word {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(format!("`{word}` is not on or off")),
    }
}

fn pane(word: &str) -> Result<Pane, String> {
    let all = Pane::ALL.iter().map(|p| p.1).collect::<Vec<_>>().join(", ");
    Pane::ALL.iter().find(|p| p.1 == word).map(|p| p.0).ok_or(format!("no pane `{word}` (there are: {all})"))
}

/// An item: its kind and its name, or an edge's two ends.
fn item(words: &[&str]) -> Result<Item, String> {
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
        ["kernel", id, k] => Edit::SetKernel { id: s(id), kernel: name(k) },
        ["api", id, a] => Edit::SetApi { id: s(id), api: name(a) },
        ["on", id, devices] => Edit::SetDevices { id: s(id), on: names(devices) },
        ["knob", id, knob, v] => Edit::SetKnob { id: s(id), knob: s(knob), value: number(v)? },
        ["bind", a, b] => Edit::Bind(edge(a, b)?),
        ["unbind", a, b] => Edit::Unbind(edge(a, b)?),
        ["rebind", a, b, c, d] => Edit::Rebind { edge: edge(a, b)?, to: edge(c, d)? },
        ["timing", a, b, t] => Edit::SetTiming {
            edge: edge(a, b)?,
            timing: match *t {
                "in-frame" => Timing::InFrame,
                "late" => Timing::Late,
                "async" => Timing::Async,
                "iterated" => Timing::Iterated,
                _ => return Err(format!("`{t}` is not in-frame, late, async or iterated")),
            },
        },
        ["fusion", a, b, f] => Edit::SetFusion {
            edge: edge(a, b)?,
            fuse: match *f {
                "rules" => None,
                "fuse" => Some(true),
                "apart" => Some(false),
                _ => return Err(format!("`{f}` is not rules, fuse or apart")),
            },
        },
        ["edge-knob", a, b, knob, v] => Edit::SetEdgeKnob { edge: edge(a, b)?, knob: s(knob), value: number(v)? },
        ["add-gate", a, b] => Edit::AddGate { edge: edge(a, b)? },
        ["remove-gate", a, b, i] => Edit::RemoveGate { edge: edge(a, b)?, gate: index(i)? },
        ["gate-knob", a, b, i, knob, v] => Edit::SetGateKnob { edge: edge(a, b)?, gate: index(i)?, knob: s(knob), value: number(v)? },
        ["observe", a, b, n] => Edit::Observe { edge: edge(a, b)?, name: name(n) },
        ["add-kernel", n, devices] => Edit::AddKernel { name: s(n), devices: names(devices) },
        ["remove-kernel", n] => Edit::RemoveKernel { name: s(n) },
        ["rename-kernel", n, to] => Edit::RenameKernel { name: s(n), to: s(to) },
        ["devices", n, devices] => Edit::SetKernelDevices { name: s(n), devices: names(devices) },
        ["add-input", n, ty] => Edit::AddInput { name: s(n), ty: s(ty) },
        ["remove-input", n] => Edit::RemoveInput { name: s(n) },
        ["rename-input", n, to] => Edit::RenameInput { name: s(n), to: s(to) },
        ["input-type", n, ty] => Edit::SetInputType { name: s(n), ty: s(ty) },
        ["input-field", n, field, v] => Edit::SetField { name: s(n), field: s(field), value: number(v)? },
        ["add-output", n, from] => Edit::AddOutput { name: s(n), from: end(from)? },
        ["remove-output", n] => Edit::RemoveOutput { name: s(n) },
        ["rename-output", n, to] => Edit::RenameOutput { name: s(n), to: s(to) },
        ["output-from", n, from] => Edit::SetOutputFrom { name: s(n), from: end(from)? },
        ["output-knob", n, knob, v] => Edit::SetOutputKnob { name: s(n), knob: s(knob), value: number(v)? },
        ["describe", ..] => Edit::Describe(lines(rest)),
        ["replace", ..] => Edit::Replace(lines(rest)),
        _ => return Ok(None),
    }))
}

impl Command {
    /// Reads the text form of one command ([`crate::script`]).
    pub fn parse(line: &str) -> Result<Command, String> {
        let line = line.trim();
        let words: Vec<&str> = line.split_whitespace().collect();
        let rest = line.split_once(char::is_whitespace).map_or("", |(_, r)| r.trim());
        let numbers = |w: &[&str]| w.iter().map(|w| given(w)).collect::<Result<Vec<_>, _>>();
        if let Some(e) = edit(&words, rest)? {
            return Ok(Command::Edit(Which::Shown, e));
        }
        Ok(match words.as_slice() {
            ["undo"] => Command::Undo,
            ["redo"] => Command::Redo,
            ["open", _, ..] => Command::Open { path: rest.into(), beside: false },
            ["open-beside", _, ..] => Command::Open { path: rest.into(), beside: true },
            ["new"] => Command::New,
            ["save"] => Command::Save,
            ["save-as", _, ..] => Command::SaveAs(rest.into()),
            ["close"] => Command::Close(Which::Shown),
            ["discard"] => Command::Discard(Which::Shown),
            ["select", _, ..] => Command::Select(Which::Named(rest.into())),
            ["restart"] => Command::Restart(Which::Shown),
            ["pause"] => Command::Pause(true),
            ["run"] => Command::Pause(false),
            ["hold", w] => Command::Hold(on_off(w)?),
            ["show", p] => Command::Show(pane(p)?, true),
            ["hide", p] => Command::Show(pane(p)?, false),
            ["pick", "-"] => Command::Pick { items: vec![], add: false },
            ["pick", w @ ..] => Command::Pick { items: vec![item(w)?], add: false },
            ["pick-also", w @ ..] => Command::Pick { items: vec![item(w)?], add: true },
            ["delete"] => Command::Delete,
            ["move", w @ .., x, y] => Command::Move { item: item(w)?, to: [given(x)? as f32, given(y)? as f32] },
            ["fold", w @ .., on] => Command::Fold { item: item(w)?, on: on_off(on)? },
            ["tidy"] => Command::Tidy,
            ["fit"] => Command::Look(Camera::Fit),
            ["look", x, y, z] => Command::Look(Camera::At { at: [given(x)? as f32, given(y)? as f32], zoom: zoom(z)? }),
            ["zoom", z] => Command::Look(Camera::On { item: None, zoom: zoom(z)? }),
            ["zoom", z, w @ ..] => Command::Look(Camera::On { item: Some(item(w)?), zoom: zoom(z)? }),
            ["cap", v] => Command::Cap(number(v)?),
            ["want", v] => Command::Want(number(v)?),
            ["fly", w @ ..] if w.len() == 5 => {
                let n = numbers(w)?;
                Command::Fly { go: [n[0], n[1], n[2]], turn: [n[3], n[4]] }
            }
            ["speed", v] => Command::Speed(given(v)?),
            ["large", "-"] => Command::Large(None),
            ["large", n] => Command::Large(Some(index(n)?)),
            ["fullscreen", w] => Command::Fullscreen(on_off(w)?),
            ["exact", w] => Command::Exact(on_off(w)?),
            ["overlays", w] => Command::Overlays(on_off(w)?),
            _ => return Err(format!("no such command: `{line}`")),
        })
    }
}
