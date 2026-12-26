//! Named settings: values a program is given by name wherever it is named (a command line, a
//! worker, a host's program, a test, the editor's open), applied to the structure it built
//! before it is compiled. None changes the structure: the nodes, their types and the edges stay;
//! a setting chooses what each holds.
//!
//! - `NODE=COMPONENT`: the component the node runs, one of its node type's. The knobs the
//!   program wrote belong to the component it wrote them for: those the chosen one does not
//!   declare fall away.
//! - `NODE.place=UNIT`: the unit it runs on: one of the structure's units by name, else a unit
//!   added on the device slot of that name that some API of the library reaches, named after it
//!   (as a unit given no name is).
//! - `NODE.KNOB=VALUE`: a knob of the node, its component's or one the system gives it
//!   ([`Library::node_knobs`]), a number or the name of one of its modes.
//! - `INPUT.FIELD=VALUE`: a field of an input node, a number.
//!
//! `place` names a node's unit, never a knob: a component declaring a knob `place` cannot have
//! it set by name, and setting `NODE.place` of a node running one is refused, saying so. An input
//! node has no unit: `INPUT.place` is its field. A name without a dot that is no node but an output
//! of the structure is no setting (the output's connection, `OUTPUT=SINK`), and one naming both is
//! refused. An input node another feeds (a world, by its settings) is left to that one.
//!
//! Their order does not matter but among those of one key: the components are chosen first, then
//! the rest is set, so a knob a setting names is one of the chosen component's, else refused by
//! name, whichever is said first.
//!
//! ```
//! use mr_core::structure::{Settings, Structure};
//!
//! let s = Structure::default();
//! let view = s.input("some category").named("view").field("w", 4);
//! s.node("some_camera").named("cam").read("pose", view);
//! let mut structure = s.built().unwrap();
//! let set = Settings::parse(["view.w=8", "--not-a-setting", "320x200"]).unwrap();
//! set.apply(&mut structure, &mr_core::Library::new(vec![], vec![], vec![]), &[]).unwrap();
//! assert_eq!(structure.inputs[0].fields, [("w".to_string(), 8.0)]);
//! ```
use crate::{BuiltStructure, Library, UnitSpec, model::knob_value};

/// The key of a node's unit: `NODE.place=UNIT`.
pub const PLACE: &str = "place";

/// One setting: the object it names, the key after its dot (none: a node's component), its value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    /// The node or input node named.
    pub name: String,
    /// What of it is set: `None` its component, else a knob, a field or [`PLACE`].
    pub key: Option<String>,
    /// The value, as written.
    pub value: String,
}

impl std::fmt::Display for Said {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match &self.key {
            Some(key) => write!(f, "{}.{key}={}", self.name, self.value),
            None => write!(f, "{}={}", self.name, self.value),
        }
    }
}

/// Settings in the order said; a later one of the same key wins.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings(pub Vec<Said>);

impl Settings {
    /// The settings among `words`: each `NAME=VALUE` or `NAME.KEY=VALUE` not starting with
    /// `--`; other words are not settings and are left out. Refused where a name or a key is
    /// empty.
    pub fn parse<'a>(words: impl IntoIterator<Item = &'a str>) -> Result<Settings, String> {
        let mut all = vec![];
        for w in words.into_iter().filter(|w| !w.starts_with("--")) {
            let Some((named, value)) = w.split_once('=') else { continue };
            let (name, key) = match named.split_once('.') {
                Some((n, k)) => (n, Some(k)),
                None => (named, None),
            };
            if name.is_empty() || key.is_some_and(str::is_empty) {
                return Err(format!("`{w}` is not NODE=COMPONENT or NAME.KEY=VALUE"));
            }
            all.push(Said { name: name.into(), key: key.map(String::from), value: value.into() });
        }
        Ok(Settings(all))
    }

    /// The settings this process's command line gives.
    pub fn given() -> Result<Settings, String> {
        let args: Vec<String> = std::env::args().skip(1).collect();
        Settings::parse(args.iter().map(String::as_str))
    }

    /// Whether none is said.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The words saying them, as [`Settings::parse`] takes them.
    pub fn words(&self) -> Vec<String> {
        self.0.iter().map(Said::to_string).collect()
    }

    /// Those naming `name`, each its key and value: what another feeding that input node reads.
    pub fn of<'a>(&'a self, name: &'a str) -> impl Iterator<Item = (&'a str, &'a str)> + 'a {
        self.0.iter().filter(move |s| s.name == name).filter_map(|s| Some((s.key.as_deref()?, s.value.as_str())))
    }

    /// Applies them to `structure`, a structure built with `lib` (with the program's own
    /// components), the input nodes `others` feed left to those: the components first, then the
    /// rest. Refused at the first one naming what the structure or the library has not, saying
    /// what there is; `structure` is then partly set.
    pub fn apply(&self, structure: &mut BuiltStructure, lib: &Library, others: &[&str]) -> Result<(), String> {
        let (chosen, rest): (Vec<&Said>, Vec<&Said>) = self.0.iter().partition(|s| s.key.is_none());
        let mut all = chosen.into_iter().chain(rest);
        all.try_for_each(|s| one(s, structure, lib, others).map_err(|e| format!("`{s}`: {e}")))
    }
}

