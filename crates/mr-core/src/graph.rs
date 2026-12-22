//! A graph: nodes (instances of components, with knob values) and edges binding an output to
//! an input, plus the outputs of the whole system. Read from a small text form:
//!
//! ```text
//! # comment
//! kernel k = dev
//! kernel both = dev,dev1
//! input view : some category x=1 y=2.5
//! node cam = some_camera tilt=1
//! edge view -> cam.pose
//! node prim = primary in k
//! node walk = some_walk in both api some_api on dev1
//! group lit : some members near=prim.near far=walk.far
//! edge cam.camera -> prim.camera
//! edge prim.hits -> shade.hits fuse
//! edge load.chunks -> store.changes async waiting=3
//! edge walk.query -> prim.query gate latency=20 gate latency=5 bandwidth=12.5
//! edge cam.camera -> prim.camera observe rays
//! output shown = shade.out
//! output lit = shade.out lighting=0
//! ```
//!
//! An input node (`input NAME : TYPE [field=value]...`) is the caller's way of talking to the
//! renderer: a value of a stored type, named by its category ([`crate::Port::category_name`],
//! one or more words: those before the first `field=value`), set by
//! whoever runs the program ([`crate::Program::set_input`]) and holding from the next run
//! until set again. Its one output, `NAME.value` (or just `NAME`), is bound by ordinary edges.
//! Before it is set its value is what the text gives: the type's empty value (its stored form
//! read from no words), each field given set in its first
//! element ([`crate::Field`]). An input node nothing reads is dropped. An output node
//! (`output NAME = A.out`) hands any stored value to the caller; its knobs, the features it
//! supports, are set after it (see [`crate::features`]).
//!
//! A group (`group NAME : TYPE [MEMBER=A.out]...`) marks values as arriving together: a value of
//! a type of members ([`crate::Parts::members`]), each member the output it names (of a node, an
//! input node or another group). It is read as an output is: `NAME.value` (or just `NAME`) is the
//! whole, `NAME.MEMBER` that member alone, the output it was given; when it is read is its
//! reader's edge's to say, so its statement has no mark (see [`crate::groups`]).
//!
//! A unit is a domain of control living on one or more devices, named by the slots of the run's
//! device configuration ([`crate::topology`]); the text writes it with the older word:
//! `kernel NAME = DEVICE[,DEVICE...]`. How many cores a unit owns, what drives it and which is
//! the default one, a program says through the API; the text cannot. A node without `in UNIT`
//! is on the default unit. On its unit a node may state its API (`api NAME`) and, when the
//! unit has several devices, the device it runs on (`on DEVICE`); each defaults only where there
//! is one choice. A node given several devices (`on DEVICE,DEVICE`) is split across them, each
//! running a share of its calls.
//!
//! Fusion is an input to the compiler, given on the graph: an edge marked `fuse` must be fused
//! (the graph is refused, with the reason, where the general rules do not allow it), one
//! marked `apart` never is, and an unmarked edge is fused where the rules allow. The compiled
//! program shows how every edge came out and why ([`crate::Program::edges`]).
//!
//! Every edge carries its value within the run. An edge marked `iterated` closes a cycle
//! within the run: the input it binds takes its other edge's value in the first round and
//! this edge's value, written in the round before, in each round after; the system repeats the
//! functions of the cycle until the edge carries nothing (see [`crate::Program`]). An edge
//! marked `late` carries the value its output had at the end of the previous run, so a cycle
//! it closes runs once per run; in the first run the input takes the empty value of its
//! type (a grid: also when its grid changes size). An edge marked `async` is asynchronous: its producer (the
//! nodes joined to its source by other edges) is run by the scheduler, at its own pace, and
//! the input, which must declare it takes such an edge, holds each value the producer finished
//! in one run, the reader never waiting for it (see [`crate::Program`]).
//!
//! After its mark an edge takes knobs, written like a node's; which it has is its timing's to
//! declare ([`EdgeSpec::declared_knobs`]). An `async` edge has `waiting`: how many finished
//! values may wait on it (a whole number from 1, the default, or `inf`: any number).
//!
//! Last, an edge may carry gates, each written `gate` followed by its own knobs
//! ([`crate::gate::KNOBS`]): what crosses passes through each in turn, over real connections
//! (see [`crate::gate`]). A gate keeps its edge's timing.
//!
//! An edge marked `observe NAME` (after its knobs, before its gates) is observed: its value
//! each run, as its input takes it (after its gates; with its timing: the last run's, the one
//! arrived, the value joined after the rounds of an iterated edge), is handed to the caller
//! under `NAME` as an output node's is. An observed edge exists in the compiled program even
//! where fusion would erase it (see [`crate::Program::observe`]). An edge left out by a feature
//! its view does not request is not made, so not observed ([`crate::features`]).

