//! The boundary of a graph: what feeds each input node, where each output goes, how the graph is
//! run and checked. What drives a field, what feeds a type and which features there are is found
//! by type among what the library and the worlds declare.
//!
//! [`Around`] is what the program around a graph sets beside what its file holds, [`Change`] a
//! change of it. [`input`], [`output`] and [`page`] are it as lines, drawn alike on the canvas
//! and in the inspector. [`Boundary`] gives a running program its inputs' values, [`check`]
//! compares a frame with the reference renderer's.
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use mr_core::{Graph, InputValue, Library, Mode, Options, Status, compile::Output, features::Supported, graph::InputSpec};
use mr_parts::{
    Dimensions, Feeder, Viewpoint,
    flown::{self, Given, Pose},
    pipeline::{self, Check},
    sink::Sink,
};

use crate::{
    choose::Choice,
    command::{self, Command, Which, given, number, on_off},
    describe::{Described, FieldAbout, WorldAbout},
    doc::{Edit, Item},
    gesture,
    values::Look,
};

/// What sets a field of an input node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    /// The value typed, in the graph's text.
    Typed,
    /// The viewpoint flown.
    Flown,
    /// The size of the tile the graph's frames are shown in.
    View,
}

impl By {
    pub fn mark(self) -> &'static str {
        match self {
            By::Typed => "🔒",
            By::Flown => "✈",
            By::View => "⛶",
        }
    }

    pub fn doc(self) -> &'static str {
        match self {
            By::Typed => "the value typed, kept in the graph",
            By::Flown => "flown: follows the camera flown in the view",
            By::View => "follows the view: the size of the tile the frames are shown in",
        }
    }
}

/// What the program around a graph sets, beside what its file holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Around {
    /// The fields typed though something drives them: input, field.
    pub typed: Vec<(String, String)>,
    /// The worlds chosen: input, world.
    pub worlds: Vec<(String, String)>,
    /// The worlds' settings: world, setting, value.
    pub settings: Vec<(String, String, f64)>,
    /// Where outputs go, where that is said.
    pub sinks: Vec<(String, Sink)>,
    /// How values are shown in the view, where that is chosen: output, how.
    pub looks: Vec<(String, Look)>,
    /// The largest values typed of fields' ramps: output, field, value.
    pub maxima: Vec<(String, String, f64)>,
    /// The outputs whose file is written every frame.
    pub write: Vec<String>,
    /// Whether it runs in a process of its own.
    pub process: bool,
    pub options: Options,
    /// Whether the first frame after each compile is checked.
    pub check: bool,
    /// The reference graph's file, where it is not the default.
    pub reference: Option<String>,
}

impl Default for Around {
    fn default() -> Around {
        Around { typed: vec![], worlds: vec![], settings: vec![], sinks: vec![], looks: vec![], maxima: vec![], write: vec![], process: false, options: Options::default(), check: true, reference: None }
    }
}

/// A change of [`Around`].
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    /// A field is the value typed (`None`: the one it has).
    Lock { input: String, field: String, value: Option<f64> },
    /// A field is what drives it.
    Drive { input: String, field: String },
    World { input: String, world: String },
    /// `None`: its default.
    Setting { world: String, setting: String, value: Option<f64> },
    Goes { output: String, to: Sink },
    /// How an output or observed edge is shown (`None`: as its type is by itself).
    Look { output: String, look: Option<Look> },
    /// The largest value of a field's ramp (`None`: found from each frame).
    Max { output: String, field: String, max: Option<f64> },
    Write { output: String, on: bool },
    Process(bool),
    /// `None`: its default.
    Option { name: String, value: Option<f64> },
    Check(bool),
    Reference(Option<String>),
}

/// Where an output goes, in the editor's words.
pub fn sink(to: &Sink) -> String {
    match to {
        Sink::Window => "view".into(),
        Sink::File(p) => format!("file {}", p.display()),
        Sink::Nowhere => "nowhere".into(),
    }
}

/// The first word of each place an output goes in a script with what it is.
pub const SINKS: [(&str, &str); 3] = [
    ("view", "shown in a tile of the view"),
    ("nowhere", "made, neither shown nor written"),
    ("file", "file PATH: written to a file"),
];

/// Reads [`sink`].
pub fn parse_sink(text: &str) -> Result<Sink, String> {
    match text.trim() {
        "view" => Ok(Sink::Window),
        "nowhere" => Ok(Sink::Nowhere),
        t => match t.strip_prefix("file ").map(str::trim) {
            Some(p) if !p.is_empty() => Ok(Sink::File(p.into())),
            _ => Err(format!("`{t}` is not {}", SINKS.map(|s| s.0).join(", "))),
        },
    }
}

