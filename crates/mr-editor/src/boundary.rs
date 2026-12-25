//! The boundary of a structure: what feeds each input node, where each output goes, how the
//! structure is run. What drives a field, what feeds a type and which features there are is found
//! by type among what the library and the worlds declare.
//!
//! [`Around`] is what the program around a structure sets beside what its file holds, [`Change`] a
//! change of it. [`input`], [`output`] and [`page`] are it as lines, drawn alike on the canvas
//! and in the inspector. [`Boundary`] gives a running program its inputs' values.
use std::path::PathBuf;

use mr_core::of_system::OF_SYSTEM;
use mr_core::{BuiltStructure, InputValue, KnobDecl, Library, Options, Status, features::Supported, structure::InputSpec};
use mr_parts::{
    Asked, Dimensions, Feeder, Viewpoint,
    flown::{self, Given, Pose},
    sink::Sink,
};

use crate::{
    choose::Choice,
    command::{self, Command, Which, given, number, on_off},
    describe::{Described, FieldAbout, WorldAbout, feature},
    doc::{EdgeId, Item},
    docks::Place,
    gesture,
    switched::Laid,
    values::Look,
};

/// What sets a field of an input node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    /// The value typed, the editor's ([`Around::fields`]).
    Typed,
    /// The viewpoint flown.
    Flown,
    /// The size of the tile the structure's frames are shown in.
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
            By::Typed => "the value typed, kept with the program by the editor",
            By::Flown => "flown: follows the camera flown in the view",
            By::View => "follows the view: the size of the tile the frames are shown in",
        }
    }
}

/// What the program around a structure sets, beside what its file holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Around {
    /// The fields typed though something drives them: input, field.
    pub typed: Vec<(String, String)>,
    /// The values of input nodes' fields (and knobs) set here over what the program says:
    /// input, field, value. Set live, as a node's knob is; never written into its source.
    pub fields: Vec<(String, String, f64)>,
    /// The edges observed otherwise than the program says: the edge, the name it is seen
    /// under (`None`: not observed).
    pub observed: Vec<(EdgeId, Option<String>)>,
    /// The world chosen: it feeds every input of the structure it can.
    pub world: Option<String>,
    /// The worlds' settings: world, setting, value.
    pub settings: Vec<(String, String, f64)>,
    /// Where outputs go, where that is said: an output is in it once per place it goes to.
    pub sinks: Vec<(String, Sink)>,
    /// How values are shown in the view, where that is chosen: output, how.
    pub looks: Vec<(String, Look)>,
    /// The largest values typed of fields' ramps: output, field, value.
    pub maxima: Vec<(String, String, f64)>,
    /// The values taken out of the View, each in a pane of its own: output, where the pane is.
    pub panes: Vec<(String, Place)>,
    /// The outputs whose file is written every frame.
    pub write: Vec<String>,
    pub options: Options,
}

/// A change of [`Around`].
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    /// A field is the value typed (`None`: the one it has).
    Lock { input: String, field: String, value: Option<f64> },
    /// A field is what drives it.
    Drive { input: String, field: String },
    /// A field (or knob) of an input node is `value` (`None`: what its program says).
    Field { input: String, field: String, value: Option<f64> },
    /// An edge is observed under `name` (`None`: not observed).
    Observe { edge: EdgeId, name: Option<String> },
    /// The one world: it feeds every input of the structure it can.
    World(String),
    /// `None`: its default.
    Setting { world: String, setting: String, value: Option<f64> },
    /// An output goes there and nowhere else.
    Goes { output: String, to: Sink },
    /// An output goes there beside where it goes, or no longer (the last place taken out: nowhere).
    Also { output: String, to: Sink, on: bool },
    /// How an output or observed edge is shown (`None`: as its type is by itself).
    Look { output: String, look: Option<Look> },
    /// The largest value of a field's ramp (`None`: found from each frame).
    Max { output: String, field: String, max: Option<f64> },
    /// An output or observed edge is shown in a pane of its own there (`None`: among the tiles
    /// of the View).
    Pane { output: String, place: Option<Place> },
    Write { output: String, on: bool },
    /// `None`: its default.
    Option { name: String, value: Option<f64> },
}

/// Where an output goes, in the editor's words.
pub fn sink(to: &Sink) -> String {
    match to {
        Sink::Window => "view".into(),
        Sink::File(p) => format!("file {}", p.display()),
        Sink::Nowhere => "nowhere".into(),
    }
}