use crate::{KnobDecl, Library, Topology, UnitSpec, asynchronous, source::Places};

#[derive(Clone, Debug, PartialEq)]
/// A node as a graph file states it.
pub struct NodeSpec {
    /// The node's name in the graph.
    pub id: String,
    /// The component it is an instance of, by name.
    pub component: String,
    /// The knob values set, by name; the others stay at their defaults.
    pub knobs: Vec<(String, f64)>,
    /// The unit it runs on (`None`: the default one).
    pub unit: Option<String>,
    /// The API it runs in (`None`: the only one that fits).
    pub api: Option<String>,
    /// Its devices, among its unit's (empty: the unit's only one); several split it.
    pub on: Vec<String>,
    /// Where the program said it.
    pub places: Places,
}

/// One end of an edge: a node's port by name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct End {
    /// The node's name.
    pub node: String,
    /// The port's name on it.
    pub port: String,
}

impl std::fmt::Display for End {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}.{}", self.node, self.port)
    }
}

#[derive(Clone, Debug, PartialEq)]
/// An edge as a graph file states it.
pub struct EdgeSpec {
    /// The output end.
    pub from: End,
    /// The input end.
    pub to: End,
    /// `Some(true)`: marked `fuse`; `Some(false)`: marked `apart`; `None`: the rules decide.
    pub fuse: Option<bool>,
    /// Marked `iterated`: its value reaches the input in the next round of the run.
    pub iterated: bool,
    /// Marked `late`: its value reaches the input in the next run.
    pub late: bool,
    /// Marked `async`: its value reaches the input whenever its producer finishes one.
    pub asynchronous: bool,
    /// Its knobs as set, by name; what it does not set has its declared default.
    pub knobs: Vec<(String, f64)>,
    /// The gates on it, in the order what crosses passes them.
    pub gates: Vec<GateSpec>,
    /// Marked `observe NAME`: its value is handed to the caller under that name.
    pub observe: Option<String>,
    /// Where the program said it.
    pub places: Places,
}

/// A gate on an edge: its knobs as set, by name ([`crate::gate::KNOBS`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GateSpec {
    /// The knobs set on the edge, by name.
    pub knobs: Vec<(String, f64)>,
    /// Where the program said it.
    pub places: Places,
}

impl GateSpec {
    /// The value of its knob `name`: as set (the last time), else the declared default;
    /// `None` where a gate has no such knob.
    pub fn knob(&self, name: &str) -> Option<f64> {
        let declared = crate::gate::KNOBS.iter().find(|k| k.name == name)?;
        let set = self.knobs.iter().rev().find(|(n, _)| n == name);
        Some(set.map_or(declared.default, |(_, v)| *v))
    }
}