impl Change {
    /// Reads its text form ([`crate::script`]); `None`: the words are no change.
    pub fn parse(words: &[&str], rest: &str) -> Result<Option<Change>, String> {
        let s = |w: &&str| w.to_string();
        let o = |w: &&str| command::named(w);
        Ok(Some(match words {
            ["lock", input, field] => Change::Lock { input: s(input), field: s(field), value: None },
            ["lock", input, field, v] => Change::Lock { input: s(input), field: s(field), value: Some(given(v)?) },
            ["drive", input, field] => Change::Drive { input: s(input), field: s(field) },
            ["world", input, world] => Change::World { input: s(input), world: s(world) },
            ["setting", world, setting, v] => Change::Setting { world: s(world), setting: s(setting), value: number(v)? },
            ["goes", output, _, ..] => Change::Goes { output: o(output), to: parse_sink(rest.split_once(char::is_whitespace).map_or("", |r| r.1))? },
            ["show-as", output, "-"] => Change::Look { output: o(output), look: None },
            ["show-as", output, w @ ..] => Change::Look { output: o(output), look: Some(Look::parse(w)?) },
            ["max", output, field, v] => Change::Max { output: o(output), field: s(field), max: number(v)? },
            ["write", output, w] => Change::Write { output: s(output), on: on_off(w)? },
            ["isolate", "thread"] => Change::Process(false),
            ["isolate", "process"] => Change::Process(true),
            ["option", name, v] => Change::Option { name: s(name), value: number(v)? },
            ["check", w] if *w != "now" => Change::Check(on_off(w)?),
            ["reference", "-"] => Change::Reference(None),
            ["reference", _, ..] => Change::Reference(Some(rest.into())),
            _ => return Ok(None),
        }))
    }

    /// Why it cannot be made on `graph`, if it cannot; `observed`: what its program says it
    /// observes ([`Status::observed`]).
    pub fn refused(&self, graph: &Graph, library: &Described, observed: &[(String, String)]) -> Result<(), String> {
        let input = |name: &str| graph.inputs.iter().find(|i| i.name == name).ok_or(format!("no input node `{name}`"));
        let output = |name: &str| graph.outputs.iter().find(|o| o.0 == name).ok_or(format!("no output node `{name}`"));
        let value = |name: &str| {
            let named = gesture::names_values(graph, name) || observed.iter().any(|o| o.0 == name);
            named.then_some(()).ok_or(format!("no output node or observed edge `{name}`"))
        };
        let names = |all: Vec<&str>| all.join(", ");
        match self {
            Change::Lock { input: name, field, .. } => {
                let fields = library.fields(input(name)?);
                let all = || names(fields.iter().map(|f| f.name.as_str()).collect());
                fields.iter().find(|f| f.name == *field).map(drop).ok_or_else(|| format!("input node `{name}` has no field `{field}` (it has: {})", all()))
            }
            Change::Drive { input: name, field } => {
                let driver = library.driver(&input(name)?.ty, field);
                driver.map(drop).ok_or(format!("nothing drives field `{field}` of input node `{name}`"))
            }
            Change::World { input: name, world } => {
                let feeding = library.feeding(&input(name)?.ty);
                let all = || names(feeding.iter().map(|w| w.name).collect());
                feeding.iter().find(|w| w.name == world).map(drop).ok_or_else(|| format!("no world `{world}` feeds input node `{name}` (these do: {})", all()))
            }
            Change::Setting { world, setting, .. } => {
                let all = || names(library.worlds.iter().map(|w| w.name).collect());
                let w = library.worlds.iter().find(|w| w.name == world).ok_or_else(|| format!("no world `{world}` (there are: {})", all()))?;
                let all = || names(w.settings.iter().map(|s| s.0).collect());
                w.settings.iter().find(|s| s.0 == setting).map(drop).ok_or_else(|| format!("world `{world}` has no setting `{setting}` (it has: {})", all()))
            }
            Change::Goes { output: name, .. } | Change::Look { output: name, .. } => value(name),
            Change::Max { output: name, max, .. } => match max {
                Some(m) if !(m.is_finite() && *m > 0.0) => Err(format!("a ramp goes from 0 to a number above it: {m}")),
                _ => value(name),
            },
            Change::Write { output: name, .. } => output(name).map(drop),
            Change::Option { name, value } => match value {
                Some(v) => Options::default().with(name, *v).map(drop),
                None => Options::KNOBS.iter().find(|k| k.knob.name == name).map(drop).ok_or(format!("no option `{name}`")),
            },
            Change::Process(_) | Change::Check(_) | Change::Reference(_) => Ok(()),
        }
    }
}

impl Around {
    /// Makes `change` on `graph`: a world chosen for one input is chosen too for every other
    /// input of the graph it feeds that has no world chosen (one world, one set of settings).
    pub fn choose(&mut self, change: &Change, graph: &Graph, library: &Described) {
        self.take(change);
        if let Change::World { world, .. } = change {
            for i in &graph.inputs {
                let feeds = library.feeding(&i.ty).iter().any(|w| w.name == world);
                if feeds && !self.worlds.iter().any(|w| w.0 == i.name) {
                    self.worlds.push((i.name.clone(), world.clone()));
                }
            }
        }
    }

