//! A renderer's structure as a Rust program builds it: the program creates objects (input
//! nodes, nodes, units, outputs) and hands each a reference to the objects it reads; the
//! structure it built is a [`Graph`]; [`written`] gives the program back.
//!
//! ```
//! use mr_core::structure::{Gate, Structure};
//!
//! let s = Structure::default();
//! let k = s.unit(&["dev", "dev1"]);
//! let view = s.input("some category").named("view").field("x", 1);
//! let cam = s.node("some_camera").named("cam").knob("tilt", 0.5);
//! let walk = s.node("some_walk").within(k).api("some_api").on(&["dev1"]);
//! cam.read("pose", view);
//! walk.read("eye", cam.out("eye")).late();
//! walk.read("rays", cam.out("rays")).asynchronous().knob("waiting", f64::INFINITY);
//! walk.read("more", cam.out("more")).observe("seen").gate(Gate::default().knob("latency", 20));
//! s.output(walk.out("hits")).named("shown");
//! let graph = s.graph().unwrap();
//! assert_eq!(graph.nodes[1].id, "some_walk");
//! ```
//!
//! A group ([`crate::groups`]) is an object containing others: a value of a type of members,
//! handed the output each member is. Read as it stands it is the whole, its members arriving
//! together; [`Group::out`] is a member alone.
//!
//! ```
//! # use mr_core::structure::Structure;
//! # let s = Structure::default();
//! let (near, far) = (s.node("some_near"), s.node("some_far"));
//! let both = s.group("some members").named("both");
//! both.member("near", near.out("out")).member("far", far.out("out"));
//! s.node("some_reader").read("pair", both);
//! s.node("some_probe").read("far", both.out("far"));
//! let group = &s.graph().unwrap().groups[0];
//! assert_eq!((group.name.as_str(), group.members.len()), ("both", 2));
//! ```
//!
//! An object keeps its place among those of its kind in the order they were created, an edge
//! in the order of the reads. An object is created before it is read, and may read one created
//! after it, so cycles are closed by reading.
//!
//! Every call creating or changing an object records where in the program's source it is
//! ([`crate::source`]): the graph's objects say it.
//!
//! **Components of its own.** A program may define a component itself, a declaration as a
//! library component gives one ([`crate::Component`]), and place it ([`Structure::own_node`]):
//! the structure is compiled with the library it is given and those components added
//! ([`Structure::assembled`]), so they meet the checks of the library's components.
//!
//! ```
//! use mr_core::{Component, Library, structure::Structure};
//!
//! fn mine() -> Component {
//!     Component::new("Gives nothing.", mr_core::node_maker(|_| unimplemented!()))
//! }
//! let s = Structure::default();
//! let n = s.own_node("my_part", mine).knob("k", 1.0);
//! s.node("some_reader").read("in", n.out("out"));
//! let a = s.assembled(Library::new(vec![], vec![], vec![])).unwrap();
//! assert_eq!((a.own, a.graph.nodes[0].component.as_str()), (vec!["my_part".to_string()], "my_part"));
//! assert!(a.library.component("my_part").is_some());
//! ```
//!
//! **Names.** An object has the name it is given. One given none is named, once the structure
//! is asked for as a graph, after what it is: a node after its component, an input node after
//! its type (its words joined by `_`), a group likewise, a unit after its devices (joined by `_`), a work group `work_group`, an output
//! after the port it shows (an input node's or a whole group's: that one). Where that name is taken a number
//! follows it, the first free from 2; objects named so are named in the order they were created,
//! after every name given. Two objects given one name are refused, for a name says which is
//! read: input nodes, nodes and groups share theirs, outputs and observed edges theirs, units have
//! their own.

use std::{cell::RefCell, collections::BTreeSet};

use crate::{
    Component, Graph, KnobDecl, Library, MakeComponent, UnitSpec, asynchronous,
    graph::{EdgeSpec, End, GateSpec, GroupSpec, INPUT_PORT, InputSpec, NodeSpec},
    model::knob_value,
    source::{Call, Place, Places},
};