impl EdgeSpec {
    /// Its timing, as said of it.
    pub fn timing(&self) -> &'static str {
        match self {
            _ if self.iterated => "iterated",
            _ if self.late => "late",
            _ if self.asynchronous => "async",
            _ => "in this frame",
        }
    }

    /// The knobs its timing declares.
    pub fn declared_knobs(&self) -> &'static [KnobDecl] {
        if self.asynchronous {
            asynchronous::KNOBS
        } else {
            &[]
        }
    }

    /// The value of its knob `name`: as set (the last time), else the declared default;
    /// `None` where its timing declares no such knob.
    pub fn knob(&self, name: &str) -> Option<f64> {
        let declared = self.declared_knobs().iter().find(|k| k.name == name)?;
        let set = self.knobs.iter().rev().find(|(n, _)| n == name);
        Some(set.map_or(declared.default, |(_, v)| *v))
    }
}

/// An input node: its name, the name of its type and the fields its value is given with.
#[derive(Clone, Debug, PartialEq)]
pub struct InputSpec {
    /// The input node's name.
    pub name: String,
    /// The name of its type.
    pub ty: String,
    /// The fields the value is given with, by name.
    pub fields: Vec<(String, f64)>,
    /// The knobs, with their values, handed to it as a member of an input node of a type of
    /// members stating them ([`crate::Parts::input_knobs`]), their paths taken from where it is
    /// ([`crate::InputKnob::member`]); empty in graph text.
    pub knobs: Vec<(crate::InputKnob, f64)>,
    /// Where the program said it.
    pub places: Places,
}

/// A group: values of a type of members arriving together ([`crate::groups`]).
#[derive(Clone, Debug, PartialEq)]
pub struct GroupSpec {
    /// The group's name.
    pub name: String,
    /// The name of its type.
    pub ty: String,
    /// Its members, by name, each with the output that is it.
    pub members: Vec<(String, End)>,
    /// Where the program said it.
    pub places: Places,
}

/// The name of an input node's one output, and of a whole group.
pub const INPUT_PORT: &str = "value";

#[derive(Clone, Debug, Default, PartialEq)]
/// The whole of a graph file: units, input nodes, nodes, groups, edges and outputs, by names.
pub struct Graph {
    /// The units it runs on.
    pub topology: Topology,
    /// Input nodes, set by the program's caller.
    pub inputs: Vec<InputSpec>,
    /// The nodes, in the order the file gives.
    pub nodes: Vec<NodeSpec>,
    /// The groups, in the order the file gives.
    pub groups: Vec<GroupSpec>,
    /// The edges, in the order the file gives.
    pub edges: Vec<EdgeSpec>,
    /// Named outputs of the system and the output ports they show.
    pub outputs: Vec<(String, End)>,
    /// Per node, the features (by name) it is made without, as [`crate::features::apply`]
    /// traced them from the view; set by the compiler, never written in the text.
    pub without: Vec<(String, Vec<&'static str>)>,
    /// Per node, the parts of their types its ports hold, as [`crate::parts::apply`] traced
    /// them from the readers; set by the compiler, never written in the text.
    pub held: Vec<(String, crate::parts::Held)>,
    /// Per output, the parts of its type it asks, where not every one ([`crate::parts`]); set by
    /// the system, never written in the text.
    pub asked: Vec<(String, Vec<String>)>,
    /// Per generator's output feeding an input node of a graph compiled with its generators
    /// ([`crate::feed::Fed::joined`]), the fields that input node was given (the parts of its
    /// type it states held, as the input node would); set by the system, never written in the
    /// text.
    pub stated: Vec<(End, Vec<(String, f64)>)>,
    /// Per gate's node, the gate it stands for; set by the compiler, never written in the text.
    pub gated: Vec<(String, Through)>,
    /// The inputs an edge into which is refused already, or comes from what is: the edge stays, and
    /// no check after says anything of it or of its input left unbound; set by the compiler, never
    /// written in the text.
    pub refused: Vec<End>,
    /// A check's graph: a value made inside it says each knob needing recompilation of its type
    /// at [`crate::InputKnob::checked`], not at its default; set by the checks, never written in
    /// the text.
    pub checked: bool,
    /// Where the program said what is the whole's own: each output by its name
    /// ([`Call::Output`](crate::source::Call), and `Named` where it was given one), and which
    /// unit is the default one (`DefaultUnit`).
    pub places: Places,
}

/// A gate of an edge, as the node standing for it on the edge is said in messages.
#[derive(Clone, Debug, PartialEq)]
pub struct Through {
    /// The edge as written.
    pub edge: String,
    /// The edge's source.
    pub source: End,
    /// Which of the edge's gates it is, counted from 1 in the order what crosses passes them.
    pub gate: usize,
}

/// `node.port`; a bare name is an input node's output or a whole group (see [`Graph::parse`]).
fn end(s: &str, line: usize) -> Result<End, String> {
    let (node, port) = s.split_once('.').unwrap_or((s, ""));
    if node.is_empty() {
        return Err(format!("line {line}: `{s}` is not node.port"));
    }
    Ok(End {
        node: node.into(),
        port: port.into(),
    })
}

/// The `name=value` words ending line `line`.
///  A value is a number or the name of a mode `decls` declares for the knob.
fn knobs(words: &[&str], line: usize, decls: &[KnobDecl]) -> Result<Vec<(String, f64)>, String> {
    words
        .iter()
        .map(|k| {
            let (n, v) = k
                .split_once('=')
                .ok_or(format!("line {line}: knob `{k}` is not name=value"))?;
            let v = crate::model::knob_value(decls, n, v).map_err(|e| format!("line {line}: {e}"))?;
            Ok((n.to_string(), v))
        })
        .collect()
}

impl Graph {
    /// The gate node `node` stands for, if it is one ([`Graph::gated`]).
    fn through(&self, node: &str) -> Option<&Through> {
        self.gated.iter().find(|(n, _)| n == node).map(|(_, t)| t)
    }