/// Where an output goes, every place, in the editor's words.
pub fn sinks(to: &[Sink]) -> String {
    to.iter().map(sink).collect::<Vec<_>>().join(" and ")
}

/// The first word of each place an output goes in a script with what it is.
pub(crate) const SINKS: [(&str, &str); 3] = [
    ("view", "shown in a tile of the view"),
    ("nowhere", "made, neither shown nor written"),
    ("file", "file PATH: written to a file"),
];

/// Reads [`sink`].
pub(crate) fn parse_sink(text: &str) -> Result<Sink, String> {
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
            ["input-field", input, field, v] => Change::Field { input: s(input), field: s(field), value: number(v)? },
            ["observe", a, b, n] => Change::Observe { edge: command::edge(a, b)?, name: command::name(n) },
            ["world", world] => Change::World(s(world)),
            ["setting", world, setting, v] => Change::Setting { world: s(world), setting: s(setting), value: number(v)? },
            [how @ ("goes" | "goes-also" | "goes-not"), output, _, ..] => {
                let (output, to) = (o(output), parse_sink(rest.split_once(char::is_whitespace).map_or("", |r| r.1))?);
                match *how {
                    "goes" => Change::Goes { output, to },
                    also => Change::Also { output, to, on: also == "goes-also" },
                }
            }
            ["show-as", output, "-"] => Change::Look { output: o(output), look: None },
            ["show-as", output, w @ ..] => Change::Look { output: o(output), look: Some(Look::parse(w)?) },
            ["max", output, field, v] => Change::Max { output: o(output), field: s(field), max: number(v)? },
            ["view-pane", output, "-"] => Change::Pane { output: o(output), place: None },
            ["view-pane", output, to] => {
                let all = || Place::ALL.map(Place::name).join(", ");
                Change::Pane { output: o(output), place: Some(Place::named(to).ok_or_else(|| format!("`{to}` is none of {}, -", all()))?) }
            }
            ["write", output, w] => Change::Write { output: s(output), on: on_off(w)? },
            ["option", name, v] => Change::Option { name: s(name), value: number(v)? },
            _ => return Ok(None),
        }))
    }

    /// Why it cannot be made on `graph`, if it cannot; `observed`: what its program says it
    /// observes ([`Status::observed`]).
    pub fn refused(&self, graph: &BuiltStructure, library: &Described, observed: &[(String, String)]) -> Result<(), String> {
        let input = |name: &str| graph.inputs.iter().find(|i| i.name == name).ok_or(format!("no input node `{name}`"));
        let output = |name: &str| graph.outputs.iter().find(|o| o.0 == name).ok_or(format!("no output node `{name}`"));
        let value = |name: &str| {
            let named = gesture::names_values(graph, name) || observed.iter().any(|o| o.0 == name);
            named.then_some(()).ok_or(format!("no output node or observed edge `{name}`"))
        };
        let names = |all: Vec<&str>| all.join(", ");
        match self {
            Change::Lock { input: name, field, .. } | Change::Field { input: name, field, .. } => {
                let fields = library.fields(input(name)?);
                let all = || names(fields.iter().map(|f| f.name.as_str()).collect());
                fields.iter().find(|f| f.name == *field).map(drop).ok_or_else(|| format!("input node `{name}` has no field `{field}` (it has: {})", all()))
            }
            Change::Drive { input: name, field } => {
                let driver = library.driver(&input(name)?.ty, field);
                driver.map(drop).ok_or(format!("nothing drives field `{field}` of input node `{name}`"))
            }
            Change::World(world) => {
                let all = feeders(graph, library);
                let these = || names(all.iter().map(|(w, _)| w.name).collect());
                all.iter().find(|(w, _)| w.name == world).map(drop).ok_or_else(|| format!("no world `{world}` feeds an input of this program (these do: {})", these()))
            }
            Change::Setting { world, setting, .. } => {
                let all = || names(library.worlds.iter().map(|w| w.name).collect());
                let w = library.worlds.iter().find(|w| w.name == world).ok_or_else(|| format!("no world `{world}` (there are: {})", all()))?;
                let all = || names(w.settings.iter().map(|s| s.name).collect());
                w.settings.iter().find(|s| s.name == setting).map(drop).ok_or_else(|| format!("world `{world}` has no setting `{setting}` (it has: {})", all()))
            }
            Change::Observe { edge: id, name } => {
                let e = graph.edges.iter().find(|e| EdgeId::of(e) == *id).ok_or(format!("no edge {id}"))?;
                match name {
                    Some(n) if e.observe.as_ref() != Some(n) && gesture::names_values(graph, n) => Err(format!("`{n}` names a value already")),
                    _ => Ok(()),
                }
            }
            Change::Goes { output: name, .. } | Change::Also { output: name, .. } | Change::Look { output: name, .. } | Change::Pane { output: name, .. } => value(name),
            Change::Max { output: name, max, .. } => match max {
                Some(m) if !(m.is_finite() && *m > 0.0) => Err(format!("a ramp goes from 0 to a number above it: {m}")),
                _ => value(name),
            },
            Change::Write { output: name, .. } => output(name).map(drop),
            Change::Option { name, value } => match value {
                Some(v) => Options::default().with(name, *v).map(drop),
                None => Options::KNOBS.iter().find(|k| k.knob.name == name).map(drop).ok_or(format!("no option `{name}`")),
            },
        }
    }
}