mod settings;
mod written;
pub use settings::{PLACE, Said, Settings};
pub use written::written;

/// A value given to a knob or a field: a number, or the name of one of the knob's modes.
#[derive(Clone, Debug, PartialEq)]
pub enum Setting {
    /// The number itself.
    Number(f64),
    /// A mode by name, or a number in words.
    Word(String),
}

impl From<f64> for Setting {
    fn from(v: f64) -> Setting {
        Setting::Number(v)
    }
}

impl From<i32> for Setting {
    fn from(v: i32) -> Setting {
        Setting::Number(v.into())
    }
}

impl From<&str> for Setting {
    fn from(v: &str) -> Setting {
        Setting::Word(v.into())
    }
}

type Values = Vec<(String, Setting)>;

/// The numbers `set` gives the knobs `decls` declares.
fn numbers(set: &Values, decls: &[KnobDecl]) -> Result<Vec<(String, f64)>, String> {
    let number = |(name, v): &(String, Setting)| {
        let v = match v {
            Setting::Number(v) => *v,
            Setting::Word(w) => knob_value(decls, name, w)?,
        };
        Ok((name.clone(), v))
    };
    set.iter().map(number).collect()
}

/// What an edge or an output reads, by place.
#[derive(Clone, Debug)]
enum Source {
    Input(usize),
    Node(usize, String),
    /// A group: a member of it, or the whole.
    Group(usize, Option<String>),
}

struct MadeUnit {
    name: Option<String>,
    machine: crate::Machine,
    devices: Vec<String>,
    cores: Option<usize>,
    driver: Option<usize>,
    members: Vec<usize>,
    places: Places,
}

struct MadeInput {
    name: Option<String>,
    ty: String,
    fields: Values,
    places: Places,
}

struct MadeNode {
    name: Option<String>,
    component: String,
    knobs: Values,
    unit: Option<usize>,
    api: Option<String>,
    on: Vec<String>,
    places: Places,
}

struct MadeGroup {
    name: Option<String>,
    ty: String,
    members: Vec<(String, Source)>,
    places: Places,
}

struct MadeEdge {
    from: Source,
    to: usize,
    port: String,
    marks: Vec<Mark>,
    knobs: Values,
    gates: Vec<Gate>,
    observe: Option<String>,
    places: Places,
}

struct MadeOutput {
    name: Option<String>,
    from: Source,
    places: Places,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mark {
    Fuse,
    Apart,
    Iterated,
    Late,
    Async,
}

#[derive(Default)]
struct Made {
    units: Vec<MadeUnit>,
    /// The unit of the nodes put on none.
    default: Option<usize>,
    /// Where that was said.
    places: Places,
    inputs: Vec<MadeInput>,
    nodes: Vec<MadeNode>,
    groups: Vec<MadeGroup>,
    edges: Vec<MadeEdge>,
    outputs: Vec<MadeOutput>,
    /// The components the program defines, by name ([`Structure::own_node`]).
    own: Vec<(&'static str, MakeComponent)>,
    /// What was asked that no structure is, in words.
    wrong: Vec<String>,
}

/// The name of the struct a renderer's source defines, at its root: the one instance a host
/// linking the source makes (its [`Default`]) and builds its structure by ([`Build`]).
pub const RENDERER: &str = "Renderer";

/// A renderer as its source states it: a struct (named [`RENDERER`]) building its structure
/// from its fields.
pub trait Build: Default {
    /// Builds its structure in `s`.
    fn build(&self, s: &Structure);
}

/// Builds in `s` the structure of `R` as a host instantiates it (its [`Default`]).
pub fn build<R: Build>(s: &Structure) {
    R::default().build(s);
}

/// A structure being built: its objects are created here and refer to one another.
#[derive(Default)]
pub struct Structure {
    made: RefCell<Made>,
}

/// A structure made ready to compile ([`Structure::assembled`]).
pub struct Assembled {
    /// The structure as a graph.
    pub graph: Graph,
    /// The library it is compiled with: the one given, the components the program defines
    /// added.
    pub library: Library,
    /// Those components by name, in the order they were defined.
    pub own: Vec<String>,
}

/// A unit of a [`Structure`].
#[derive(Clone, Copy)]
pub struct Unit<'s> {
    of: &'s Structure,
    at: usize,
}

/// An input node of a [`Structure`]; read as it stands, it is its one output.
#[derive(Clone, Copy)]
pub struct Input<'s> {
    of: &'s Structure,
    at: usize,
}

