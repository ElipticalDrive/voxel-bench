//! A tour: a file of steps played over the shown program, one at a time. A step says what to do
//! and why, holds the script's lines that do it ("do it for me") and the conditions on the
//! structure or its program that say it is done; the player goes on once they hold. Nothing here
//! names a component, a structure or a step: those are the file's.
//!
//! The file: steps parted by blank lines, `#` lines skipped; each line of a step starts with a
//! word:
//!
//! ```text
//! say Words shown, `{doc COMPONENT}` the first sentence of its documentation,
//! say `{knob COMPONENT.KNOB}` a knob's (`{knob TYPE.KNOB}` an input node's), `{type COMPONENT.PORT}` the type a port carries with
//! say its sentence, `{world WORLD}` the first sentence of a world's, `{menu KEY}` the label of
//! say the button over the text that adds (`add`) and of its menu's entries (`node`, `input`,
//! say `output`).
//! do a line of the script (several: done in turn)
//! done node COMPONENT
//! done input TYPE
//! done edge FROM TO
//! done output COMPONENT.PORT
//! done world TYPE
//! done knob COMPONENT.KNOB (or TYPE.KNOB)
//! done runs
//! done picture
//! ```
//!
//! `node`: a node of the component is there; `input`: an input node of the type; `edge`: an
//! edge joins the ends, each `COMPONENT.PORT` or a bare type (an input node's); `output`: an
//! output node shows the port; `world`: a world feeds the input of the type; `knob`: a node of
//! the component, or an input node of the type, has the knob away from its default; `runs`: the program runs as the structure
//! is; `picture`: an output gave a picture.
use mr_core::structure::{End, BuiltStructure};

use crate::{
    command::Command,
    describe::Described,
    editor::Open,
    session::State,
};

/// The tour shipped, started by `tour` alone.
pub const SHIPPED: &str = include_str!("../../../tours/first.tour");

/// An end of an edge as a condition names it.
#[derive(Clone, Debug, PartialEq)]
pub enum Side {
    Port { component: String, port: String },
    Input(String),
}

/// What holds once a step is done.
#[derive(Clone, Debug, PartialEq)]
pub enum Done {
    Node(String),
    Input(String),
    Edge(Side, Side),
    Output { component: String, port: String },
    World(String),
    /// Of a component's node, or of an input node of a type.
    Knob { of: String, knob: String },
    Runs,
    Picture,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub say: String,
    pub lines: Vec<String>,
    pub done: Vec<Done>,
}

/// What the `tour` command does.
#[derive(Clone, Debug, PartialEq)]
pub enum Touring {
    /// Starts the tour shipped.
    Start,
    /// Runs the step's lines.
    Do,
    Back,
    Leave,
}

impl Touring {
    pub fn parse(words: &[&str]) -> Result<Touring, String> {
        Ok(match words {
            [] => Touring::Start,
            ["do"] => Touring::Do,
            ["back"] => Touring::Back,
            ["leave"] => Touring::Leave,
            _ => return Err(format!("`tour {}`: tour, tour do, tour back or tour leave", words.join(" "))),
        })
    }
}

fn dotted(s: &str) -> Result<(String, String), String> {
    let (a, b) = s.split_once('.').ok_or(format!("`{s}` is no COMPONENT.NAME"))?;
    Ok((a.into(), b.into()))
}

fn side(s: &str) -> Result<Side, String> {
    Ok(match s.split_once('.') {
        Some((c, p)) => Side::Port { component: c.into(), port: p.into() },
        None => Side::Input(s.into()),
    })
}

impl Done {
    pub fn parse(line: &str) -> Result<Done, String> {
        let words: Vec<&str> = line.split_whitespace().collect();
        Ok(match words.as_slice() {
            ["node", c] => Done::Node(c.to_string()),
            ["input", t @ ..] if !t.is_empty() => Done::Input(t.join(" ")),
            ["edge", a @ .., b] if !a.is_empty() => Done::Edge(side(&a.join(" "))?, side(b)?),
            ["output", p] => dotted(p).map(|(component, port)| Done::Output { component, port })?,
            ["world", t @ ..] if !t.is_empty() => Done::World(t.join(" ")),
            ["knob", k @ ..] if !k.is_empty() => dotted(&k.join(" ")).map(|(of, knob)| Done::Knob { of, knob })?,
            ["runs"] => Done::Runs,
            ["picture"] => Done::Picture,
            _ => return Err(format!("`{line}` is no condition of a step")),
        })
    }