impl Around {
    /// Makes `change`.
    pub fn take(&mut self, change: &Change) {
        match change.clone() {
            Change::Lock { input, field, value } => {
                let at = (input, field);
                if !self.typed.contains(&at) {
                    self.typed.push(at.clone());
                }
                if value.is_some() {
                    self.take(&Change::Field { input: at.0, field: at.1, value });
                }
            }
            Change::Field { input, field, value } => {
                self.fields.retain(|f| (&f.0, &f.1) != (&input, &field));
                self.fields.extend(value.map(|v| (input, field, v)));
            }
            Change::Observe { edge, name } => {
                self.observed.retain(|o| o.0 != edge);
                self.observed.push((edge, name));
            }
            // Driven again: the value typed is gone with it.
            Change::Drive { input, field } => {
                self.typed.retain(|t| (&t.0, &t.1) != (&input, &field));
                self.fields.retain(|f| (&f.0, &f.1) != (&input, &field));
            }
            Change::World(world) => self.world = Some(world),
            Change::Setting { world, setting, value } => {
                self.settings.retain(|s| (&s.0, &s.1) != (&world, &setting));
                self.settings.extend(value.map(|v| (world, setting, v)));
            }
            Change::Goes { output, to } => {
                self.sinks.retain(|s| s.0 != output);
                self.sinks.push((output, to));
            }
            Change::Also { output, to, on } => {
                // Nowhere is beside no other place.
                let mut all = self.goes(&output);
                all.retain(|s| *s != to && *s != Sink::Nowhere);
                if on && to == Sink::Nowhere {
                    all.clear();
                } else if on {
                    all.push(to);
                }
                if all.is_empty() {
                    all.push(Sink::Nowhere);
                }
                self.sinks.retain(|s| s.0 != output);
                self.sinks.extend(all.into_iter().map(|s| (output.clone(), s)));
            }
            Change::Look { output, look } => {
                self.looks.retain(|l| l.0 != output);
                self.looks.extend(look.map(|l| (output, l)));
            }
            Change::Max { output, field, max } => {
                self.maxima.retain(|m| (&m.0, &m.1) != (&output, &field));
                self.maxima.extend(max.map(|m| (output, field, m)));
            }
            Change::Pane { output, place } => {
                self.panes.retain(|p| p.0 != output);
                self.panes.extend(place.map(|p| (output, p)));
            }
            Change::Write { output, on } => {
                self.write.retain(|o| *o != output);
                if on {
                    self.write.push(output);
                }
            }
            Change::Option { name, value } => {
                let value = value.or(Options::default().get(&name));
                if let Some(Ok(o)) = value.map(|v| self.options.with(&name, v)) {
                    self.options = o;
                }
            }
        }
    }

    /// The changes that make it of the default, in their text form; what is written every frame
    /// is not among them.
    pub fn lines(&self) -> Vec<String> {
        let mut out: Vec<String> = self.typed.iter().map(|(i, f)| format!("lock {i} {f}")).collect();
        out.extend(self.fields.iter().map(|(i, f, v)| format!("input-field {i} {f} {v}")));
        out.extend(self.observed.iter().map(|(e, n)| format!("observe {} {} {}", e.from, e.to, n.as_deref().unwrap_or("-"))));
        out.extend(self.world.iter().map(|w| format!("world {w}")));
        out.extend(self.settings.iter().map(|(w, s, v)| format!("setting {w} {s} {v}")));
        out.extend(self.sinks.iter().enumerate().map(|(i, (o, to))| {
            let how = if self.sinks[..i].iter().any(|s| s.0 == *o) { "goes-also" } else { "goes" };
            format!("{how} {} {}", command::word(o), sink(to))
        }));
        out.extend(self.looks.iter().map(|(o, l)| format!("show-as {} {l}", command::word(o))));
        out.extend(self.maxima.iter().map(|(o, f, m)| format!("max {} {f} {m}", command::word(o))));
        out.extend(self.panes.iter().map(|(o, p)| format!("view-pane {} {}", command::word(o), p.name())));
        for k in Options::KNOBS.iter().map(|o| &o.knob) {
            let v = self.options.get(k.name).expect("an option");
            if v != k.default {
                out.push(format!("option {} {v}", k.name));
            }
        }
        out
    }