    /// Makes `change`.
    pub fn take(&mut self, change: &Change) {
        match change.clone() {
            Change::Lock { input, field, .. } => {
                let at = (input, field);
                if !self.typed.contains(&at) {
                    self.typed.push(at);
                }
            }
            Change::Drive { input, field } => self.typed.retain(|t| (&t.0, &t.1) != (&input, &field)),
            Change::World { input, world } => {
                self.worlds.retain(|w| w.0 != input);
                self.worlds.push((input, world));
            }
            Change::Setting { world, setting, value } => {
                self.settings.retain(|s| (&s.0, &s.1) != (&world, &setting));
                self.settings.extend(value.map(|v| (world, setting, v)));
            }
            Change::Goes { output, to } => {
                self.sinks.retain(|s| s.0 != output);
                self.sinks.push((output, to));
            }
            Change::Look { output, look } => {
                self.looks.retain(|l| l.0 != output);
                self.looks.extend(look.map(|l| (output, l)));
            }
            Change::Max { output, field, max } => {
                self.maxima.retain(|m| (&m.0, &m.1) != (&output, &field));
                self.maxima.extend(max.map(|m| (output, field, m)));
            }
            Change::Write { output, on } => {
                self.write.retain(|o| *o != output);
                if on {
                    self.write.push(output);
                }
            }
            Change::Process(p) => self.process = p,
            Change::Option { name, value } => {
                let value = value.or(Options::default().get(&name));
                if let Some(Ok(o)) = value.map(|v| self.options.with(&name, v)) {
                    self.options = o;
                }
            }
            Change::Check(on) => self.check = on,
            Change::Reference(path) => self.reference = path,
        }
    }

    /// The changes that make it of the default, in their text form; what is written every frame
    /// is not among them.
    pub fn lines(&self) -> Vec<String> {
        let mut out: Vec<String> = self.typed.iter().map(|(i, f)| format!("lock {i} {f}")).collect();
        out.extend(self.worlds.iter().map(|(i, w)| format!("world {i} {w}")));
        out.extend(self.settings.iter().map(|(w, s, v)| format!("setting {w} {s} {v}")));
        out.extend(self.sinks.iter().map(|(o, to)| format!("goes {} {}", command::word(o), sink(to))));
        out.extend(self.looks.iter().map(|(o, l)| format!("show-as {} {l}", command::word(o))));
        out.extend(self.maxima.iter().map(|(o, f, m)| format!("max {} {f} {m}", command::word(o))));
        if self.process {
            out.push("isolate process".into());
        }
        for k in Options::KNOBS.iter().map(|o| &o.knob) {
            let v = self.options.get(k.name).expect("an option");
            if v != k.default {
                out.push(format!("option {} {v}", k.name));
            }
        }
        if !self.check {
            out.push("check off".into());
        }
        out.extend(self.reference.iter().map(|r| format!("reference {r}")));
        out
    }

    /// What was said of `from` is said of `to` (the renaming may be undone).
    pub fn renamed(&mut self, from: &Item, to: &Item) {
        match (from, to) {
            (Item::Input(a), Item::Input(b)) => {
                let typed: Vec<_> = self.typed.iter().filter(|t| t.0 == *a).map(|t| (b.clone(), t.1.clone())).collect();
                let worlds: Vec<_> = self.worlds.iter().filter(|w| w.0 == *a).map(|w| (b.clone(), w.1.clone())).collect();
                self.typed.retain(|t| t.0 != *b);
                self.worlds.retain(|w| w.0 != *b);
                self.typed.extend(typed);
                self.worlds.extend(worlds);
            }
            (Item::Output(a), Item::Output(b)) => {
                let sinks: Vec<_> = self.sinks.iter().filter(|s| s.0 == *a).map(|s| (b.clone(), s.1.clone())).collect();
                self.sinks.retain(|s| s.0 != *b);
                self.sinks.extend(sinks);
                let looks: Vec<_> = self.looks.iter().filter(|l| l.0 == *a).map(|l| (b.clone(), l.1.clone())).collect();
                let maxima: Vec<_> = self.maxima.iter().filter(|m| m.0 == *a).map(|m| (b.clone(), m.1.clone(), m.2)).collect();
                self.looks.retain(|l| l.0 != *b);
                self.maxima.retain(|m| m.0 != *b);
                self.looks.extend(looks);
                self.maxima.extend(maxima);
                if self.write.contains(a) && !self.write.contains(b) {
                    self.write.push(b.clone());
                }
            }
            _ => {}
        }
    }

    /// Whether running its graph otherwise than `other` says takes another program: its worlds
    /// start from a state of nothing.
    pub fn anew(&self, other: &Around) -> bool {
        (self.process, &self.options, &self.worlds, &self.settings) != (other.process, &other.options, &other.worlds, &other.settings)
    }

    /// Who sets `field` of input `i`.
    pub fn by(&self, library: &Described, i: &InputSpec, field: &str) -> By {
        match library.driver(&i.ty, field) {
            Some(by) if !self.typed.iter().any(|t| t.0 == i.name && t.1 == field) => by,
            _ => By::Typed,
        }
    }