/// A node of a [`Structure`].
#[derive(Clone, Copy)]
pub struct Node<'s> {
    of: &'s Structure,
    at: usize,
}

/// A group of a [`Structure`]; read as it stands, it is the whole.
#[derive(Clone, Copy)]
pub struct Group<'s> {
    of: &'s Structure,
    at: usize,
}

/// A reference to what an object of a [`Structure`] gives: what another reads.
#[derive(Clone)]
pub struct Output<'s> {
    of: &'s Structure,
    from: Source,
}

/// An edge of a [`Structure`]: one port reading one output. It has one mark at most.
#[derive(Clone, Copy)]
pub struct Edge<'s> {
    of: &'s Structure,
    at: usize,
}

/// An output node of a [`Structure`].
#[derive(Clone, Copy)]
pub struct Shown<'s> {
    of: &'s Structure,
    at: usize,
}

/// A gate to stand on an edge ([`crate::gate`]), its knobs at their defaults until set.
#[derive(Clone, Debug, Default)]
pub struct Gate {
    knobs: Values,
    places: Places,
}

impl Gate {
    /// Sets the knob `name`.
    #[track_caller]
    pub fn knob(mut self, name: &str, value: impl Into<Setting>) -> Gate {
        self.places.say(Call::Knob, name, Place::of_caller());
        self.knobs.push((name.into(), value.into()));
        self
    }
}

fn owned(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| n.to_string()).collect()
}