    /// What was said of `from` is said of `to` (the renaming may be undone).
    pub(crate) fn renamed(&mut self, from: &Item, to: &Item) {
        match (from, to) {
            (Item::Input(a), Item::Input(b)) => {
                let typed: Vec<_> = self.typed.iter().filter(|t| t.0 == *a).map(|t| (b.clone(), t.1.clone())).collect();
                self.typed.retain(|t| t.0 != *b);
                self.typed.extend(typed);
                let fields: Vec<_> = self.fields.iter().filter(|f| f.0 == *a).map(|f| (b.clone(), f.1.clone(), f.2)).collect();
                self.fields.retain(|f| f.0 != *b);
                self.fields.extend(fields);
                self.ends_renamed(a, b);
            }
            (Item::Node(a), Item::Node(b)) => self.ends_renamed(a, b),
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
                let panes: Vec<_> = self.panes.iter().filter(|p| p.0 == *a).map(|p| (b.clone(), p.1)).collect();
                self.panes.retain(|p| p.0 != *b);
                self.panes.extend(panes);
                if self.write.contains(a) && !self.write.contains(b) {
                    self.write.push(b.clone());
                }
            }
            _ => {}
        }
    }

    /// The edges observed here follow node `a` renamed `b`.
    fn ends_renamed(&mut self, a: &str, b: &str) {
        for (e, _) in &mut self.observed {
            for end in [&mut e.from, &mut e.to] {
                if end.node == a {
                    end.node = b.into();
                }
            }
        }
    }

    /// `graph` with the values and observing said here over what its program says: the structure
    /// shown and run.
    pub fn over(&self, graph: &mut BuiltStructure) {
        for (input, field, value) in &self.fields {
            if let Some(i) = graph.inputs.iter_mut().find(|i| i.name == *input) {
                i.fields.retain(|f| f.0 != *field);
                i.fields.push((field.clone(), *value));
            }
        }
        for (id, name) in &self.observed {
            if let Some(e) = graph.edges.iter_mut().find(|e| EdgeId::of(e) == *id) {
                e.observe.clone_from(name);
            }
        }
    }

    /// Whether running its structure otherwise than `other` says takes another program: its worlds
    /// start from a state of nothing.
    pub fn anew(&self, other: &Around) -> bool {
        (&self.options, &self.world, &self.settings) != (&other.options, &other.world, &other.settings)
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
        let chosen = feeding.iter().find(|w| self.world.as_deref() == Some(w.name));
        chosen.copied().or_else(|| (feeding.len() == 1).then(|| feeding[0]))
    }

    /// Every place `output` goes to: the view, where nothing is said.
    pub fn goes(&self, output: &str) -> Vec<Sink> {
        let said: Vec<Sink> = self.sinks.iter().filter(|s| s.0 == output).map(|s| s.1.clone()).collect();
        if said.is_empty() { vec![Sink::Window] } else { said }
    }

    /// Whether `output` goes to the view.
    pub fn viewed(&self, output: &str) -> bool {
        self.goes(output).contains(&Sink::Window)
    }

    /// How `output` is shown, where that is chosen.
    pub fn look(&self, output: &str) -> Option<&Look> {
        self.looks.iter().find(|l| l.0 == output).map(|l| &l.1)
    }

    /// Where the pane of its own `output` is shown in is, if it has one.
    pub fn apart(&self, output: &str) -> Option<Place> {
        self.panes.iter().find(|p| p.0 == output).map(|p| p.1)
    }

    /// The largest value typed of the ramp of `output`'s field `field`.
    pub fn max(&self, output: &str, field: &str) -> Option<f64> {
        self.maxima.iter().find(|m| m.0 == output && m.1 == field).map(|m| m.2)
    }

    /// The files `output` goes to.
    pub fn files(&self, output: &str) -> Vec<Sink> {
        self.goes(output).into_iter().filter(|s| matches!(s, Sink::File(_))).collect()
    }
}