    /// The world feeding input `i`: the one chosen, else the one feeding its type; none where
    /// several could and none is chosen (there is no default world).
    pub fn world<'a>(&self, library: &'a Described, i: &InputSpec) -> Option<&'a WorldAbout> {
        let feeding = library.feeding(&i.ty);
        let named = self.worlds.iter().find(|w| w.0 == i.name);
        let chosen = feeding.iter().find(|w| named.is_some_and(|n| n.1 == w.name));
        chosen.copied().or_else(|| (feeding.len() == 1).then(|| feeding[0]))
    }

    /// Where `output` goes: to the view, where nothing is said.
    pub fn goes(&self, output: &str) -> Sink {
        self.sinks.iter().find(|s| s.0 == output).map_or(Sink::Window, |s| s.1.clone())
    }

    /// How `output` is shown, where that is chosen.
    pub fn look(&self, output: &str) -> Option<&Look> {
        self.looks.iter().find(|l| l.0 == output).map(|l| &l.1)
    }

    /// The largest value typed of the ramp of `output`'s field `field`.
    pub fn max(&self, output: &str, field: &str) -> Option<f64> {
        self.maxima.iter().find(|m| m.0 == output && m.1 == field).map(|m| m.2)
    }

    /// The file `output` goes to.
    pub fn file(&self, output: &str) -> Option<&Sink> {
        self.sinks.iter().find(|s| s.0 == output && matches!(s.1, Sink::File(_))).map(|s| &s.1)
    }

    /// The reference graph's file.
    pub fn reference(&self) -> &str {
        self.reference.as_deref().unwrap_or(pipeline::REFERENCE)
    }

    /// Where it is.
    pub fn reference_at(&self) -> String {
        self.reference.clone().unwrap_or_else(|| pipeline::shipped(pipeline::REFERENCE).to_string_lossy().into_owned())
    }
}

/// What a line of the boundary is drawn from, beside the graph and the library.
#[derive(Clone, Copy)]
pub struct Outside<'a> {
    pub around: &'a Around,
    pub pose: Option<&'a Pose>,
    pub size: Option<[u32; 2]>,
    /// Whether the worlds' values are held.
    pub held: bool,
    /// The running program's outputs' features.
    pub features: &'a [Supported],
    /// What was written last, per output.
    pub written: &'a [(String, String)],
    pub checked: Option<&'a Checked>,
}