    /// `end` as messages say it: a gate's as its edge's source through that gate.
    pub(crate) fn end_said(&self, end: &End) -> String {
        match self.through(&end.node) {
            Some(t) => format!("{} (through gate {})", t.source, t.gate),
            None => end.to_string(),
        }
    }

    /// `edge` as messages say it: one a gated edge became as that edge.
    pub(crate) fn edge_said(&self, edge: &EdgeSpec) -> String {
        match self.through(&edge.from.node).or(self.through(&edge.to.node)) {
            Some(t) => t.edge.clone(),
            None => format!("{} -> {}", edge.from, edge.to),
        }
    }

    /// The features node `node` is made without ([`Graph::without`](field@Graph::without)).
    pub fn without(&self, node: &str) -> Vec<&'static str> {
        self.without.iter().find(|(n, _)| n == node).map_or(vec![], |(_, w)| w.clone())
    }
    /// What node `node`'s ports hold ([`Graph::held`](field@Graph::held)).
    pub fn held(&self, node: &str) -> crate::parts::Held {
        self.held.iter().find(|(n, _)| n == node).map_or_else(Default::default, |(_, h)| h.clone())
    }
    /// The graph `text` says, its knob values numbers.
    pub fn parse(text: &str) -> Result<Graph, String> {
        Graph::parse_with(text, None)
    }

    /// [`Graph::parse`], a value of a knob also written as the name of one of its modes
    /// (`KnobDecl::modes`), as `lib`'s components, edge timings and gates declare them.
    pub fn parse_in(text: &str, lib: &Library) -> Result<Graph, String> {
        Graph::parse_with(text, Some(lib))
    }