/// What a line of the boundary is drawn from, beside the structure and the library.
#[derive(Clone, Copy)]
pub struct Outside<'a> {
    pub around: &'a Around,
    pub pose: Option<&'a Pose>,
    pub size: Option<[u32; 2]>,
    /// Whether the worlds' values are held.
    pub held: bool,
    /// The running program's outputs' features.
    pub features: &'a [Supported],
    /// What its views ask for as its worlds use it, where they say nothing; `None`: no world is
    /// known.
    pub asked: Option<&'a Asked>,
    /// What is laid over the structure in the one run.
    pub laid: Option<&'a Laid>,
    /// What was written last, per output.
    pub written: &'a [(String, String)],
}

impl<'a> Outside<'a> {
    /// Of a structure that does not run.
    pub fn of(around: &'a Around) -> Outside<'a> {
        Outside { around, pose: None, size: None, held: false, features: &[], asked: None, laid: None, written: &[] }
    }

    pub fn with(self, status: Option<&'a Status>) -> Outside<'a> {
        Outside { features: status.map_or(&[], |s| &s.features), ..self }
    }

    /// The fields of input node `i` ([`Described::fields`]), a feature it says nothing of asked for
    /// where a world fed uses it.
    pub fn fields(&self, library: &Described, i: &InputSpec) -> Vec<FieldAbout> {
        let mut fields = library.fields(i);
        let stated = library.stated(&i.ty);
        for f in fields.iter_mut().filter(|f| stated.contains(&f.name.as_str())) {
            let used = f64::from(u8::from(self.used(&f.name)));
            f.decl = f.decl.map(|d| KnobDecl { default: used, ..d });
            if !i.fields.iter().any(|g| g.0 == f.name) {
                f.value = used;
            }
        }
        fields
    }

    /// Whether a view saying nothing of `feature` asks for it.
    fn used(&self, feature: &str) -> bool {
        self.asked.is_some_and(|a| a.used(feature))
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
        let f = self.fields(library, i).into_iter().find(|f| f.name == field)?;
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
    Option(&'static str),
}

/// A value listed.
#[derive(Clone, Debug)]
pub struct Row {
    /// Who sets it, and what a click on that does.
    pub by: Option<By>,
    pub other: Option<Command>,
    pub name: String,
    pub value: f64,
    /// How it is declared, its default, doc, modes and range: `None`: it is not.
    pub decl: Option<KnobDecl>,
    pub sets: Sets,
    /// The reasons naming it.
    pub refused: Vec<String>,
}

/// A line of an input node, an output node or the program's own page.
#[derive(Clone, Debug)]
pub enum Line {
    Row(Row),
    Said(String),
    /// What is chosen, in a picker.
    Pick { text: String, choice: Choice },
    /// Something done at a click.
    Act { text: String, doc: String, does: Command },
}

fn change(c: Change) -> Command {
    Command::Around(Which::Shown, c)
}

/// The run of the structure shown measures the time of each function its frames run, or no longer
/// does (the option `time_functions`, back to its default): what the canvas's heat map shows.
pub fn timed(on: bool) -> Command {
    change(Change::Option { name: "time_functions".into(), value: on.then_some(1.0) })
}

impl Row {
    /// What is declared as `decl`, under its name.
    fn of(sets: Sets, value: f64, decl: KnobDecl) -> Row {
        Row { by: None, other: None, name: decl.name.into(), value, decl: Some(decl), sets, refused: vec![] }
    }

    fn tick(sets: Sets, name: &'static str, on: bool, doc: &'static str) -> Row {
        Row::of(sets, f64::from(u8::from(on)), feature(name, false, doc))
    }

    /// What setting it to `value` does (`None`: back to its default).
    pub fn set(&self, value: Option<f64>) -> Command {
        let or_default = value.or(self.decl.map(|d| d.default)).unwrap_or(0.0);
        let on = or_default == 1.0;
        match self.sets.clone() {
            Sets::Field { input, field, driven: true } => change(Change::Lock { input, field, value: Some(or_default) }),
            Sets::Field { input, field, .. } => change(Change::Field { input, field, value }),
            Sets::Setting { world, setting } => change(Change::Setting { world: world.into(), setting: setting.into(), value }),
            Sets::Hold => Command::Hold(on),
            Sets::Write(output) => change(Change::Write { output, on }),
            Sets::Option(name) => change(Change::Option { name: name.into(), value }),
        }
    }
}

/// Whether `graph` reads its input `name`: its program has no other.
pub(crate) fn is_read(graph: &BuiltStructure, name: &str) -> bool {
    let ends = graph.edges.iter().map(|e| &e.from).chain(graph.outputs.iter().map(|o| &o.1));
    ends.flat_map(|e| graph.sources(e)).any(|e| e.node == name)
}

/// The lines of input node `i`.
pub fn input(graph: &BuiltStructure, library: &Described, o: &Outside, i: &InputSpec) -> Vec<Line> {
    let mut out = vec![];
    if !is_read(graph, &i.name) {
        out.push(Line::Said("not read: dropped when compiled".into()));
    }
    if let Some(world) = o.around.world(library, i) {
        out.push(Line::Pick { text: format!("world: {}", world.name), choice: Choice::Worlds });
        let same: Vec<_> = graph.inputs.iter().filter(|j| o.around.world(library, j).is_some_and(|w| w.name == world.name)).collect();
        let first = same.iter().find(|j| is_read(graph, &j.name)).or(same.first());
        if first.is_some_and(|f| f.name != i.name) {
            out.push(Line::Said("fed by the same world".into()));
            return out;
        }
        for k in world.settings {
            let set = o.around.settings.iter().find(|s| s.0 == world.name && s.1 == k.name);
            let sets = Sets::Setting { world: world.name, setting: k.name };
            out.push(Line::Row(Row::of(sets, set.map_or(k.default, |s| s.2), *k)));
        }
        out.push(Line::Row(Row::tick(Sets::Hold, "paused", o.held, "the worlds' values are held as they are (P in the view)")));
        return out;
    }
    if !library.feeding(&i.ty).is_empty() {
        // Several worlds could feed it and none is chosen: there is no default world.
        out.push(Line::Pick { text: "world: none chosen".into(), choice: Choice::Worlds });
        out.push(Line::Said("several worlds could feed it: choose one".into()));
        return out;
    }
    let fields = o.fields(library, i);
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
            decl: f.decl,
            sets: Sets::Field { input: at().0, field: at().1, driven: by != By::Typed },
            refused: vec![],
        }));
    }
    let without = o.asked.iter().flat_map(|a| a.left_out.iter().filter(|l| l.0 == i.name).map(|l| (l.1, a.using(l.1))));
    out.extend(without.map(|(f, world)| Line::Said(format!("without {f}, which {world} uses"))));
    out
}