impl<'a> Outside<'a> {
    /// Of a graph that does not run.
    pub fn of(around: &'a Around) -> Outside<'a> {
        Outside { around, pose: None, size: None, held: false, features: &[], written: &[], checked: None }
    }

    pub fn with(self, status: Option<&'a Status>) -> Outside<'a> {
        Outside { features: status.map_or(&[], |s| &s.features), ..self }
    }

    /// The value `by` gives field `f` of input `i` now.
    pub fn value(&self, library: &Described, i: &InputSpec, f: &FieldAbout, by: By) -> f64 {
        let of = |fields: Vec<(String, f64)>| fields.into_iter().find(|g| g.0 == f.name).map(|g| g.1);
        let driven = match by {
            By::Typed => None,
            By::Flown => self.pose.map(Pose::look).and_then(|(eye, target)| of(library.viewpoint(&i.ty)?.set(eye, target))),
            By::View => self.size.and_then(|s| of(library.dimensions(&i.ty)?.set(s))),
        };
        // As its field holds it: a float of fewer digits.
        driven.map_or(f.value, |v| if v.fract() == 0.0 { v } else { (v as f32).to_string().parse().unwrap_or(v) })
    }

    /// The value field `field` of input `i` has now.
    pub fn now(&self, library: &Described, i: &InputSpec, field: &str) -> Option<f64> {
        let f = library.fields(i).into_iter().find(|f| f.name == field)?;
        Some(self.value(library, i, &f, self.around.by(library, i, field)))
    }
}

/// What a row sets.
#[derive(Clone, Debug, PartialEq)]
pub enum Sets {
    Field { input: String, field: String, driven: bool },
    Setting { world: &'static str, setting: &'static str },
    Hold,
    Write(String),
    Feature { output: String, feature: String },
    Process,
    Option(&'static str),
    Check,
}

/// A value listed.
#[derive(Clone, Debug)]
pub struct Row {
    /// Who sets it, and what a click on that does.
    pub by: Option<By>,
    pub other: Option<Command>,
    pub name: String,
    pub value: f64,
    pub default: Option<f64>,
    pub doc: String,
    pub modes: &'static [Mode],
    pub sets: Sets,
    /// The reasons naming it.
    pub refused: Vec<String>,
}

/// A line of an input node, an output node or the graph's own page.
#[derive(Clone, Debug)]
pub enum Line {
    Row(Row),
    Said(String),
    /// What is chosen, in a picker.
    Pick { text: String, choice: Choice },
    /// Something done at a click.
    Act { text: String, doc: String, does: Command },
}

const OFF_ON: &[Mode] = &[Mode { value: 0.0, name: "off" }, Mode { value: 1.0, name: "on" }];
const ISOLATION: &[Mode] = &[Mode { value: 0.0, name: "thread" }, Mode { value: 1.0, name: "process" }];

fn change(c: Change) -> Command {
    Command::Around(Which::Shown, c)
}

/// The run of the graph shown measures the time of each function its frames run, or no longer
/// does (the option `time_functions`, back to its default): what the canvas's heat map shows.
pub fn timed(on: bool) -> Command {
    change(Change::Option { name: "time_functions".into(), value: on.then_some(1.0) })
}

impl Row {
    fn of(sets: Sets, name: &str, value: f64, default: f64, doc: &str) -> Row {
        Row { by: None, other: None, name: name.into(), value, default: Some(default), doc: doc.into(), modes: &[], sets, refused: vec![] }
    }

    fn tick(sets: Sets, name: &str, on: bool, default: bool, doc: &str) -> Row {
        Row { modes: OFF_ON, ..Row::of(sets, name, on as u8 as f64, default as u8 as f64, doc) }
    }

    /// What setting it to `value` does (`None`: back to its default).
    pub fn set(&self, value: Option<f64>) -> Command {
        let or_default = value.or(self.default).unwrap_or(0.0);
        let on = or_default == 1.0;
        match self.sets.clone() {
            Sets::Field { input, field, driven: true } => change(Change::Lock { input, field, value: Some(or_default) }),
            Sets::Field { input, field, .. } => Command::Edit(Which::Shown, Edit::SetField { name: input, field, value }),
            Sets::Setting { world, setting } => change(Change::Setting { world: world.into(), setting: setting.into(), value }),
            Sets::Hold => Command::Hold(on),
            Sets::Write(output) => change(Change::Write { output, on }),
            Sets::Feature { output, feature } => Command::Edit(Which::Shown, Edit::SetOutputKnob { name: output, knob: feature, value }),
            Sets::Process => change(Change::Process(on)),
            Sets::Option(name) => change(Change::Option { name: name.into(), value }),
            Sets::Check => change(Change::Check(on)),
        }
    }
}

/// Whether `graph` reads its input `name`: its program has no other.
pub fn is_read(graph: &Graph, name: &str) -> bool {
    graph.edges.iter().any(|e| e.from.node == name) || graph.outputs.iter().any(|(_, e)| e.node == name)
}

/// The lines of input node `i`.
pub fn input(graph: &Graph, library: &Described, o: &Outside, i: &InputSpec) -> Vec<Line> {
    let mut out = vec![];
    if !is_read(graph, &i.name) {
        out.push(Line::Said("not read: dropped when compiled".into()));
    }
    if let Some(world) = o.around.world(library, i) {
        out.push(Line::Pick { text: format!("world: {}", world.name), choice: Choice::World { input: i.name.clone() } });
        let same: Vec<_> = graph.inputs.iter().filter(|j| o.around.world(library, j).is_some_and(|w| w.name == world.name)).collect();
        let first = same.iter().find(|j| is_read(graph, &j.name)).or(same.first());
        if first.is_some_and(|f| f.name != i.name) {
            out.push(Line::Said("fed by the same world".into()));
            return out;
        }
        for &(name, default, doc) in world.settings {
            let set = o.around.settings.iter().find(|s| s.0 == world.name && s.1 == name);
            let sets = Sets::Setting { world: world.name, setting: name };
            out.push(Line::Row(Row::of(sets, name, set.map_or(default, |s| s.2), default, doc)));
        }
        out.push(Line::Row(Row::tick(Sets::Hold, "paused", o.held, false, "the worlds' values are held as they are (P in the view)")));
        return out;
    }
    if !library.feeding(&i.ty).is_empty() {
        // Several worlds could feed it and none is chosen: there is no default world.
        out.push(Line::Pick { text: "world: none chosen".into(), choice: Choice::World { input: i.name.clone() } });
        out.push(Line::Said("several worlds could feed it: choose one".into()));
        return out;
    }
    let fields = library.fields(i);
    if fields.is_empty() {
        out.push(Line::Said("empty value".into()));
    }
    for f in fields {
        let by = o.around.by(library, i, &f.name);
        let at = || (i.name.clone(), f.name.clone());
        let other = match (by, library.driver(&i.ty, &f.name)) {
            (By::Typed, Some(_)) => Some(Change::Drive { input: at().0, field: at().1 }),
            (By::Typed, None) => None,
            _ => Some(Change::Lock { input: at().0, field: at().1, value: None }),
        };
        out.push(Line::Row(Row {
            by: Some(by),
            other: other.map(change),
            name: f.name.clone(),
            value: o.value(library, i, &f, by),
            default: f.default,
            doc: String::new(),
            modes: &[],
            sets: Sets::Field { input: at().0, field: at().1, driven: by != By::Typed },
            refused: vec![],
        }));
    }
    out
}

/// The lines of output node `name`.
pub fn output(graph: &Graph, library: &Described, o: &Outside, name: &str) -> Vec<Line> {
    if !graph.outputs.iter().any(|g| g.0 == name) {
        return vec![];
    }
    let to = o.around.goes(name);
    let mut out = vec![Line::Pick { text: format!("to {}", sink(&to)), choice: Choice::Goes { output: name.into() } }];
    if let Sink::File(_) = to {
        let on = o.around.write.iter().any(|w| w == name);
        out.push(Line::Row(Row::tick(Sets::Write(name.into()), "write", on, false, "the file is written every frame")));
        let does = Command::WriteOne(Which::Shown, name.into());
        out.push(Line::Act { text: "write one".into(), doc: "writes the frame shown".into(), does });
        let wrote = o.written.iter().find(|w| w.0 == name);
        out.push(Line::Said(wrote.map_or("nothing written yet".into(), |w| w.1.clone())));
    }
    let set = graph.output_knob_list(name);
    let supported = o.features.iter().find(|s| s.output == name);
    let knows = |feature: &str| supported.is_some_and(|s| s.supported.contains(&feature));
    let row = |feature: &str| {
        let doc = library.features.get(feature).map_or("", |f| f.doc);
        // A feature an input node requests (the view's knob, 0 where unsaid) is set there.
        if let Some(i) = graph.inputs.iter().find(|i| library.stated(&i.ty).contains(&feature)) {
            let value = i.fields.iter().rev().find(|f| f.0 == feature).map_or(0.0, |f| f.1);
            let sets = Sets::Field { input: i.name.clone(), field: feature.into(), driven: false };
            return Row { modes: OFF_ON, ..Row::of(sets, feature, value, 0.0, doc) };
        }
        let value = set.iter().rev().find(|k| k.0 == feature).map(|k| k.1);
        let sets = Sets::Feature { output: name.into(), feature: feature.into() };
        Row { modes: if value.is_none_or(|v| v == 0.0 || v == 1.0) { OFF_ON } else { &[] }, ..Row::of(sets, feature, value.unwrap_or(1.0), 1.0, doc) }
    };
    for feature in supported.map_or(&[][..], |s| &s.supported) {
        out.push(Line::Row(row(feature)));
    }
    for (knob, _) in set.iter().filter(|k| !knows(&k.0)) {
        out.push(Line::Row(Row { default: None, ..row(knob) }));
    }
    if let Some(s) = supported {
        if !s.left_out.is_empty() {
            out.push(Line::Said(format!("left out: {}", s.left_out.join(", "))));
        }
        let unset = s.unsupported.iter().filter(|f| !set.iter().any(|k| k.0 == **f));
        out.extend(unset.map(|f| Line::Said(format!("{f}: not supported here"))));
    }
    out
}

/// Who sets what of an input or output node whose `lines` are folded away, in one line.
pub fn summary(lines: &[Line]) -> String {
    let mut out: Vec<String> = vec![];
    let row = |l: &Line| if let Line::Row(r) = l { Some(r.clone()) } else { None };
    let rows: Vec<Row> = lines.iter().filter_map(row).collect();
    let mut world = false;
    for l in lines {
        match l {
            // The world says it.
            Line::Said(_) if world => {}
            Line::Said(t) if !matches!(t.split_once(": "), Some((_, "not supported here"))) => out.push(t.clone()),
            Line::Pick { text, choice } => {
                world |= matches!(choice, Choice::World { .. });
                out.push(text.clone());
            }
            _ => {}
        }
    }
    for (by, says) in [(By::Flown, "flown"), (By::View, "follows the view")] {
        if rows.iter().any(|r| r.by == Some(by)) {
            out.push(says.into());
        }
    }
    let typed = rows.iter().filter(|r| r.by == Some(By::Typed)).count();
    if typed > 0 {
        out.push(format!("{typed} typed"));
    }
    for r in rows.iter().filter(|r| r.by.is_none() && r.default != Some(r.value)) {
        out.push(match r.modes.iter().find(|m| m.value == r.value) {
            Some(m) => format!("{} {}", r.name, m.name),
            None => format!("{} {}", r.name, r.value),
        });
    }
    out.join(" · ")
}

/// The rows of how a graph is run; those of how it is checked.
pub fn page(o: &Outside) -> (Vec<Line>, Vec<Line>) {
    let a = o.around;
    let isolation = Row {
        modes: ISOLATION,
        ..Row::of(Sets::Process, "isolation", a.process as u8 as f64, 0.0, "run on a thread of its own, or in a worker process, whose crash of any kind leaves the editor running")
    };
    let mut run = vec![Line::Row(isolation)];
    for o in Options::KNOBS {
        let k = &o.knob;
        let value = a.options.get(k.name).expect("an option");
        run.push(Line::Row(Row { modes: k.modes, ..Row::of(Sets::Option(k.name), o.words, value, k.default, k.doc) }));
    }
    let mut check = vec![
        Line::Row(Row::tick(Sets::Check, "check", a.check, true, "the first frame after each compile is checked against the reference renderer")),
        Line::Pick { text: format!("reference: {}", a.reference()), choice: Choice::Reference },
        Line::Act { text: "check now".into(), doc: "checks the frame shown (C in the view)".into(), does: Command::CheckNow(Which::Shown) },
    ];
    check.extend(o.checked.map(|c| Line::Said(c.to_string())));
    if let Some(Checked::Done { cases, .. }) = o.checked {
        check.extend(cases.iter().map(|c| Line::Said(format!("corner case {c}"))));
    }
    (run, check)
}

/// Takes the reasons naming a row to it; the others.
pub fn place(lines: &mut [Line], reasons: Vec<String>) -> Vec<String> {
    let mut rest = reasons;
    for l in lines {
        if let Line::Row(row) = l {
            let mine = format!("`{}`", row.name);
            let (of_it, others): (Vec<_>, Vec<_>) = rest.into_iter().partition(|r| r.contains(&mine));
            (row.refused, rest) = (of_it, others);
        }
    }
    rest
}

/// The worlds that feed an input of `graph`, in the library's order, each with the inputs of
/// `graph` it feeds.
pub fn feeders<'a>(graph: &Graph, library: &'a Described) -> Vec<(&'a WorldAbout, Vec<String>)> {
    let fed = |w: &WorldAbout| graph.inputs.iter().filter(|i| library.feeding(&i.ty).iter().any(|f| f.name == w.name)).map(|i| i.name.clone()).collect::<Vec<_>>();
    library.worlds.iter().map(|w| (w, fed(w))).filter(|(_, inputs)| !inputs.is_empty()).collect()
}

/// Per input of `graph` some world feeds, its name and the worlds feeding it: the sources an
/// input can be fed from, whatever the input is (the world, its lighting, its materials).
pub fn sources<'a>(graph: &Graph, library: &'a Described) -> Vec<(String, Vec<&'a WorldAbout>)> {
    let fed = graph.inputs.iter().map(|i| (i.name.clone(), library.feeding(&i.ty)));
    fed.filter(|(_, worlds)| !worlds.is_empty()).collect()
}

/// The changes that make `world` feed every input of `graph` it can; refused if it feeds none.
pub fn everywhere(graph: &Graph, library: &Described, world: &str) -> Result<Vec<Change>, String> {
    let all = feeders(graph, library);
    let Some((_, inputs)) = all.iter().find(|(w, _)| w.name == world) else {
        let these = all.iter().map(|(w, _)| w.name).collect::<Vec<_>>().join(", ");
        return Err(format!("no world `{world}` feeds an input of this graph (these do: {these})"));
    };
    Ok(inputs.iter().map(|i| Change::World { input: i.clone(), world: world.into() }).collect())
}

/// The feeder of the worlds `around` says for the inputs `graph` reads.
fn feeder(graph: &Graph, around: &Around) -> Result<Feeder, String> {
    let inputs: Vec<_> = mr_parts::inputs_of(graph).into_iter().filter(|i| is_read(graph, &i.0)).collect();
    let mut feeder = Feeder::choosing(&inputs, &around.worlds)?;
    for (world, setting, value) in &around.settings {
        let Some((input, _)) = inputs.iter().find(|i| feeder.world(&i.0) == Some(world)) else { continue };
        feeder.set(input, setting, *value)?;
    }
    Ok(feeder)
}

/// The feeds of one program's input nodes.
pub struct Boundary {
    given: Given,
    steered: Vec<(String, Viewpoint)>,
    sizes: Vec<(String, Dimensions)>,
    feeder: Feeder,
    /// The fields typed though something drives them.
    typed: Vec<(String, String)>,
    /// How many values the worlds gave.
    fed: u64,
    /// The number of the frame last given values (the first 1).
    frames: u32,
}

/// The values of a frame's inputs.
#[derive(Clone, Default)]
pub struct Values {
    /// Those steered and sized.
    pub driven: Vec<InputValue>,
    /// Those of the worlds (none: as they were).
    pub worlds: Vec<InputValue>,
}

impl Boundary {
    /// Of the input nodes of `graph`; why its inputs cannot be given values, if they cannot
    /// (its compilation then gives the reasons too).
    pub fn of(graph: &Graph, lib: &Library, around: &Around) -> Result<Boundary, String> {
        let feeder = feeder(graph, around)?;
        let graph = Graph { inputs: graph.inputs.iter().filter(|i| is_read(graph, &i.name)).cloned().collect(), ..Graph::default() };
        Ok(Boundary {
            given: Given::of(&graph, lib)?,
            steered: flown::steered(&graph, lib),
            sizes: mr_parts::dimensioned(&mr_parts::inputs_of(&graph)),
            feeder,
            typed: around.typed.clone(),
            fed: 0,
            frames: 0,
        })
    }