    /// Whether it holds of structure `open`.
    pub fn holds(&self, open: &Open, library: &Described) -> bool {
        let g = open.doc.graph();
        let of = |component: &str, end: &End| g.nodes.iter().any(|n| n.id == end.node && n.component == component);
        let at = |s: &Side, end: &End| match s {
            Side::Port { component, port } => end.port == *port && of(component, end),
            Side::Input(ty) => g.inputs.iter().any(|i| i.name == end.node && i.ty == *ty),
        };
        match self {
            Done::Node(c) => g.nodes.iter().any(|n| n.component == *c),
            Done::Input(t) => g.inputs.iter().any(|i| i.ty == *t),
            Done::Edge(a, b) => g.edges.iter().any(|e| at(a, &e.from) && at(b, &e.to)),
            Done::Output { component, port } => g.outputs.iter().any(|(_, e)| e.port == *port && of(component, e)),
            Done::World(t) => g.inputs.iter().any(|i| i.ty == *t && open.around.world(library, i).is_some()),
            Done::Knob { of, knob } => {
                // With what the editor sets of its input nodes beside the program's source.
                let mut g = g.clone();
                open.around.over(&mut g);
                let default = library.knob(of, knob).map(|k| k.default_value());
                let nodes = g.nodes.iter().filter(|n| n.component == *of).flat_map(|n| &n.knobs);
                let inputs = g.inputs.iter().filter(|i| i.ty == *of).flat_map(|i| &i.fields);
                nodes.chain(inputs).any(|(k, v)| k == knob && Some(*v) != default)
            }
            Done::Runs => matches!(open.session.state(), State::Runs { .. }),
            Done::Picture => open.session.outputs().iter().any(|o| o.extent.is_some()),
        }
    }

    /// The names it holds that the library has not.
    pub fn unknown(&self, library: &Described) -> Vec<String> {
        let component = |c: &str| library.component(c).map_or(vec![format!("component {c}")], |_| vec![]);
        let port = |c: &str, p: &str, output: bool| match library.component(c) {
            None => vec![format!("component {c}")],
            Some(a) => {
                let ports = if output { &a.outputs } else { &a.inputs };
                if ports.iter().any(|x| x.name == p) { vec![] } else { vec![format!("port {c}.{p}")] }
            }
        };
        let ty = |t: &str| if library.edge_types.iter().any(|e| e.name == t) { vec![] } else { vec![format!("type {t}")] };
        let end = |s: &Side, output: bool| match s {
            Side::Port { component, port: p } => port(component, p, output),
            Side::Input(t) => ty(t),
        };
        match self {
            Done::Node(c) => component(c),
            Done::Input(t) | Done::World(t) => ty(t),
            Done::Edge(a, b) => [end(a, true), end(b, false)].concat(),
            Done::Output { component, port: p } => port(component, p, true),
            Done::Knob { of, knob } => match library.knob(of, knob) {
                Some(_) => vec![],
                None => vec![format!("knob {of}.{knob}")],
            },
            Done::Runs | Done::Picture => vec![],
        }
    }
}

/// Reads a tour; an error names its line.
pub fn parse(text: &str) -> Result<Vec<Step>, String> {
    let mut steps = vec![];
    let mut step: Option<Step> = None;
    for (i, line) in text.lines().enumerate().map(|(i, l)| (i + 1, l.trim())) {
        if line.starts_with('#') {
            continue;
        }
        if line.is_empty() {
            steps.extend(step.take());
            continue;
        }
        let s = step.get_or_insert(Step { say: String::new(), lines: vec![], done: vec![] });
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        match word {
            "say" if s.say.is_empty() => s.say = rest.into(),
            "say" => s.say = format!("{} {rest}", s.say),
            "do" => {
                Command::parse(rest).map_err(|e| format!("line {i}: {e}"))?;
                s.lines.push(rest.into());
            }
            "done" => s.done.push(Done::parse(rest).map_err(|e| format!("line {i}: {e}"))?),
            _ => return Err(format!("line {i}: a step's line starts with say, do or done")),
        }
    }
    steps.extend(step);
    match steps.iter().position(|s| s.say.is_empty() || s.done.is_empty()) {
        Some(n) => Err(format!("step {} has no say or no done", n + 1)),
        None => Ok(steps),
    }
}

/// The first sentence of a text.
fn sentence(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match flat.find(". ") {
        Some(k) => flat[..=k].into(),
        None => flat,
    }
}