impl Structure {
    /// A unit of the topology ([`crate::topology`]) living on `devices` (slots of the run's
    /// device configuration). On the device the system itself runs on it owns cores, the whole
    /// CPU unless [`Unit::cores`] says how many; on any other it is driven by a unit that does.
    #[track_caller]
    pub fn unit(&self, devices: &[&str]) -> Unit<'_> {
        let all = &mut self.made.borrow_mut().units;
        all.push(MadeUnit { name: None, machine: crate::Machine::This, devices: owned(devices), cores: None, driver: None, members: vec![], places: Places::made_at(Place::of_caller()) });
        Unit { of: self, at: all.len() - 1 }
    }

    /// A work group: `units` standing together in the place of one. A node put on it
    /// ([`Node::within`]) is run by each of them, over a piece of what it reads, which a node
    /// `split` makes of a value; a node `join` makes one value of what they write
    /// ([`crate::split`]).
    #[track_caller]
    pub fn work_group<'s>(&'s self, units: &[Unit<'s>]) -> Unit<'s> {
        units.iter().for_each(|u| self.own(u.of, "a work group is given"));
        if units.is_empty() {
            self.made.borrow_mut().wrong.push("a work group of no unit".into());
        }
        let members = units.iter().map(|u| u.at).collect();
        let all = &mut self.made.borrow_mut().units;
        all.push(MadeUnit { name: None, machine: crate::Machine::This, devices: vec![], cores: None, driver: None, members, places: Places::made_at(Place::of_caller()) });
        Unit { of: self, at: all.len() - 1 }
    }

    /// Makes `unit` the default one: that of every node put on none ([`Node::within`]).
    #[track_caller]
    pub fn default_unit(&self, unit: Unit) {
        self.own(unit.of, "the default unit is");
        let mut made = self.made.borrow_mut();
        made.default = Some(unit.at);
        made.places.say(Call::DefaultUnit, "", Place::of_caller());
    }

    /// An input node of the type named `ty` ([`crate::Port::category_name`]).
    #[track_caller]
    pub fn input(&self, ty: &str) -> Input<'_> {
        let all = &mut self.made.borrow_mut().inputs;
        all.push(MadeInput { name: None, ty: ty.into(), fields: vec![], places: Places::made_at(Place::of_caller()) });
        Input { of: self, at: all.len() - 1 }
    }

    /// A node: an instance of the component named `component`.
    #[track_caller]
    pub fn node(&self, component: &str) -> Node<'_> {
        let all = &mut self.made.borrow_mut().nodes;
        let component = component.into();
        all.push(MadeNode { name: None, component, knobs: vec![], unit: None, api: None, on: vec![], places: Places::made_at(Place::of_caller()) });
        Node { of: self, at: all.len() - 1 }
    }

    /// A node: an instance of a component the program defines, named `name` (no component of
    /// the library it is compiled with has that name), whose declaration `make` gives as a
    /// library component's `component()` does. It is defined once, by the first node of it;
    /// more nodes of it are placed by its name ([`Structure::node`]).
    #[track_caller]
    pub fn own_node(&self, name: &'static str, make: impl Fn() -> Component + Send + Sync + 'static) -> Node<'_> {
        {
            let mut made = self.made.borrow_mut();
            if made.own.iter().any(|(n, _)| *n == name) {
                made.wrong.push(format!("component `{name}`, the program's own, is defined twice: more nodes of it are placed by its name"));
            } else {
                made.own.push((name, crate::component_maker(make)));
            }
        }
        self.node(name)
    }

    /// The structure ready to compile: its graph ([`Structure::graph_in`]) in `lib` with the
    /// components the program defines added ([`Structure::own_node`]); `lib` as it is where it
    /// defines none. Refused where one has the name of a component of `lib`.
    pub fn assembled(&self, mut lib: Library) -> Result<Assembled, String> {
        let own = self.made.borrow().own.clone();
        if let Some((name, _)) = own.iter().find(|(n, _)| lib.components().iter().any(|(m, _)| m == n)) {
            return Err(format!("component `{name}`, the program's own, has the name of one of the library's"));
        }
        if !own.is_empty() {
            lib.components_mut().extend(own.iter().cloned());
        }
        let graph = self.graph_in(&lib)?;
        Ok(Assembled { graph, library: lib, own: own.iter().map(|(n, _)| n.to_string()).collect() })
    }

    /// A group: a value of the type of members named `ty`, its members given by
    /// [`Group::member`].
    #[track_caller]
    pub fn group(&self, ty: &str) -> Group<'_> {
        let all = &mut self.made.borrow_mut().groups;
        all.push(MadeGroup { name: None, ty: ty.into(), members: vec![], places: Places::made_at(Place::of_caller()) });
        Group { of: self, at: all.len() - 1 }
    }

    /// An output node handing what `from` gives to the caller.
    #[track_caller]
    pub fn output<'s>(&'s self, from: impl Into<Output<'s>>) -> Shown<'s> {
        let from = from.into();
        self.own(from.of, "an output shows");
        let all = &mut self.made.borrow_mut().outputs;
        all.push(MadeOutput { name: None, from: from.from, places: Places::made_at(Place::of_caller()) });
        Shown { of: self, at: all.len() - 1 }
    }

    /// Notes an object handed over by another structure, `of`.
    fn own(&self, of: &Structure, what: &str) {
        if !std::ptr::eq(self, of) {
            self.made.borrow_mut().wrong.push(format!("{what} an object of another structure"));
        }
    }

    /// The structure as a graph, every value a number.
    pub fn graph(&self) -> Result<Graph, String> {
        self.graph_with(None)
    }

    /// [`Structure::graph`], a knob's value also given as the name of one of its modes, as
    /// `lib`'s components and the program's own ([`Structure::own_node`]) declare them.
    pub fn graph_in(&self, lib: &Library) -> Result<Graph, String> {
        self.graph_with(Some(lib))
    }

    fn graph_with(&self, lib: Option<&Library>) -> Result<Graph, String> {
        let made = self.made.borrow();
        if let Some(wrong) = made.wrong.first() {
            return Err(wrong.clone());
        }
        let given = made.units.iter().map(|k| (k.name.as_ref(), if k.members.is_empty() { k.devices.join("_") } else { "work_group".into() }));
        let units = names("unit", given, [])?;
        // Input nodes, nodes and groups are named together, in that order.
        let words = |ty: &str| ty.split_whitespace().collect::<Vec<_>>().join("_");
        let given = made.inputs.iter().map(|i| (i.name.as_ref(), words(&i.ty)));
        let given = given.chain(made.nodes.iter().map(|n| (n.name.as_ref(), n.component.clone())));
        let given = given.chain(made.groups.iter().map(|g| (g.name.as_ref(), words(&g.ty))));
        let mut inputs = names("input node, node or group", given, [])?;
        let mut nodes = inputs.split_off(made.inputs.len());
        let groups = nodes.split_off(made.nodes.len());
        let end = |from: &Source| match from {
            Source::Input(at) => End { node: inputs[*at].clone(), port: INPUT_PORT.into() },
            Source::Node(at, port) => End { node: nodes[*at].clone(), port: port.clone() },
            Source::Group(at, member) => End { node: groups[*at].clone(), port: member.clone().unwrap_or(INPUT_PORT.into()) },
        };
        let given = made.outputs.iter().map(|o| {
            let shown = end(&o.from);
            (o.name.as_ref(), if matches!(o.from, Source::Input(_) | Source::Group(_, None)) { shown.node } else { shown.port })
        });
        let outputs = names("output or observed edge", given, made.edges.iter().filter_map(|e| e.observe.as_ref()))?;

        let mut g = Graph::default();
        for (k, name) in made.units.iter().zip(&units) {
            let driver = k.driver.map(|d| units[d].clone());
            let members = k.members.iter().map(|&m| units[m].clone()).collect();
            g.topology.units.push(UnitSpec { name: name.clone(), machine: k.machine.clone(), devices: k.devices.clone(), cores: k.cores, driver, members, places: k.places.clone() });
        }
        g.topology.default = made.default.map(|d| units[d].clone());
        g.places = made.places.clone();
        for (i, name) in made.inputs.iter().zip(&inputs) {
            let fields = numbers(&i.fields, &[]).map_err(|e| format!("input node `{name}`: {e}"))?;
            g.inputs.push(InputSpec { name: name.clone(), ty: i.ty.clone(), fields, knobs: vec![], places: i.places.clone() });
        }
        for (n, name) in made.nodes.iter().zip(&nodes) {
            let own = lib.and_then(|_| made.own.iter().find(|(c, _)| *c == n.component)).map(|(_, make)| make());
            let decls = own.or_else(|| lib.and_then(|l| l.component(&n.component))).map_or(vec![], |c| c.knobs);
            g.nodes.push(NodeSpec {
                id: name.clone(),
                component: n.component.clone(),
                knobs: numbers(&n.knobs, &decls).map_err(|e| format!("node `{name}`: {e}"))?,
                unit: n.unit.map(|k| units[k].clone()),
                api: n.api.clone(),
                on: n.on.clone(),
                places: n.places.clone(),
            });
        }
        for (m, name) in made.groups.iter().zip(&groups) {
            let members = m.members.iter().map(|(member, from)| (member.clone(), end(from))).collect();
            g.groups.push(GroupSpec { name: name.clone(), ty: m.ty.clone(), members, places: m.places.clone() });
        }
        for e in &made.edges {
            let (from, to) = (end(&e.from), End { node: nodes[e.to].clone(), port: e.port.clone() });
            let said = |why: String| format!("edge {from} -> {to}: {why}");
            if e.marks.len() > 1 {
                return Err(said(format!("marked more than once ({:?})", e.marks)));
            }
            let is = |m: Mark| e.marks.contains(&m);
            let decls = if is(Mark::Async) { asynchronous::KNOBS } else { &[] };
            let gate = |g: &Gate| Ok(GateSpec { knobs: numbers(&g.knobs, crate::gate::KNOBS)?, places: g.places.clone() });
            g.edges.push(EdgeSpec {
                fuse: (is(Mark::Fuse) || is(Mark::Apart)).then(|| is(Mark::Fuse)),
                iterated: is(Mark::Iterated),
                late: is(Mark::Late),
                asynchronous: is(Mark::Async),
                knobs: numbers(&e.knobs, decls).map_err(said)?,
                gates: e.gates.iter().map(gate).collect::<Result<_, String>>().map_err(said)?,
                observe: e.observe.clone(),
                places: e.places.clone(),
                from,
                to,
            });
        }
        for (o, name) in made.outputs.iter().zip(outputs) {
            for (call, at) in [(Call::Output, o.places.made), (Call::Named, o.places.said(Call::Named, ""))] {
                at.into_iter().for_each(|at| g.places.say(call, &name, at));
            }
            g.outputs.push((name, end(&o.from)));
        }
        Ok(g)
    }
}