    fn parse_with(text: &str, lib: Option<&Library>) -> Result<Graph, String> {
        let mut g = Graph::default();
        for (i, raw) in text.lines().enumerate() {
            let line = i + 1;
            let l = raw.split('#').next().unwrap().trim();
            if l.is_empty() {
                continue;
            }
            let words: Vec<&str> = l.split_whitespace().collect();
            match words.as_slice() {
                ["input", name, ":", rest @ ..] if rest.first().is_some_and(|w| !w.contains('=')) => {
                    let words = rest.iter().position(|w| w.contains('=')).unwrap_or(rest.len());
                    g.inputs.push(InputSpec {
                        name: name.to_string(),
                        ty: rest[..words].join(" "),
                        fields: knobs(&rest[words..], line, &[])?,
                        knobs: vec![],
                        places: Places::default(),
                    })
                }
                ["group", name, ":", rest @ ..] if rest.first().is_some_and(|w| !w.contains('=')) => {
                    let words = rest.iter().position(|w| w.contains('=')).unwrap_or(rest.len());
                    let member = |w: &&str| {
                        let (m, from) = w.split_once('=').ok_or(format!("line {line}: member `{w}` is not name=node.port"))?;
                        Ok((m.to_string(), end(from, line)?))
                    };
                    g.groups.push(GroupSpec {
                        name: name.to_string(),
                        ty: rest[..words].join(" "),
                        members: rest[words..].iter().map(member).collect::<Result<_, String>>()?,
                        places: Places::default(),
                    })
                }
                ["kernel", name, "=", devices] => {
                    g.topology.units.push(UnitSpec::on(name, &devices.split(',').collect::<Vec<_>>()));
                }
                ["node", id, "=", component, rest @ ..] => {
                    let (mut unit, mut api, mut device) = (None, None, None);
                    let mut rest = rest;
                    while let [word @ ("in" | "api" | "on"), value, more @ ..] = rest {
                        let place = match *word {
                            "in" => &mut unit,
                            "api" => &mut api,
                            _ => &mut device,
                        };
                        if place.replace(value.to_string()).is_some() {
                            return Err(format!("line {line}: `{word}` given twice"));
                        }
                        rest = more;
                    }
                    let decls = lib.and_then(|l| l.component(component)).map_or(vec![], |c| c.knobs);
                    let ks = knobs(rest, line, &decls)?;
                    g.nodes.push(NodeSpec {
                        id: id.to_string(),
                        component: component.to_string(),
                        knobs: ks,
                        unit,
                        api,
                        on: device
                            .map(|d| d.split(',').map(str::to_string).collect())
                            .unwrap_or_default(),
                        places: Places::default(),
                    });
                }
                ["edge", from, "->", to, rest @ ..] => {
                    // The mark, if any, then the knobs, then the gates, each with its knobs.
                    let own = rest.iter().take_while(|w| **w != "gate").count();
                    let (mut rest, mut gated) = rest.split_at(own);
                    let mut observe = None;
                    if let [before @ .., "observe", name] = rest {
                        observe = Some(name.to_string());
                        rest = before;
                    }
                    if rest.contains(&"observe") {
                        return Err(format!("line {line}: `observe NAME` ends an edge's own words, before its gates"));
                    }
                    let mut gates = vec![];
                    while let ["gate", more @ ..] = gated {
                        let n = more.iter().take_while(|w| **w != "gate").count();
                        gates.push(GateSpec {
                            knobs: knobs(&more[..n], line, crate::gate::KNOBS)?,
                            places: Places::default(),
                        });
                        gated = &more[n..];
                    }
                    let marks = rest.iter().take_while(|w| !w.contains('=')).count();
                    let (mark, set) = rest.split_at(marks);
                    g.edges.push(EdgeSpec {
                        from: end(from, line)?,
                        to: end(to, line)?,
                        fuse: match mark {
                            [] | ["iterated"] | ["late"] | ["async"] => None,
                            ["fuse"] => Some(true),
                            ["apart"] => Some(false),
                            _ => {
                                return Err(format!(
                                    "line {line}: an edge is marked `fuse`, `apart`, `iterated`, `late`, `async` or nothing, before its knobs"
                                ));
                            }
                        },
                        iterated: mark == ["iterated"],
                        late: mark == ["late"],
                        asynchronous: mark == ["async"],
                        knobs: knobs(set, line, if mark == ["async"] { asynchronous::KNOBS } else { &[] })?,
                        gates,
                        observe,
                        places: Places::default(),
                    })
                }
                ["output", name, "=", from] => {
                    g.outputs.push((name.to_string(), end(from, line)?));
                }
                _ => {
                    return Err(format!(
                        "line {line}: expected `input NAME : TYPE [field=value]...`, `kernel NAME = DEVICE[,DEVICE...]`, `node ID = COMPONENT [in UNIT] [api API] [on DEVICE] [knob=value]...`, `group NAME : TYPE [member=A.out]...`, `edge A.out -> B.in [fuse|apart|iterated|late|async] [knob=value]... [observe NAME] [gate [knob=value]...]...` or `output NAME = A.out`"
                    ));
                }
            }
        }
        // A bare name is an input node's output or a whole group; anything else bare is not
        // node.port.
        let bare: Vec<String> = g.inputs.iter().map(|i| &i.name).chain(g.groups.iter().map(|g| &g.name)).cloned().collect();
        let ends = g.edges.iter_mut().flat_map(|e| [&mut e.from, &mut e.to]).chain(g.outputs.iter_mut().map(|(_, e)| e));
        for e in ends.chain(g.groups.iter_mut().flat_map(|g| &mut g.members).map(|(_, e)| e)) {
            if e.port.is_empty() {
                if !bare.contains(&e.node) {
                    return Err(format!("`{}` is not node.port, nor an input node or a group", e.node));
                }
                e.port = INPUT_PORT.into();
            }
        }
        Ok(g)
    }
}