/// A step's words with what it names of the library put in: `{doc C}`, `{knob C.K}`,
/// `{type C.P}`, `{world W}`, and the menu's labels, `{menu KEY}`; what neither has is left as
/// written.
pub fn words(say: &str, library: &Described) -> String {
    let mut out = String::new();
    let mut rest = say;
    while let Some(k) = rest.find('{') {
        let Some(end) = rest[k..].find('}') else { break };
        out.push_str(&rest[..k]);
        let inner = &rest[k + 1..k + end];
        out.push_str(&put(inner, library).unwrap_or_else(|| rest[k..=k + end].into()));
        rest = &rest[k + end + 1..];
    }
    out.push_str(rest);
    out
}

fn put(inner: &str, library: &Described) -> Option<String> {
    let (what, name) = inner.split_once(' ')?;
    match what {
        "doc" => library.component(name).map(|a| sentence(a.doc)),
        "knob" => {
            let (of, k) = name.split_once('.')?;
            library.knob(of, k).map(|x| x.doc.to_string())
        }
        "type" => {
            let (c, p) = name.split_once('.')?;
            let a = library.component(c)?;
            let port = a.outputs.iter().chain(&a.inputs).find(|x| x.name == p)?;
            let ty = port.ty.clone()?;
            Some(port.ty_doc.as_ref().map_or(ty.clone(), |d| format!("{ty} ({})", d.trim_end_matches('.'))))
        }
        "world" => library.worlds.iter().find(|w| w.name == name).map(|w| sentence(w.doc)),
        "menu" => crate::ui::menu::ENTRIES.iter().find(|e| e.0 == name).map(|e| e.1.to_string()),
        _ => None,
    }
}

/// A tour being played.
#[derive(Clone, Debug)]
pub struct Playing {
    pub steps: Vec<Step>,
    /// The step shown.
    pub at: usize,
    /// Gone back to: the structure's version then; the step does not go on by itself until it
    /// changes.
    pub held: Option<u64>,
}

impl Playing {
    pub fn new(steps: Vec<Step>) -> Playing {
        Playing { steps, at: 0, held: None }
    }

    /// Whether the step shown reads the outputs of the structure shown (looks for a picture).
    pub(crate) fn reads_outputs(&self) -> bool {
        self.steps.get(self.at).is_some_and(|s| s.done.contains(&Done::Picture))
    }

    pub fn step(&self) -> Option<&Step> {
        self.steps.get(self.at)
    }

    pub fn ended(&self) -> bool {
        self.at >= self.steps.len()
    }

    /// Goes on past every step whose conditions hold of `open`.
    pub fn follow(&mut self, open: &Open, library: &Described) {
        if self.held.is_some_and(|v| v == open.doc.version()) {
            return;
        }
        self.held = None;
        while let Some(s) = self.step()
            && s.done.iter().all(|d| d.holds(open, library))
        {
            self.at += 1;
        }
    }

    pub fn back(&mut self, open: Option<&Open>) {
        self.at = self.at.saturating_sub(1);
        self.held = open.map(|o| o.doc.version());
    }
}

/// Whether structure `g` is empty: no node, input or output.
pub fn empty(g: &BuiltStructure) -> bool {
    g.nodes.is_empty() && g.inputs.is_empty() && g.outputs.is_empty()
}

impl crate::editor::Editor {
    /// Makes a `tour` command.
    pub(crate) fn touring(&mut self, t: Touring) -> Result<(), String> {
        match t {
            Touring::Start => {
                if self.shown().is_none_or(|o| !empty(o.doc.graph())) {
                    self.push(Command::New(None));
                }
                self.tour = Some(Playing::new(parse(SHIPPED)?));
            }
            Touring::Do => {
                let step = self.tour.as_ref().and_then(Playing::step).ok_or("no step of a tour is shown")?;
                for line in step.lines.clone() {
                    self.push(Command::parse(&line)?);
                }
            }
            Touring::Back => {
                let mut playing = self.tour.take().ok_or("no tour is played")?;
                playing.back(self.shown());
                self.tour = Some(playing);
            }
            Touring::Leave => self.tour = None,
        }
        Ok(())
    }

    /// The tour played goes on past the steps done in the shown program.
    pub(crate) fn follow_tour(&mut self) {
        let Some(mut playing) = self.tour.take() else { return };
        if let Some(open) = self.shown() {
            playing.follow(open, &self.library);
        }
        self.tour = Some(playing);
    }
}