/// Refuses `name` as the name of a `kind`: names are said joined to a port's or a knob's
/// (`NODE.PORT`, `NODE.KNOB=VALUE`), so one is a word holding neither `.` nor `=`.
fn named_well(kind: &str, name: &str) -> Result<(), String> {
    match name.is_empty() || name.contains(|c: char| c.is_whitespace() || c == '.' || c == '=') {
        true => Err(format!("{kind} `{name}`: a name is one word without `.` or `=`")),
        false => Ok(()),
    }
}

/// The names of the objects `made` of one kind (each: the name given, what it is), beside the
/// names `others`: the module's rule.
fn names<'a>(
    kind: &str,
    made: impl Iterator<Item = (Option<&'a String>, String)>,
    others: impl IntoIterator<Item = &'a String>,
) -> Result<Vec<String>, String> {
    let made: Vec<_> = made.collect();
    let mut taken = BTreeSet::new();
    for name in others.into_iter().chain(made.iter().filter_map(|m| m.0)) {
        named_well(kind, name)?;
        if !taken.insert(name.clone()) {
            return Err(format!("more than one {kind} named `{name}`"));
        }
    }
    let mut name = |(given, is): (Option<&String>, String)| match given {
        Some(name) => name.clone(),
        None => {
            let is = is.replace('.', "_");
            let numbered = (2..).map(|n| format!("{is}{n}"));
            let free = std::iter::once(is.clone()).chain(numbered).find(|n| !taken.contains(n)).expect("endless");
            taken.insert(free.clone());
            free
        }
    };
    let all: Vec<String> = made.into_iter().map(&mut name).collect();
    all.iter().try_for_each(|n| named_well(kind, n))?;
    Ok(all)
}