/// `NAME : TYPE MEMBER=A.out...`, as its line says it.
impl std::fmt::Display for GroupSpec {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{} : {}", self.name, self.ty)?;
        self.members.iter().try_for_each(|(m, from)| write!(f, " {m}={from}"))
    }
}

/// The text form [`Graph::parse`] reads back to the same graph, but for what the text cannot say
/// of its units (cores, drivers, work groups, the default one), which stands in comments.
impl std::fmt::Display for Graph {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let knobs = |f: &mut std::fmt::Formatter, ks: &[(String, f64)]| ks.iter().try_for_each(|(n, v)| write!(f, " {n}={v}"));
        for i in &self.inputs {
            write!(f, "input {} : {}", i.name, i.ty)?;
            knobs(f, &i.fields)?;
            writeln!(f)?;
        }
        for u in self.topology.units.iter().filter(|u| !u.is_group()) {
            writeln!(f, "kernel {} = {}", u.name, u.devices.join(","))?;
        }
        // Said to a reader; the text does not read back to it.
        for beyond in self.topology.units.iter().filter_map(UnitSpec::beyond_text) {
            writeln!(f, "# not said by graph text: {beyond}")?;
        }
        if let Some(name) = &self.topology.default {
            writeln!(f, "# not said by graph text: the default unit is {name}")?;
        }
        for n in &self.nodes {
            write!(f, "node {} = {}", n.id, n.component)?;
            if let Some(k) = &n.unit {
                write!(f, " in {k}")?;
            }
            if let Some(a) = &n.api {
                write!(f, " api {a}")?;
            }
            if !n.on.is_empty() {
                write!(f, " on {}", n.on.join(","))?;
            }
            knobs(f, &n.knobs)?;
            writeln!(f)?;
        }
        for g in &self.groups {
            writeln!(f, "group {g}")?;
        }
        for e in &self.edges {
            write!(f, "edge {} -> {}", e.from, e.to)?;
            let mark = match e.fuse {
                Some(true) => " fuse",
                Some(false) => " apart",
                None if e.iterated => " iterated",
                None if e.late => " late",
                None if e.asynchronous => " async",
                None => "",
            };
            write!(f, "{mark}")?;
            knobs(f, &e.knobs)?;
            if let Some(name) = &e.observe {
                write!(f, " observe {name}")?;
            }
            for g in &e.gates {
                write!(f, " gate")?;
                knobs(f, &g.knobs)?;
            }
            writeln!(f)?;
        }
        for (name, end) in &self.outputs {
            write!(f, "output {name} = {end}")?;
            writeln!(f)?;
        }
        Ok(())
    }
}