/// The lines of output node `name`.
pub fn output(graph: &BuiltStructure, library: &Described, o: &Outside, name: &str) -> Vec<Line> {
    if !graph.outputs.iter().any(|g| g.0 == name) {
        return vec![];
    }
    let to = o.around.goes(name);
    let mut out = vec![Line::Pick { text: format!("to {}", sinks(&to)), choice: Choice::Goes { output: name.into() } }];
    if !o.around.files(name).is_empty() {
        let on = o.around.write.iter().any(|w| w == name);
        out.push(Line::Row(Row::tick(Sets::Write(name.into()), "write", on, "each file it goes to is written every frame")));
        let does = Command::WriteOne(Which::Shown, name.into());
        out.push(Line::Act { text: "write one".into(), doc: "writes the frame shown".into(), does });
        let wrote = o.written.iter().find(|w| w.0 == name);
        out.push(Line::Said(wrote.map_or("nothing written yet".into(), |w| w.1.clone())));
    }
    let supported = o.features.iter().find(|s| s.output == name);
    // A feature its path gives is requested by the knob of the view feeding it (the program
    // says which input nodes those are; as its worlds use it where unsaid): set there, as any
    // field of an input.
    // Fed by several views, each row names its view.
    let rows = |s: &Supported, decl: KnobDecl, states: &dyn Fn(&str) -> bool| -> Vec<Row> {
        let views = graph.inputs.iter().filter(|i| s.views.contains(&i.name));
        let stating: Vec<_> = views.filter(|i| states(&i.ty)).collect();
        let several = stating.len() > 1;
        let row = |i: &&InputSpec| {
            let value = i.fields.iter().rev().find(|f| f.0 == decl.name).map_or(decl.default, |f| f.1);
            let sets = Sets::Field { input: i.name.clone(), field: decl.name.into(), driven: false };
            let name = if several { format!("{} ({})", decl.name, i.name) } else { decl.name.to_string() };
            Row { name, ..Row::of(sets, value, decl) }
        };
        stating.iter().map(row).collect()
    };
    if let Some(s) = supported {
        let of_values = s.supported.iter().flat_map(|f| {
            let doc = library.features.get(f).map_or("", |f| f.doc);
            rows(s, feature(f, o.used(f), doc), &|ty| library.stated(ty).contains(f))
        });
        // Those of the system itself, which every structure has.
        let of_system = OF_SYSTEM.iter().flat_map(|f| {
            rows(s, feature(f.name, f.default, f.doc), &|ty| library.of_system(ty).contains(f))
        });
        let rows: Vec<Row> = of_values.chain(of_system).collect();
        for row in rows {
            // The row says what the user chose, the line below it what runs.
            let is = |f: &(String, &'static str)| matches!(&row.sets, Sets::Field { input, field, .. } if (input, field.as_str()) == (&f.0, f.1));
            let off = o.laid.is_some_and(|l| l.off.iter().any(is));
            let said = off.then(|| Line::Said(format!("{}: off while no view shown uses it", row.name)));
            out.push(Line::Row(row));
            out.extend(said);
        }
        let left_out = o.laid.map_or(s.left_out.clone(), |l| l.left_out(s));
        if !left_out.is_empty() {
            out.push(Line::Said(format!("left out: {}", left_out.join(", "))));
        }
        out.extend(s.does_not_apply.iter().map(|f| Line::Said(format!("{f}: does not apply here"))));
        out.extend(s.unsupported.iter().map(|f| Line::Said(format!("{f}: not supported here"))));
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
            Line::Said(t) if !matches!(t.split_once(": "), Some((_, "not supported here" | "does not apply here"))) => out.push(t.clone()),
            Line::Pick { text, choice } => {
                world |= matches!(choice, Choice::Worlds);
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
    for r in rows.iter().filter(|r| r.by.is_none() && r.decl.map(|d| d.default) != Some(r.value)) {
        out.push(match r.decl.and_then(|d| d.modes.iter().find(|m| m.value == r.value)) {
            Some(m) => format!("{} {}", r.name, m.name),
            None => format!("{} {}", r.name, r.value),
        });
    }
    out.join(" · ")
}

/// The rows of how a structure is run.
pub fn page(o: &Outside) -> Vec<Line> {
    let a = o.around;
    let mut run = vec![];
    for o in Options::KNOBS {
        let k = &o.knob;
        let value = a.options.get(k.name).expect("an option");
        run.push(Line::Row(Row { name: o.words.into(), ..Row::of(Sets::Option(k.name), value, *k) }));
    }
    run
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
pub fn feeders<'a>(graph: &BuiltStructure, library: &'a Described) -> Vec<(&'a WorldAbout, Vec<String>)> {
    let fed = |w: &WorldAbout| graph.inputs.iter().filter(|i| library.feeding(&i.ty).iter().any(|f| f.name == w.name)).map(|i| i.name.clone()).collect::<Vec<_>>();
    library.worlds.iter().map(|w| (w, fed(w))).filter(|(_, inputs)| !inputs.is_empty()).collect()
}

/// The feeder of the worlds `around` says for those of `inputs` (name, type) `graph` reads.
fn feeder(graph: &BuiltStructure, inputs: Vec<(String, String)>, around: &Around) -> Result<Feeder, String> {
    let inputs: Vec<_> = inputs.into_iter().filter(|i| graph.inputs.iter().any(|g| mr_parts::feed::is(&i.0, &g.name) && is_read(graph, &g.name))).collect();
    // The world chosen is named for every input: where it feeds none, the input's own is taken.
    let chosen: Vec<_> = around.world.iter().flat_map(|w| graph.inputs.iter().map(|i| (i.name.clone(), w.clone()))).collect();
    let mut feeder = Feeder::choosing(&inputs, &chosen)?;
    for (world, setting, value) in &around.settings {
        let Some((input, _)) = inputs.iter().find(|i| feeder.world(&i.0) == Some(world)) else { continue };
        feeder.set(input, setting, *value)?;
    }
    Ok(feeder)
}

/// `graph`, of `lib`, as it is run: its views asking for what the worlds `around` says use, where
/// they say nothing ([`Feeder::asked`]); as it stands where no world can be told to feed it (none
/// is chosen).
pub fn asked(graph: &BuiltStructure, lib: &Library, around: &Around) -> Asked {
    feeder(graph, mr_parts::inputs_asking(graph), around).map_or_else(|_| Asked::bare(graph), |f| f.asked(graph, lib))
}

/// The feeds of one program's input nodes.
pub(crate) struct Boundary {
    given: Given,
    /// The same inputs holding every part of their types: the chain's.
    whole: Given,
    steered: Vec<(String, Viewpoint)>,
    sizes: Vec<(String, Dimensions)>,
    feeder: Feeder,
    /// The fields typed though something drives them.
    typed: Vec<(String, String)>,
    /// The values of fields the editor set ([`Around::fields`]): an input given each frame is
    /// given them, where nothing drives them.
    fields: Vec<(String, String, f64)>,
    /// How many values the worlds gave.
    fed: u64,
    /// The number of the frame last given values (the first 1).
    frames: u32,
}

/// The values of a frame's inputs.
#[derive(Clone, Default)]
pub(crate) struct Values {
    /// Those steered and sized.
    pub driven: Vec<InputValue>,
    /// Those of the worlds (none: as they were).
    pub worlds: Vec<InputValue>,
    /// Those driven, each holding every part of its type: the whole view the chain of post
    /// effects is given.
    pub whole: Vec<InputValue>,
}

impl Boundary {
    /// Of the input nodes of `graph`; why its inputs cannot be given values, if they cannot
    /// (its compilation then gives the reasons too).
    pub fn of(graph: &BuiltStructure, lib: &Library, around: &Around) -> Result<Boundary, String> {
        let feeder = feeder(graph, mr_parts::inputs_of(graph), around)?;
        // What each value holds is traced from its readers: the structure's edges kept.
        let read = BuiltStructure { inputs: graph.inputs.iter().filter(|i| is_read(graph, &i.name)).cloned().collect(), ..graph.clone() };
        let graph = BuiltStructure { inputs: read.inputs.clone(), ..BuiltStructure::default() };
        Ok(Boundary {
            given: Given::of(&read, lib)?,
            whole: Given::whole(&read, lib)?,
            steered: flown::steered(&graph, lib),
            sizes: mr_parts::dimensioned(&mr_parts::inputs_of(&graph)),
            feeder,
            typed: around.typed.clone(),
            fields: around.fields.clone(),
            fed: 0,
            frames: 0,
        })
    }

    /// Fields are typed, or driven, as `around` says from now on.
    pub fn follow(&mut self, around: &Around) {
        self.typed.clone_from(&around.typed);
        self.fields.clone_from(&around.fields);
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
        let mut whole = fields.clone();
        fields.extend(self.given.numbered(self.frames));
        whole.extend(self.whole.numbered(self.frames));
        for (name, set) in fields.iter_mut().chain(&mut whole) {
            set.retain(|f| !self.typed.iter().any(|t| t.0 == *name && t.1 == f.0));
            // A field driven has no value of the editor's ([`Change::Drive`]).
            let own = self.fields.iter().filter(|f| f.0 == *name && !set.iter().any(|s| s.0 == f.1));
            let own: Vec<_> = own.map(|f| (f.1.clone(), f.2)).collect();
            set.extend(own);
        }
        // An input none of whose fields is driven keeps its value in the structure, given all the
        // same: it may have been driven before.
        let driven = self.given.words(fields)?;
        let whole = self.whole.words(whole)?;
        let mut worlds = vec![];
        if !held || self.fed == 0 {
            worlds = self.feeder.values();
            self.fed += 1;
        }
        Ok(Values { driven, worlds, whole })
    }

    /// What is held now of the fed inputs of `inputs` whose values are changes (the whole world,
    /// its edits so far included), their readers' state having started over
    /// ([`mr_core::Program::restarted`]); given even while held.
    pub(crate) fn refed(&mut self, inputs: &[String]) -> Vec<InputValue> {
        self.feeder.refed(inputs)
    }
}

/// The pose `graph` states: of its first input node a viewpoint steers.
pub fn pose(graph: &BuiltStructure, lib: &Library) -> Option<Pose> {
    let (name, steer) = flown::steered(graph, lib).into_iter().next()?;
    Pose::of(graph, lib, &name, &steer).ok()
}

/// Where an output may be written, where nothing else is said.
pub(crate) fn file_of(output: &str, shown: bool) -> PathBuf {
    format!("{output}.{}", if shown { "ppm" } else { "words" }).into()
}