impl<'s> Unit<'s> {
    /// `set` made on it by the method `call`, saying what it names `of`.
    #[track_caller]
    fn with(self, call: Call, of: &str, set: impl FnOnce(&mut MadeUnit)) -> Self {
        let made = &mut self.of.made.borrow_mut().units[self.at];
        made.places.say(call, of, Place::of_caller());
        set(made);
        self
    }

    /// Names it.
    #[track_caller]
    pub fn named(self, name: &str) -> Self {
        self.with(Call::Named, "", |u| u.name = Some(name.into()))
    }

    /// How many cores it owns, no other unit's.
    #[track_caller]
    pub fn cores(self, cores: usize) -> Self {
        self.with(Call::Cores, "", |u| u.cores = Some(cores))
    }

    /// The unit whose cores its work is submitted from (else the default one's), where it owns
    /// none.
    #[track_caller]
    pub fn driven_by(self, unit: Unit<'s>) -> Self {
        self.of.own(unit.of, "a unit is driven by");
        self.with(Call::DrivenBy, "", |u| u.driver = Some(unit.at))
    }

    /// Puts it on the far machine `machine`, a name of the program's: where that machine is,
    /// the run says ([`crate::far::reach`]); no structure holds it. Its devices are slots of
    /// that machine's run; an edge between it and a unit of another machine is a gate with a
    /// real far end ([`crate::far`]).
    #[track_caller]
    pub fn on_machine(self, machine: &str) -> Self {
        self.with(Call::Machine, machine, |u| u.machine = crate::Machine::Far(machine.into()))
    }
}