    /// Fields are typed, or driven, as `around` says from now on.
    pub fn follow(&mut self, around: &Around) {
        self.typed.clone_from(&around.typed);
    }

    /// The values of its next frame: steered by `pose`, of `size`, and the worlds' next values
    /// (held as they are while `held`, once the first were given).
    pub fn values(&mut self, pose: Option<&Pose>, size: Option<[u32; 2]>, held: bool) -> Result<Values, String> {
        let mut fields = vec![];
        if let Some((eye, target)) = pose.map(Pose::look) {
            fields.extend(self.steered.iter().map(|(name, v)| (name.clone(), v.set(eye, target))));
        }
        if let Some(size) = size {
            fields.extend(self.sizes.iter().map(|(name, d)| (name.clone(), d.set(size))));
        }
        self.frames = self.frames.wrapping_add(1);
        fields.extend(self.given.numbered(self.frames));
        for (name, set) in &mut fields {
            set.retain(|f| !self.typed.iter().any(|t| t.0 == *name && t.1 == f.0));
        }
        // An input none of whose fields is driven keeps its value in the graph, given all the
        // same: it may have been driven before.
        let driven = self.given.words(fields)?;
        let mut worlds = vec![];
        if !held || self.fed == 0 {
            worlds = self.feeder.values();
            self.fed += 1;
        }
        Ok(Values { driven, worlds })
    }