/// `names` joined for a message.
fn listed<'a>(names: impl IntoIterator<Item = &'a str>) -> String {
    let all: Vec<&str> = names.into_iter().collect();
    if all.is_empty() { "none".into() } else { all.join(", ") }
}

fn one(s: &Said, g: &mut BuiltStructure, lib: &Library, others: &[&str]) -> Result<(), String> {
    if others.contains(&s.name.as_str()) {
        return Ok(());
    }
    let is_output = g.outputs.iter().any(|(o, _)| *o == s.name);
    if let Some(i) = g.inputs.iter_mut().find(|i| i.name == s.name) {
        let Some(key) = &s.key else {
            return Err(format!("`{}` is an input node, which runs no component", s.name));
        };
        let v: f64 = s.value.parse().map_err(|_| format!("a field's value is a number, not `{}`", s.value))?;
        i.fields.retain(|(f, _)| f != key);
        i.fields.push((key.clone(), v));
        return Ok(());
    }
    let Some(at) = g.nodes.iter().position(|n| n.id == s.name) else {
        if s.key.is_none() && is_output {
            return Ok(());
        }
        let nodes = g.nodes.iter().map(|n| n.id.as_str()).chain(g.inputs.iter().map(|i| i.name.as_str()));
        return Err(format!("no node or input node `{}` (there are: {})", s.name, listed(nodes)));
    };
    let running = g.nodes[at].component.clone();
    let decl = crate::split::component_of(g, lib, &s.name);
    match s.key.as_deref() {
        None if is_output => Err(format!("`{}` names a node and an output", s.name)),
        None => {
            let made = lib.made();
            let type_of = |c: &str| made.part(c).and_then(|p| made.type_name(p));
            let Some(chosen) = made.part(&s.value) else {
                let all = made.parts.iter().map(|p| p.name);
                return Err(format!("no component `{}` (there are: {})", s.value, listed(all)));
            };
            let ty = type_of(&running);
            if ty.is_none() || made.type_name(chosen) != ty {
                let theirs = ty.map_or(vec![], |t| made.of_type(t).map(|p| p.name).collect());
                let ty = ty.map_or("no node type".to_string(), |t| format!("node type `{t}`"));
                let other = made.type_name(chosen).map_or("no node type".to_string(), |t| format!("node type `{t}`"));
                return Err(format!(
                    "`{}` is of {other}, the node of {ty}: a component of another type is another structure (those of its type: {})",
                    s.value,
                    listed(theirs)
                ));
            }
            let declared = lib.component(&s.value).map_or(vec![], |c| lib.node_knobs(&c));
            g.nodes[at].knobs.retain(|(k, _)| declared.iter().any(|d| d.name == k.as_str()));
            g.nodes[at].component = s.value.clone();
            Ok(())
        }
        Some(PLACE) => {
            if decl.as_ref().is_some_and(|c| c.knobs.iter().any(|k| k.name == PLACE)) {
                return Err(format!("`{PLACE}` names the node's unit, and `{running}` declares a knob `{PLACE}`, which cannot be set by name"));
            }
            if !g.topology.units.iter().any(|u| u.name == s.value) {
                let mut slots: Vec<&str> = vec![];
                for r in lib.apis().iter().flat_map(|(_, a)| (a.reaches)()) {
                    if !slots.contains(&r.device) {
                        slots.push(r.device);
                    }
                }
                if !slots.contains(&s.value.as_str()) {
                    let units = g.topology.units.iter().map(|u| u.name.as_str());
                    return Err(format!(
                        "no unit `{}` (units: {}; device slots: {})",
                        s.value,
                        listed(units),
                        listed(slots.iter().copied())
                    ));
                }
                let unit = UnitSpec { name: s.value.clone(), devices: vec![s.value.clone()], ..UnitSpec::default() };
                g.topology.units.push(unit);
            }
            g.nodes[at].unit = Some(s.value.clone());
            Ok(())
        }
        Some(knob) => {
            let declared = decl.as_ref().map(|c| lib.node_knobs(c));
            if let Some(knobs) = declared.as_ref().filter(|d| !d.iter().any(|k| k.name == knob)) {
                let all = knobs.iter().map(|k| k.name);
                return Err(format!("`{running}` has no knob `{knob}` (its knobs: {})", listed(all)));
            }
            let v = knob_value(declared.as_deref().unwrap_or_default(), knob, &s.value)?;
            let knobs = &mut g.nodes[at].knobs;
            knobs.retain(|(k, _)| k != knob);
            knobs.push((knob.into(), v));
            Ok(())
        }
    }
}