impl Input<'_> {
    /// `set` made on it by the method `call`, saying what it names `of`.
    #[track_caller]
    fn with(self, call: Call, of: &str, set: impl FnOnce(&mut MadeInput)) -> Self {
        let made = &mut self.of.made.borrow_mut().inputs[self.at];
        made.places.say(call, of, Place::of_caller());
        set(made);
        self
    }

    /// Names it.
    #[track_caller]
    pub fn named(self, name: &str) -> Self {
        self.with(Call::Named, "", |i| i.name = Some(name.into()))
    }

    /// Gives its value, before the caller sets one, with the field `name` set.
    #[track_caller]
    pub fn field(self, name: &str, value: impl Into<Setting>) -> Self {
        self.with(Call::Field, name, |i| i.fields.push((name.into(), value.into())))
    }
}

impl<'s> From<Input<'s>> for Output<'s> {
    fn from(i: Input<'s>) -> Output<'s> {
        Output { of: i.of, from: Source::Input(i.at) }
    }
}

impl<'s> Group<'s> {
    /// `set` made on it by the method `call`, saying what it names `of`.
    #[track_caller]
    fn with(self, call: Call, of: &str, set: impl FnOnce(&mut MadeGroup)) -> Self {
        let made = &mut self.of.made.borrow_mut().groups[self.at];
        made.places.say(call, of, Place::of_caller());
        set(made);
        self
    }

    /// Names it.
    #[track_caller]
    pub fn named(self, name: &str) -> Self {
        self.with(Call::Named, "", |g| g.name = Some(name.into()))
    }

    /// Hands it a reference to `from`, which is its member `name`.
    #[track_caller]
    pub fn member(self, name: &str, from: impl Into<Output<'s>>) -> Self {
        let from = from.into();
        self.of.own(from.of, "a group is given");
        self.with(Call::Member, name, |g| g.members.push((name.into(), from.from)))
    }

    /// Its member `name` alone.
    pub fn out(self, name: &str) -> Output<'s> {
        Output { of: self.of, from: Source::Group(self.at, Some(name.into())) }
    }
}

impl<'s> From<Group<'s>> for Output<'s> {
    fn from(g: Group<'s>) -> Output<'s> {
        Output { of: g.of, from: Source::Group(g.at, None) }
    }
}

impl<'s> Node<'s> {
    /// `set` made on it by the method `call`, saying what it names `of`.
    #[track_caller]
    fn with(self, call: Call, of: &str, set: impl FnOnce(&mut MadeNode)) -> Self {
        let made = &mut self.of.made.borrow_mut().nodes[self.at];
        made.places.say(call, of, Place::of_caller());
        set(made);
        self
    }

    /// Names it.
    #[track_caller]
    pub fn named(self, name: &str) -> Self {
        self.with(Call::Named, "", |n| n.name = Some(name.into()))
    }

    /// Sets its knob `name`.
    #[track_caller]
    pub fn knob(self, name: &str, value: impl Into<Setting>) -> Self {
        self.with(Call::Knob, name, |n| n.knobs.push((name.into(), value.into())))
    }

    /// Puts it on the unit `unit` (else it is on the default one).
    #[track_caller]
    pub fn within(self, unit: Unit<'s>) -> Self {
        self.of.own(unit.of, "a node is put on");
        self.with(Call::Within, "", |n| n.unit = Some(unit.at))
    }