    /// The worlds' first values again (the whole world) for the fed inputs of `inputs`, whose
    /// readers' state started over ([`mr_core::Program::restarted`]); given even while held.
    pub fn refed(&mut self, inputs: &[String]) -> Vec<InputValue> {
        self.feeder.refed(inputs)
    }

    /// How many values the worlds gave.
    pub fn fed(&self) -> u64 {
        self.fed
    }
}

/// The pose `graph` states: of its first input node a viewpoint steers.
pub fn pose(graph: &Graph, lib: &Library) -> Option<Pose> {
    let (name, steer) = flown::steered(graph, lib).into_iter().next()?;
    Pose::of(graph, lib, &name, &steer).ok()
}

/// How a frame compared with the reference renderer's.
#[derive(Clone, Debug, PartialEq)]
pub enum Checked {
    /// Being compared.
    Asked,
    /// Per output how many elements are equal, of how many, and the kinds of the others; what
    /// was done for each corner case the graph's nodes state; the whole in words.
    Done { outputs: Vec<(String, usize, usize)>, kinds: Vec<(String, Vec<mr_core::check::Kind>)>, cases: Vec<String>, said: String },
    /// Why it was not.
    Not(String),
}

/// The share of elements equal to the reference's: 100 % only where all are; none compared is
/// no score.
pub fn percent(equal: usize, total: usize) -> String {
    if total == 0 {
        return "no score (none compared)".into();
    }
    if equal == total {
        return "100 %".into();
    }
    let share = (equal as f64 / total as f64 * 1e4).floor() / 100.0;
    format!("{share:.2} %")
}

impl std::fmt::Display for Checked {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Checked::Asked => write!(f, "being checked…"),
            Checked::Done { outputs, .. } => {
                let each: Vec<String> = outputs.iter().map(|(o, equal, total)| format!("{o} {}", percent(*equal, *total))).collect();
                write!(f, "as the reference: {}", each.join(", "))
            }
            Checked::Not(why) if why.starts_with("not checked") => write!(f, "{why}"),
            Checked::Not(why) => write!(f, "not checked: {why}"),
        }
    }
}

/// A frame to be checked: of which graph, what it gave, and what it was given.
pub struct ToCheck {
    pub graph: Graph,
    /// The corner-case modes its nodes state, as compiled.
    pub stated: Vec<mr_core::check::Stated>,
    pub around: Arc<Around>,
    pub outputs: Arc<Vec<Output>>,
    pub driven: Vec<InputValue>,
    /// How many values the worlds had given.
    pub fed: u64,
}

/// Compares a frame with the reference renderer's, given the same: the worlds' values one by one
/// in frames of its own, as small as can be (a value that is the last again in none), then the
/// frame. `None`: told to stop.
pub fn check(of: &ToCheck, stop: &AtomicBool) -> Option<Checked> {
    let checked = || -> Result<Option<Checked>, String> {
        let path = of.around.reference_at();
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
        let reference = Graph::parse_in(&text, &mr_parts::library()).map_err(|e| format!("{path}: {e}"))?;
        let mut check = Check::beside(&of.graph, &of.stated, &reference)?;
        let mut before = Boundary::of(&of.graph, &mr_parts::library(), &Around { typed: vec![], ..(*of.around).clone() })?;
        let mut last = vec![];
        for n in 1..=of.fed {
            if stop.load(Ordering::Relaxed) {
                return Ok(None);
            }
            let Values { driven, worlds: next } = before.values(None, Some([1, 1]), false)?;
            if n < of.fed && next != last {
                check.feed(driven.into_iter().chain(next.clone()).collect()).map_err(|f| format!("the reference failed: {f}"))?;
            }
            last = next;
        }
        // An edge observed is looked at, not compared: the reference has no such output.
        let outputs: Vec<Output> = of.outputs.iter().filter(|o| of.graph.outputs.iter().any(|g| g.0 == o.name)).cloned().collect();
        check.compare(of.driven.iter().chain(&last).cloned().collect(), &outputs)?;
        if let Some(f) = &check.failed {
            return Err(format!("the reference failed: {f}"));
        }
        let outputs = check.compared.iter().map(|c| (c.output.clone(), c.equal, c.total)).collect();
        let kinds = check.compared.iter().map(|c| (c.output.clone(), c.kinds.clone())).collect();
        Ok(Some(Checked::Done { outputs, kinds, cases: check.cases.lines(), said: format!("checked against {path}: {}", check.said()) }))
    };
    checked().unwrap_or_else(|why| Some(Checked::Not(why)))
}

/// Where an output may be written, where nothing else is said.
pub fn file_of(output: &str, shown: bool) -> PathBuf {
    format!("{output}.{}", if shown { "ppm" } else { "words" }).into()
}