    /// States the API it runs in.
    #[track_caller]
    pub fn api(self, name: &str) -> Self {
        self.with(Call::Api, "", |n| n.api = Some(name.into()))
    }

    /// States its devices, among its unit's; several split it.
    #[track_caller]
    pub fn on(self, devices: &[&str]) -> Self {
        self.with(Call::On, "", |n| n.on = owned(devices))
    }

    /// What its output port `port` gives.
    pub fn out(self, port: &str) -> Output<'s> {
        Output { of: self.of, from: Source::Node(self.at, port.into()) }
    }

    /// Hands its input port `port` a reference to `from`: the edge between them.
    #[track_caller]
    pub fn read(self, port: &str, from: impl Into<Output<'s>>) -> Edge<'s> {
        let from = from.into();
        self.of.own(from.of, "a node reads");
        let all = &mut self.of.made.borrow_mut().edges;
        let (marks, knobs, gates) = (vec![], vec![], vec![]);
        all.push(MadeEdge { from: from.from, to: self.at, port: port.into(), marks, knobs, gates, observe: None, places: Places::made_at(Place::of_caller()) });
        Edge { of: self.of, at: all.len() - 1 }
    }
}

impl Edge<'_> {
    /// `set` made on it by the method `call`, saying what it names `of`.
    #[track_caller]
    fn with(self, call: Call, of: &str, set: impl FnOnce(&mut MadeEdge)) -> Self {
        let made = &mut self.of.made.borrow_mut().edges[self.at];
        made.places.say(call, of, Place::of_caller());
        set(made);
        self
    }

    /// Marks it `fuse`: it must be fused.
    #[track_caller]
    pub fn fuse(self) -> Self {
        self.with(Call::Fuse, "", |e| e.marks.push(Mark::Fuse))
    }

    /// Marks it `apart`: it is never fused.
    #[track_caller]
    pub fn apart(self) -> Self {
        self.with(Call::Apart, "", |e| e.marks.push(Mark::Apart))
    }

    /// Marks it `iterated`: its value is read in the next round.
    #[track_caller]
    pub fn iterated(self) -> Self {
        self.with(Call::Iterated, "", |e| e.marks.push(Mark::Iterated))
    }

    /// Marks it `late`: the value read is the one before.
    #[track_caller]
    pub fn late(self) -> Self {
        self.with(Call::Late, "", |e| e.marks.push(Mark::Late))
    }

    /// Marks it `async`: its producer runs at its own pace.
    #[track_caller]
    pub fn asynchronous(self) -> Self {
        self.with(Call::Asynchronous, "", |e| e.marks.push(Mark::Async))
    }

    /// Sets its knob `name`, one its mark declares.
    #[track_caller]
    pub fn knob(self, name: &str, value: impl Into<Setting>) -> Self {
        self.with(Call::Knob, name, |e| e.knobs.push((name.into(), value.into())))
    }

    /// Hands its value to the caller under `name`.
    #[track_caller]
    pub fn observe(self, name: &str) -> Self {
        self.with(Call::Observe, "", |e| e.observe = Some(name.into()))
    }

    /// Puts a gate on it, after those it has.
    #[track_caller]
    pub fn gate(self, mut gate: Gate) -> Self {
        gate.places.made = Some(Place::of_caller());
        self.with(Call::Gate, "", |e| e.gates.push(gate))
    }
}

impl Shown<'_> {
    /// `set` made on it by the method `call`, saying what it names `of`.
    #[track_caller]
    fn with(self, call: Call, of: &str, set: impl FnOnce(&mut MadeOutput)) -> Self {
        let made = &mut self.of.made.borrow_mut().outputs[self.at];
        made.places.say(call, of, Place::of_caller());
        set(made);
        self
    }

    /// Names it.
    #[track_caller]
    pub fn named(self, name: &str) -> Self {
        self.with(Call::Named, "", |o| o.name = Some(name.into()))
    }
}
