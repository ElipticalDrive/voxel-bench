//! What a structure puts on a far machine, as each end has it: there, the nodes of that machine's
//! units with an input node per value entering them and an output per value leaving them
//! ([`cut`]); here, one node of the system's own in the place of them all ([`Run`]), an input per
//! value entering and an output per value leaving, its one function, once a run, one shot of the
//! far side. So whatever orders the nodes of a program orders the far machine's among them.
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use crate::{
    Access, Component, Domain, DynNode, FnDecl, GridSize, InputElement, Invalid, Io, Knob, Library, Need, Port, Read, Shape,
    asynchronous::{Gift, HandedClosure, Tap},
    model::{Out, Write},
    of_system::Requests,
    scheduler::waiting,
    structure::{BuiltStructure, EdgeSpec, End, INPUT_PORT, InputSpec, Opened},
    wire,
};
use super::{Fault, Lost, Session, identity};

/// The machine of node `node` of `structure` (an input node's or a group's is this one).
pub(crate) fn machine_of<'g>(structure: &'g BuiltStructure, node: &str) -> &'g crate::Machine {
    static THIS: crate::Machine = crate::Machine::This;
    match structure.nodes.iter().find(|n| n.id == node) {
        Some(n) => structure.topology.machine_of(n),
        None => &THIS,
    }
}

/// `structure` with what stands on its far machines `lost` on the fallbacks they name
/// ([`crate::Fallback`]), else as it is: each node there on that unit, the topology the same. A
/// machine of `lost` naming none keeps its nodes.
pub(crate) fn diverted<'a>(structure: &BuiltStructure, lost: impl IntoIterator<Item = &'a str>) -> BuiltStructure {
    let mut out = structure.clone();
    for machine in lost {
        let Some(unit) = structure.topology.fallback(machine) else { continue };
        let there = structure.nodes.iter().map(|n| structure.topology.machine_of(n).far() == Some(machine));
        out.nodes.iter_mut().zip(there).filter(|n| n.1).for_each(|(n, _)| n.unit = Some(unit.name.clone()));
    }
    out
}

/// The id of the node here running section `section` of machine `machine`'s nodes
/// ([`sections`]; those after the first told apart by number): no name of a structure's, which
/// are words.
fn node_of(machine: &str, section: usize) -> String {
    match section {
        0 => format!("far run of {machine}"),
        k => format!("far run of {machine} ({})", k + 1),
    }
}

/// The sections of machine `machine` in `structure` ([`crate::groups::direct`]): its nodes, those
/// joined by edges that are not asynchronous one section, in the order of their first nodes. A
/// section is run by a far run of its own, so what an asynchronous edge parts runs at its own
/// pace on a far machine as here.
pub(crate) fn sections(structure: &BuiltStructure, machine: &str) -> Vec<Vec<String>> {
    let there = structure.nodes.iter().filter(|n| machine_of(structure, &n.id).far() == Some(machine));
    let nodes: Vec<&str> = there.map(|n| n.id.as_str()).collect();
    let at = |id: &str| nodes.iter().position(|n| *n == id);
    // Per node, the first node of its section.
    let mut first: Vec<usize> = (0..nodes.len()).collect();
    for e in structure.edges.iter().filter(|e| !e.asynchronous) {
        let Some(to) = at(&e.to.node) else { continue };
        for from in structure.sources(&e.from).iter().filter_map(|s| at(&s.node)) {
            let (a, b) = (first[from].min(first[to]), first[from].max(first[to]));
            first.iter_mut().filter(|f| **f == b).for_each(|f| *f = a);
        }
    }
    let of = |k: usize| (0..nodes.len()).filter(|&j| first[j] == k).map(|j| nodes[j].to_string()).collect();
    (0..nodes.len()).filter(|&k| first[k] == k).map(of).collect()
}

/// The id of the node here running node `node` of `structure`, where it is on a far machine.
pub(crate) fn run_with(structure: &BuiltStructure, node: &str) -> Option<String> {
    let machine = machine_of(structure, node).far()?;
    let sections = sections(&crate::groups::direct(structure), machine);
    Some(node_of(machine, sections.iter().position(|s| s.iter().any(|n| n == node))?))
}

/// Whether node `node` is one of `nodes`, a section's.
fn on(nodes: &[String], node: &str) -> bool {
    nodes.iter().any(|n| n == node)
}

/// Whether what `end` reads is made by `nodes` alone (a group's, every member's).
fn made_on(structure: &BuiltStructure, nodes: &[String], end: &End) -> bool {
    structure.sources(end).iter().all(|s| on(nodes, &s.node))
}

/// Where output `from` of `structure` carries open functions: the nodes they are made over (its
/// node, then every node they call, at any depth, each once) and the edges they call through, by
/// index.
pub(crate) fn made_over(structure: &BuiltStructure, lib: &Library, from: &End) -> Option<(Vec<String>, Vec<usize>)> {
    let component = |id: &str| crate::parts::component(lib, structure, structure.nodes.iter().find(|n| n.id == id)?);
    let c = component(&from.node)?;
    let o = c.outputs.iter().position(|p| p.name == from.port)?;
    if !c.functions.iter().any(|f| f.writes.contains(&Write::Output { port: o, how: Out::Callable })) {
        return None;
    }
    let (mut nodes, mut edges) = (vec![from.node.clone()], vec![]);
    let mut k = 0;
    while k < nodes.len() {
        let c = component(&nodes[k]);
        for f in c.iter().flat_map(|c| &c.functions).filter(|f| f.domain == Domain::Open) {
            for r in &f.reads {
                let Read::Input { input, how: Access::Calls } = *r else { continue };
                let port = &c.as_ref().expect("its function").inputs[input];
                for (j, e) in structure.edges.iter().enumerate() {
                    if e.to.node == nodes[k] && crate::lists::enters(port, &e.to.port) && !edges.contains(&j) {
                        edges.push(j);
                        if !nodes.contains(&e.from.node) {
                            nodes.push(e.from.node.clone());
                        }
                    }
                }
            }
        }
        k += 1;
    }
    Some((nodes, edges))
}

/// An edge entering a far machine's nodes, and the input node its value is there.
#[derive(Clone)]
struct Enters {
    /// Its index in the structure.
    edge: usize,
    /// The input node's name: the output's (`cam.camera`), an input node's or a group's own.
    name: String,
    /// The port reading it, as the structure names it.
    port: String,
}

/// The edges of `structure` ([`crate::groups::direct`]) entering `nodes`, a section's. Those with
/// no mark reading one output are one input node there; any other has its own (its value may be
/// another in the same run), those of one output told apart by number. The timing and the gates
/// are kept here, so no name says them.
fn entering(structure: &BuiltStructure, nodes: &[String]) -> Vec<Enters> {
    // Per output, how many input nodes it has, and the one of the edges with no mark.
    let mut seen: HashMap<String, (usize, Option<String>)> = HashMap::new();
    let mut out = vec![];
    for (edge, e) in structure.edges.iter().enumerate() {
        if !on(nodes, &e.to.node) || made_on(structure, nodes, &e.from) {
            continue;
        }
        let whole = e.from.port == INPUT_PORT && !structure.nodes.iter().any(|n| n.id == e.from.node);
        let output = if whole { e.from.node.clone() } else { e.from.to_string() };
        let plain = !e.iterated && !e.late && !e.asynchronous && e.gates.is_empty() && e.observe.is_none();
        let (count, shared) = seen.entry(output.clone()).or_default();
        let name = match shared.clone().filter(|_| plain) {
            Some(name) => name,
            None => {
                *count += 1;
                let name = if *count == 1 { output } else { format!("{output} ({count})") };
                if plain {
                    *shared = Some(name.clone());
                }
                name
            }
        };
        out.push(Enters { edge, name, port: e.to.port.clone() });
    }
    out
}

/// The outputs of `nodes`, a section's, something else of `structure`
/// ([`crate::groups::direct`]) reads, each once: another node, an output, or whoever observes
/// an edge between two of them.
fn leaving(structure: &BuiltStructure, nodes: &[String]) -> Vec<End> {
    let read = structure.edges.iter().filter(|e| !on(nodes, &e.to.node) || e.observe.is_some()).map(|e| &e.from);
    let mut out: Vec<End> = vec![];
    for end in read.chain(structure.outputs.iter().map(|o| &o.1)).flat_map(|e| structure.sources(e)) {
        if on(nodes, &end.node) && !out.contains(&end) {
            out.push(end);
        }
    }
    out
}

/// `structure` (its components in `lib`) as far machine `machine` runs it, a structure per
/// section of it ([`sections`]), each run by a program of its own there: the section's nodes,
/// the machine's units on the machine running it (this one, there), each edge between them; an input
/// node for each value entering them, named by the output it is, of its type and nothing more
/// stated; and an output for each value leaving them, named by the output it shows. The
/// program's input nodes all stand there by name and type, so that what a view requests of the
/// system ([`crate::of_system`]) is requested there too. Of open functions entering, the
/// components of the nodes they are made over are named ([`Opened`]): made again there, they are
/// code that machine runs. Refused where it has none of its units.
pub fn cut(structure: &BuiltStructure, lib: &Library, machine: &str) -> Result<Vec<BuiltStructure>, String> {
    let structure = &*crate::groups::direct(structure);
    let mut cuts = vec![];
    for nodes in sections(structure, machine) {
        cuts.push(cut_of(structure, lib, machine, &nodes)?);
    }
    match cuts.is_empty() {
        true => Err(format!("the program has no unit on machine `{machine}`")),
        false => Ok(cuts),
    }
}

/// [`cut`] for the section `nodes` of `structure`, its groups read directly.
fn cut_of(structure: &BuiltStructure, lib: &Library, machine: &str, nodes: &[String]) -> Result<BuiltStructure, String> {
    let mut topology = structure.topology.clone();
    topology.units.retain(|u| structure.topology.machine(u).far() == Some(machine));
    if topology.units.is_empty() {
        return Err(format!("the program has no unit on machine `{machine}`"));
    }
    topology.units.iter_mut().for_each(|u| u.machine = crate::Machine::This);
    // Where it does not answer is its caller's to see to.
    topology.fallbacks.clear();
    if topology.default.as_deref().is_some_and(|d| topology.unit(d).is_none()) {
        topology.default = None;
    }
    let entering = entering(structure, nodes);
    let mut inputs: Vec<InputSpec> =
        structure.inputs.iter().map(|i| InputSpec { fields: vec![], knobs: vec![], ..i.clone() }).collect();
    // The generic parts made for the types bound to them: what one gives is of a known type.
    let news = entering.iter().any(|x| !inputs.iter().any(|i| i.name == x.name));
    let made = news.then(|| crate::split::typed(structure, lib).0);
    let mut opened: Vec<Opened> = vec![];
    for x in &entering {
        if inputs.iter().any(|i| i.name == x.name) {
            continue;
        }
        let e = &structure.edges[x.edge];
        if let Some((nodes, _)) = made_over(structure, lib, &e.from) {
            let of = |id: &String| structure.nodes.iter().find(|n| n.id == *id).map(|n| n.component.clone());
            let mut components: Vec<String> = nodes.iter().filter_map(of).collect();
            components.sort_unstable();
            components.dedup();
            opened.push(Opened { name: x.name.clone(), components, over: None });
        }
        let port = made.as_ref().and_then(|(g, lib)| crate::groups::output(g, lib, &e.from).ok());
        // One of no known type is refused with the structure.
        let ty = port.map_or(String::new(), |p| p.category_name());
        inputs.push(InputSpec { name: x.name.clone(), ty, fields: vec![], knobs: vec![], places: e.places.clone() });
    }
    let enters = |k: usize| entering.iter().find(|x| x.edge == k);
    let edges = structure.edges.iter().enumerate().filter(|(_, e)| on(nodes, &e.to.node));
    let edges = edges.map(|(k, e)| match enters(k) {
        // Observed, its source is an output the caller reads by the observation's name.
        None => EdgeSpec { observe: None, ..e.clone() },
        Some(x) => EdgeSpec {
            from: End { node: x.name.clone(), port: INPUT_PORT.into() },
            to: e.to.clone(),
            fuse: None,
            iterated: false,
            late: false,
            asynchronous: false,
            knobs: vec![],
            gates: vec![],
            observe: None,
            places: e.places.clone(),
        },
    });
    let whole = |g: &&crate::structure::GroupSpec| g.members.iter().all(|(_, m)| made_on(structure, nodes, m));
    Ok(BuiltStructure {
        topology,
        inputs,
        nodes: structure.nodes.iter().filter(|n| on(nodes, &n.id)).cloned().collect(),
        groups: structure.groups.iter().filter(whole).cloned().collect(),
        edges: edges.collect(),
        outputs: leaving(structure, nodes).into_iter().map(|end| (end.to_string(), end)).collect(),
        places: structure.places.clone(),
        opened,
        ..BuiltStructure::default()
    })
}

/// What a caller tells a far machine of the values crossing, beside the cut both have: what
/// follows from the whole program, which only the caller compiles.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Told {
    /// Per output read here, the parts of its type its value holds, by name.
    asked: Vec<(String, Vec<String>)>,
    /// Per input node given a value, the parts of its type that value holds.
    given: Vec<(String, Vec<String>)>,
    /// Per input node given a value, what the value states of the nodes it reaches, as the fields
    /// of an input node state it: the features requested ([`crate::Parts::stated`]) and the knobs
    /// they are made by ([`crate::InputKnob::recompiles`]).
    stated: Vec<(String, Vec<(String, f64)>)>,
    /// Per input node and per output of open functions, by name, what they are made over where
    /// they are made, as this program has those nodes compiled: the other side makes them again.
    opened: Vec<(String, HandedClosure)>,
}

/// `parts` held by the member `path` (itself where empty) of `whole` join `list`.
fn hold(list: &mut Vec<(String, Vec<String>)>, whole: &str, path: &str, parts: Vec<String>) {
    let k = list.iter().position(|(n, _)| n == whole).unwrap_or_else(|| {
        list.push((whole.into(), vec![]));
        list.len() - 1
    });
    let held = &mut list[k].1;
    // Each member on the way to it is held for it.
    let ends = path.match_indices('.').map(|(at, _)| at).chain((!path.is_empty()).then_some(path.len()));
    let on_the_way = ends.map(|at| path[..at].to_string());
    let parts = parts.into_iter().map(|p| if path.is_empty() { p } else { format!("{path}.{p}") });
    for part in on_the_way.chain(parts) {
        if !held.contains(&part) {
            held.push(part);
        }
    }
}

impl Told {
    pub(super) fn put(&self, m: wire::Out) -> wire::Out {
        let m = [&self.asked, &self.given].into_iter().fold(m, |m, list| {
            list.iter().fold(m.u64(list.len() as u64), |m, (name, parts)| {
                parts.iter().fold(m.str(name).u64(parts.len() as u64), |m, p| m.str(p))
            })
        });
        let m = self.stated.iter().fold(m.u64(self.stated.len() as u64), |m, (name, fields)| {
            fields.iter().fold(m.str(name).u64(fields.len() as u64), |m, (f, v)| m.str(f).f64(*v))
        });
        self.opened.iter().fold(m.u64(self.opened.len() as u64), |m, (name, over)| over.put(m.str(name)))
    }

    pub(super) fn take(m: &mut wire::In) -> std::io::Result<Told> {
        let strings = |m: &mut wire::In| (0..m.u64()?).map(|_| m.str()).collect::<std::io::Result<Vec<String>>>();
        let list = |m: &mut wire::In| {
            (0..m.u64()?).map(|_| Ok((m.str()?, strings(m)?))).collect::<std::io::Result<Vec<(String, Vec<String>)>>>()
        };
        let fields = |m: &mut wire::In| (0..m.u64()?).map(|_| Ok((m.str()?, m.f64()?))).collect::<std::io::Result<Vec<_>>>();
        let (asked, given) = (list(m)?, list(m)?);
        let stated = (0..m.u64()?).map(|_| Ok((m.str()?, fields(m)?))).collect::<std::io::Result<_>>()?;
        let opened = (0..m.u64()?).map(|_| Ok((m.str()?, HandedClosure::take(m)?))).collect::<std::io::Result<_>>()?;
        Ok(Told { asked, given, stated, opened })
    }

    /// `cut` as its caller has it run: giving the outputs it reads, each holding what it holds
    /// there, and fed what it gives; an edge from an input node it gives no value (its source
    /// left out there by a feature) is left out here too.
    pub(super) fn tell(self, cut: &mut BuiltStructure) {
        cut.outputs.retain(|(o, _)| self.asked.iter().any(|(n, _)| n == o));
        let fed = |node: &str| self.given.iter().any(|(n, _)| n == node);
        let inputs = &cut.inputs;
        cut.edges.retain(|e| fed(&e.from.node) || !inputs.iter().any(|i| i.name == e.from.node));
        for (name, fields) in self.stated {
            cut.inputs.iter_mut().filter(|i| i.name == name).for_each(|i| i.fields.extend(fields.iter().cloned()));
        }
        for (name, over) in self.opened {
            match cut.opened.iter_mut().find(|o| o.name == name) {
                Some(o) => o.over = Some(over),
                None => cut.opened.push(Opened { name, components: vec![], over: Some(over) }),
            }
        }
        cut.asked = self.asked;
        cut.given = Some(self.given);
    }
}

/// What a program puts on a far machine it names: one section of its nodes there.
pub(crate) struct There {
    machine: String,
    /// Which of the machine's sections ([`sections`]), and its nodes.
    section: usize,
    nodes: Vec<String>,
    /// What it runs, as that machine is asked ([`identity`]).
    identity: Arc<str>,
    /// Its input nodes requesting features of the system ([`crate::of_system`]).
    views: Vec<String>,
    entering: Vec<Enters>,
    leaving: Vec<End>,
}

impl There {
    /// The machine running it.
    pub(crate) fn machine(&self) -> &str {
        &self.machine
    }

    /// Whether node `node` is one of its section.
    pub(crate) fn has(&self, node: &str) -> bool {
        on(&self.nodes, node)
    }

    /// Its section's nodes.
    pub(crate) fn nodes(&self) -> &[String] {
        &self.nodes
    }

    /// The id of the node here running it.
    pub(crate) fn label(&self) -> &'static str {
        wire::kept(&node_of(&self.machine, self.section))
    }
}

/// What `structure` puts on each far machine it names, section by section.
pub(crate) fn there(structure: &BuiltStructure, lib: &Library) -> Vec<There> {
    let direct = crate::groups::direct(structure);
    let mut all = vec![];
    for m in structure.topology.far_machines() {
        let Ok(cuts) = cut(structure, lib, m) else { continue };
        for (section, (cut, nodes)) in cuts.into_iter().zip(sections(&direct, m)).enumerate() {
            let views = cut.inputs.iter().filter(|i| !crate::features::stated_by(lib, &i.ty).is_empty());
            all.push(There {
                machine: m.into(),
                section,
                identity: identity(&cut, lib).into(),
                views: views.map(|i| i.name.clone()).collect(),
                entering: entering(&direct, &nodes),
                leaving: leaving(&direct, &nodes),
                nodes,
            });
        }
    }
    all
}

/// What states the size of a grid of a node ([`GridSize`]), its input by name.
#[derive(Clone, Copy)]
pub(crate) enum StatedBy {
    Input(&'static str, &'static Shape),
    Knobs,
}

impl StatedBy {
    /// Size `e` of a function of `c`.
    pub(crate) fn of(c: &Component, e: GridSize) -> StatedBy {
        match e {
            GridSize::Extent { input, shape } => StatedBy::Input(c.inputs[input].name, shape),
            GridSize::Knobs(_) => StatedBy::Knobs,
        }
    }
}

/// How a node writes an output, and the grid it writes it over, where it states one.
#[derive(Clone, Copy)]
pub(crate) struct Written {
    pub(crate) how: Option<Out>,
    pub(crate) over: Option<StatedBy>,
}

impl Written {
    /// Output `port` of `c`.
    pub(crate) fn of(c: &Component, port: usize) -> Written {
        let how = c.functions.iter().flat_map(|f| &f.writes).find_map(|w| match *w {
            Write::Output { port: p, how } if p == port => Some(how),
            _ => None,
        });
        Written { how, over: c.functions.iter().find_map(|f| f.grid_written(port)).map(|e| StatedBy::of(c, e)) }
    }
}

/// A grid of a node of a far run: what states its size there, and the size by the run's own input
/// for that value, once all its values are known ([`Run::settle`]; none: no value entering it).
#[derive(Clone)]
pub(crate) struct GridThere {
    node: String,
    by: StatedBy,
    here: Option<GridSize>,
}

/// What states its size, as messages say it.
impl std::fmt::Display for GridThere {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self.by {
            StatedBy::Input(input, _) => write!(f, "`{}.{input}`", self.node),
            StatedBy::Knobs => write!(f, "the knobs of `{}`", self.node),
        }
    }
}

/// A value entering a far run: its port here, the input node it is there and what that is given.
#[derive(Clone)]
struct Entering {
    port: Port,
    name: String,
    element: InputElement,
    /// The ends reading it there.
    ends: Vec<End>,
    /// The input its reader states it starts as ([`Port::starts_as`](field@Port::starts_as)),
    /// where it enters over a late edge.
    starts_as: Option<End>,
    /// The grid its reader reads it over, where it enters over a late edge and its writer states
    /// none.
    grid: Option<GridThere>,
    /// Of open functions: what is handed on for them, the state of the nodes they are made over.
    open: Option<Gift>,
}

/// A value leaving a far run: its port here (named as the output there), and how it is written.
#[derive(Clone)]
struct Leaving {
    port: Port,
    /// The output there.
    end: End,
    how: Out,
    /// The grid it is written over there, where its writer states one.
    grid: Option<GridThere>,
    /// Of open functions: what they are made over there, made again here.
    open: Option<HandedClosure>,
}

/// A far machine's nodes as the compiler sees them here: one node of the system's own. Its ports
/// are named by the ends of those nodes they stand for (`far.numbers`), so what is said of
/// one says that.
#[derive(Clone)]
pub(crate) struct Run {
    machine: String,
    section: usize,
    identity: Arc<str>,
    views: Vec<String>,
    entering: Vec<Enters>,
    leaving: Vec<End>,
    /// Its nodes, and the features each is made without.
    nodes: Vec<(String, Vec<&'static str>)>,
    inputs: Vec<Entering>,
    outputs: Vec<Leaving>,
    told: Told,
    /// The fallback its machine names, by the unit's name.
    fallback: Option<String>,
    /// The connection to its machine, once made ([`Run::connect`]).
    session: Option<Arc<Session>>,
}

/// `port` as a far run's named `name`: its type's own facts, none of what its node states.
fn port_named(port: &Port, name: &End) -> Port {
    Port {
        name: wire::kept(&name.to_string()),
        need: Need::Always,
        asynchronous: true,
        starts_as: None,
        within: vec![],
        offers: vec![],
        uses: vec![],
        only_with: vec![],
        carries: vec![],
        reads: vec![],
        gives: vec![],
        ..port.clone()
    }
}

/// What member `end` is of the value at `whole` (nothing: that itself), its port `PORT.PART`
/// where that one's is `PORT` ([`crate::members`]); none where it is no member of it.
fn member<'a>(port: &'a str, whole: &str) -> Option<&'a str> {
    let rest = port.strip_prefix(whole)?;
    if rest.is_empty() { Some(rest) } else { rest.strip_prefix('.') }
}

/// Made only by the system, from a [`Run`].
fn made_by_the_system(_: &crate::Knobs) -> Box<dyn DynNode> {
    unreachable!("a far run's node is made by the system")
}

impl Run {
    /// What `there` is of `structure` as made for the features requested, no value crossing yet.
    pub(crate) fn of(there: &There, structure: &BuiltStructure) -> Run {
        let There { machine, section, nodes, identity, views, entering, leaving } = there;
        let nodes = structure.nodes.iter().filter(|n| on(nodes, &n.id));
        Run {
            nodes: nodes.map(|n| (n.id.clone(), structure.without(&n.id))).collect(),
            machine: machine.clone(),
            section: *section,
            identity: identity.clone(),
            views: views.clone(),
            entering: entering.clone(),
            leaving: leaving.clone(),
            inputs: vec![],
            outputs: vec![],
            told: Told::default(),
            fallback: structure.topology.fallback(machine).map(|u| u.name.clone()),
            session: None,
        }
    }

    /// The id of its node.
    pub(crate) fn node(&self) -> String {
        node_of(&self.machine, self.section)
    }

    /// Whether it asks of its machine what `other` does, its nodes there made alike.
    pub(crate) fn asks_alike(&self, other: &Run) -> bool {
        self.told == other.told && self.nodes == other.nodes
    }

    /// The nodes there making its outputs `ports`, each once, as messages say them.
    pub(crate) fn makers(&self, ports: &[Port]) -> String {
        let mut nodes: Vec<&str> = vec![];
        for o in self.outputs.iter().filter(|o| ports.iter().any(|p| p.name == o.port.name)) {
            if !nodes.contains(&o.end.node.as_str()) {
                nodes.push(&o.end.node);
            }
        }
        nodes.join(", ")
    }

    /// Whether edge `given` of the structure as given is one entering it.
    pub(crate) fn takes(&self, given: usize) -> bool {
        self.entering.iter().any(|x| x.edge == given)
    }

    /// Its input for the value of `port` read at `to` by the edge made of edge `given` of the
    /// structure as given, `reader` the port reading it there, `late` the edge's mark, `grid`
    /// the grid it is read over where it is fitted to that, and
    /// `knobs` those its reader is made by ([`crate::parts::Held::knobs`]); of open functions,
    /// `over` what they are made over, by the nodes holding their state here.
    pub(crate) fn enters(
        &mut self,
        given: usize,
        to: &End,
        port: &Port,
        (reader, late, grid): (&Port, bool, Option<StatedBy>),
        knobs: &[(&'static str, f64)],
        over: Option<HandedClosure>,
    ) -> End {
        let x = self.entering.iter().find(|x| x.edge == given).expect("an edge entering it");
        let path = member(&to.port, &x.port).unwrap_or_default();
        let name = if path.is_empty() { x.name.clone() } else { format!("{}.{path}", x.name) };
        let k = self.inputs.iter().position(|i| i.name == name).unwrap_or_else(|| {
            hold(&mut self.told.given, &x.name, path, crate::parts::given(port));
            let requests = crate::parts::names(port, port.held & !crate::parts::given_bits(port));
            let own = |k: &str| port.stored.is_some_and(|s| s.input_knobs.iter().any(|d| d.recompiles && d.knob.name == k));
            let stated = requests.into_iter().map(|f| (f, 1.0)).chain(knobs.iter().copied().filter(|k| own(k.0)));
            let within = |f: &str| if path.is_empty() { f.to_string() } else { format!("{path}.{f}") };
            let stated: Vec<(String, f64)> = stated.map(|(f, v)| (within(f), v)).collect();
            match self.told.stated.iter_mut().find(|(n, _)| *n == x.name) {
                Some((_, all)) => all.extend(stated),
                None if stated.is_empty() => {}
                None => self.told.stated.push((x.name.clone(), stated)),
            }
            let starts_as = reader.starts_as.filter(|_| late).map(|s| End { node: to.node.clone(), port: s.into() });
            let element = InputElement::given(&port.holding(0).category_name(), port, port.held);
            let open = over.as_ref().map(HandedClosure::gift);
            self.told.opened.extend(over.clone().map(|over| (name.clone(), over)));
            let grid = grid.map(|by| GridThere { node: to.node.clone(), by, here: None });
            self.inputs.push(Entering { port: port_named(port, to), name, element, ends: vec![], starts_as, grid, open });
            self.inputs.len() - 1
        });
        self.inputs[k].ends.push(to.clone());
        End { node: self.node(), port: self.inputs[k].port.name.into() }
    }

    /// Its output for output `from` of one of its nodes, whose port is `port`, written as
    /// `written` says; of open functions, `over` what they are made over there.
    pub(crate) fn leaves(&mut self, from: &End, port: &Port, written: Written, over: Option<HandedClosure>) -> End {
        let made = port_named(port, from);
        let name = made.name;
        if !self.outputs.iter().any(|o| o.port.name == name) {
            let mut whole = self.leaving.iter().filter(|s| s.node == from.node);
            let of = whole.find_map(|s| Some((s, member(&from.port, &s.port)?)));
            let (whole, path) = of.expect("an output read here");
            // The whole is asked to hold the member, and in it what the member holds.
            hold(&mut self.told.asked, &whole.to_string(), path, crate::parts::given(port));
            let how = match over {
                Some(_) => Out::Callable,
                None => written.how.filter(|o| o.emits()).unwrap_or(Out::One),
            };
            self.told.opened.extend(over.clone().map(|over| (whole.to_string(), over)));
            let grid = written.over.map(|by| GridThere { node: from.node.clone(), by, here: None });
            self.outputs.push(Leaving { port: made, end: from.clone(), how, grid, open: over });
        }
        End { node: self.node(), port: name.into() }
    }

    /// Once all its values are known: each entering late whose reader states what it starts as
    /// starts as that input's value here, and each grid is stated by the input here that states it
    /// there. Refused where what a late value starts as, or the size it is fitted to, is no value
    /// entering it; of a grid leaving it, the size is known as it ran.
    pub(crate) fn settle(&mut self) -> Vec<Invalid> {
        let mut refused = vec![];
        let ends: Vec<(&'static str, Vec<End>)> = self.inputs.iter().map(|i| (i.port.name, i.ends.clone())).collect();
        let here = |g: &GridThere| {
            let StatedBy::Input(name, shape) = g.by else { return None };
            let stating = |e: &End| e.node == g.node && e.port == name;
            let input = ends.iter().position(|(_, ends)| ends.iter().any(stating))?;
            Some(GridSize::Extent { input, shape })
        };
        self.outputs.iter_mut().filter_map(|o| o.grid.as_mut()).for_each(|g| g.here = here(g));
        for i in &mut self.inputs {
            if let Some(g) = &mut i.grid {
                g.here = here(g);
                if g.here.is_none() {
                    refused.push(Invalid::new(i.port.name, format!(
                        "over a late edge it is fitted to a grid of the size stated by {g}, no value carried to \
                         machine `{}`: not built; have its writer state its grid, or make the size on another machine",
                        self.machine
                    )));
                }
            }
            let Some(start) = &i.starts_as else { continue };
            i.port.starts_as = ends.iter().find(|(_, ends)| ends.contains(start)).map(|(name, _)| *name);
            if i.port.starts_as.is_none() {
                refused.push(Invalid::new(i.port.name, format!(
                    "over a late edge it starts as `{start}`, whose value is not carried to machine `{}` for \
                     it alone: not built; put what makes both on one machine",
                    self.machine
                )));
            }
        }
        refused
    }

    /// The machine running it.
    pub(crate) fn machine(&self) -> &str {
        &self.machine
    }

    /// Its outputs over a grid whose size no value entering states, by index: known as it ran.
    pub(crate) fn sized_there(&self) -> impl Iterator<Item = (usize, &GridThere)> {
        let grids = self.outputs.iter().enumerate().filter_map(|(k, o)| Some((k, o.grid.as_ref()?)));
        grids.filter(|(_, g)| g.here.is_none())
    }

    /// Its declaration: one function once a run, reading every value entering and writing every
    /// one leaving, with no code of its own, so run by any native API. Open functions entering
    /// are read by no function: the program gives it the state they are made over as it runs;
    /// those leaving are the open functions of the nodes the program makes again here
    /// ([`Run::opened`]), its own standing for them and never called.
    pub(crate) fn component(&self, lib: &Library) -> Component {
        let apis: Vec<&'static str> = lib.apis().iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect();
        let stored = (0..self.inputs.len()).filter(|&k| self.inputs[k].open.is_none());
        let writes = |open: bool| -> Vec<Write> {
            let outputs = self.outputs.iter().enumerate().filter(|(_, o)| o.open.is_some() == open);
            // One value over a grid is that grid whole, by the run's one call.
            let how = |o: &Leaving| match (o.how, o.grid.as_ref().and_then(|g| g.here)) {
                (Out::One, Some(e)) => Out::Whole(e),
                (how, _) => how,
            };
            outputs.map(|(port, o)| Write::Output { port, how: how(o) }).collect()
        };
        let mut functions = vec![FnDecl {
            reads: stored.map(|input| Read::Input { input, how: Access::AtAny }).collect(),
            writes: writes(false),
            apis: apis.clone(),
            pure: false,
            ..FnDecl::new("run", Domain::Once)
        }];
        if self.outputs.iter().any(|o| o.open.is_some()) {
            functions.push(FnDecl { writes: writes(true), apis, ..FnDecl::new("arrived", Domain::Open) });
        }
        Component {
            inputs: self.inputs.iter().map(|i| i.port.clone()).collect(),
            outputs: self.outputs.iter().map(|o| o.port.clone().handed_on()).collect(),
            functions,
            ..Component::new("Runs a far machine's nodes, once a run.", crate::node_maker(made_by_the_system))
        }
    }

    /// Per open function entering it: its input, and what the program hands on for it as the
    /// run begins ([`Running::give_open`], in this order).
    pub(crate) fn gifts(&self) -> Vec<(usize, Gift)> {
        self.inputs.iter().enumerate().filter_map(|(k, i)| Some((k, i.open.clone()?))).collect()
    }

    /// Per output carrying open functions: its index, what they are made over there, and where
    /// their state words are found as the run ends ([`Running::left_open`]).
    pub(crate) fn opened(&self) -> Vec<(usize, HandedClosure, Tap)> {
        let open = self.outputs.iter().enumerate().filter_map(|(k, o)| Some((k, o.open.clone()?)));
        open.enumerate().map(|(at, (k, over))| (k, over, Tap::Run(self.node(), at))).collect()
    }

    /// Connects to its machine, told what the values hold, waiting for each answer as long as
    /// `wait` says ([`crate::Options::machine_wait`]).
    pub(crate) fn connect(&mut self, wait: u32) -> Result<(), Fault> {
        // One held already is told what these hold as this program takes over, or runs first.
        let session = Session::of(&self.machine, self.section, &self.identity, &self.told, wait);
        self.session = Some(session.map_err(|f| self.named(f))?);
        Ok(())
    }

    /// `fault`, a machine lost said with the fallback it names.
    fn named(&self, fault: Fault) -> Fault {
        match fault {
            Fault::Lost(lost) => Fault::Lost(Lost { fallback: self.fallback.clone(), ..lost }),
            refused => refused,
        }
    }

    /// Its node, its machine connected to.
    pub(crate) fn running(&self, requests: &Arc<Requests>) -> Box<dyn DynNode> {
        let session = self.session.clone().expect("connected to before any code is made");
        let (run, requests) = (self.clone(), requests.clone());
        Box::new(Running { run, session, requests, extents: vec![], entering: vec![], left: vec![] })
    }
}

/// A far run's node.
pub(crate) struct Running {
    run: Run,
    session: Arc<Session>,
    requests: Arc<Requests>,
    /// Per output, the grid its last value was written over there.
    extents: Vec<Option<[u32; 2]>>,
    /// Per open function entering, the state words it is made over, as the program gave them.
    entering: Vec<Vec<u32>>,
    /// Per open function leaving, the state words it is made over there, as the last shot gave
    /// them.
    left: Vec<Vec<u32>>,
}

impl Running {
    /// The machine whose nodes it runs.
    pub(crate) fn machine(&self) -> &str {
        &self.run.machine
    }

    /// Whether its machine names a fallback.
    pub(crate) fn falls_back(&self) -> bool {
        self.run.fallback.is_some()
    }

    /// Its machine, where that names a fallback and is lost as far as this side can tell without
    /// asking it or waiting ([`Session::lost`]).
    pub(crate) fn lost(&self) -> Option<Lost> {
        let fallback = self.run.fallback.clone()?;
        self.session.lost().map(|lost| Lost { fallback: Some(fallback), ..lost })
    }

    /// Whether a node there, of those both have, is made without other features than in `other`.
    pub(crate) fn made_otherwise(&self, other: &Running) -> bool {
        let was = |id: &String| other.run.nodes.iter().find(|n| n.0 == *id);
        self.run.nodes.iter().any(|(id, without)| was(id).is_some_and(|w| w.1 != *without))
    }

    /// Refused where the same nodes ran in `was` over a connection ended since: this one's began
    /// anew there, and would go on with a state that is gone.
    pub(crate) fn goes_on_from(&self, was: &Running) -> Result<(), String> {
        let (now, before) = (&self.session, &was.session);
        match before.ended().filter(|_| !Arc::ptr_eq(now, before) && self.run.identity == was.run.identity) {
            Some(why) => Err(format!("{}: {why}, the state of its nodes with it", before.at())),
            None => Ok(()),
        }
    }

    /// Whether node `node` runs there.
    pub(crate) fn has(&self, node: &str) -> bool {
        self.run.nodes.iter().any(|n| n.0 == node)
    }

    /// Sets a knob of a node there ([`Session::set_knob`]).
    pub(crate) fn set_knob(&self, node: &str, knob: &str, value: f64) -> Result<(), String> {
        self.session.set_knob(node, knob, value)
    }

    /// Has the far side go on as this run asks of it, `otherwise` its inputs (by index) whose
    /// values are made otherwise from now on ([`Session::tell`]).
    pub(crate) fn tell(&self, otherwise: &[usize]) -> Result<(), String> {
        let otherwise: Vec<String> = otherwise.iter().map(|&k| self.run.inputs[k].name.clone()).collect();
        self.session.tell(&self.run.told, &otherwise).map_err(|f| f.to_string())
    }

    /// Before it runs: the state words the open functions entering are made over
    /// ([`Run::gifts`]).
    pub(crate) fn give_open(&mut self, words: Vec<Vec<u32>>) {
        self.entering = words;
    }

    /// After it ran: the state words the open functions leaving are made over there
    /// ([`Run::opened`]).
    pub(crate) fn left_open(&self) -> &[Vec<u32>] {
        &self.left
    }

    /// Has a node there start over ([`Session::start_over`]).
    pub(crate) fn start_over(&self, node: &str) -> Result<(), String> {
        self.session.start_over(node)
    }

    /// Its inputs (by index) filling state there that started over since this was last asked.
    pub(crate) fn restarted(&self) -> Vec<usize> {
        let names = self.session.restarted();
        names.iter().filter_map(|n| self.run.inputs.iter().position(|i| i.name == *n)).collect()
    }
}

impl DynNode for Running {
    fn call(&mut self, _: usize, io: &mut Io) {
        let mut entering = self.entering.iter();
        let given = self.run.inputs.iter().enumerate().map(|(k, i)| {
            let words = match i.open {
                Some(_) => entering.next().cloned().unwrap_or_default(),
                None => io.value(k).map(i.port.stored.expect("checked: stored").upload).unwrap_or_default(),
            };
            ((i.name.clone(), i.element.clone(), words), i.port.changes.is_some())
        });
        let given = given.collect();
        // What this program requests of the system, any view of it, each view there requests.
        let asks = |view: &String| {
            let asked = crate::of_system::OF_SYSTEM.iter().map(|f| (f.name, f64::from(u8::from(self.requests.ask(f)))));
            asked.map(|(name, on)| (view.clone(), name.to_string(), on)).collect::<Vec<Knob>>()
        };
        let knobs = self.run.views.iter().flat_map(asks).collect();
        let shown = waiting(|| self.session.run(&self.run.told, given, knobs));
        let shown = shown.unwrap_or_else(|fault| match self.run.named(fault) {
            Fault::Lost(lost) => std::panic::resume_unwind(Box::new(lost)),
            Fault::Refused(why) => panic!("{why}"),
        });
        self.extents.clear();
        self.left.clear();
        for (k, o) in self.run.outputs.iter().enumerate() {
            let name = o.port.name;
            let Some(value) = shown.iter().find(|v| v.name == name) else {
                panic!("machine `{}` gives no output `{name}`", self.run.machine)
            };
            if o.open.is_some() {
                self.left.push(value.words.to_vec());
                self.extents.push(None);
                continue;
            }
            let parts = crate::parts::given(&o.port);
            if value.parts != parts {
                let said = |p: &[String]| if p.is_empty() { "no part".into() } else { p.join(", ") };
                panic!(
                    "the far side's `{name}` holds {} of its type, and the value here holds {}: they differ",
                    said(&value.parts),
                    said(&parts)
                );
            }
            let stored = o.port.stored.expect("checked: stored");
            io.outputs[k] = Some((stored.download)(&value.words, None, stored.held));
            self.extents.push(value.extent);
        }
    }

    fn extents(&self) -> Vec<Option<[u32; 2]>> {
        self.extents.clone()
    }

    fn read_over(&self, input: usize) -> Option<GridSize> {
        self.run.inputs[input].grid.as_ref()?.here
    }
}

/// The edges of a structure, by index, some machine's run of them being refused, and why.
type Again = (HashSet<usize>, Vec<Invalid>);

/// What `structure` asks a far machine's run to run more than once in a run of the program:
/// what its nodes give is read elsewhere, and something made of it goes back to them in the same
/// run (`runs`: each far run's id and machine; `at`: the far run of a node, by id; `in_run`:
/// whether an edge carries its value within the run it was made in). Refused, naming the machine and an edge on the way back, with the edges closing the way. A cycle of the structure itself is left
/// to be refused as one.
pub(crate) fn again<'g>(
    structure: &'g BuiltStructure,
    runs: &[(&'g str, &'g str)],
    at: impl Fn(&str) -> Option<&'g str>,
    in_run: impl Fn(&EdgeSpec) -> bool,
) -> Again {
    /// A far machine as one, or a node of this one.
    type At<'g> = (Option<&'g str>, &'g str);
    if runs.is_empty() {
        return Again::default();
    }
    let edges: Vec<(usize, &EdgeSpec, At, At)> = structure.edges.iter().enumerate().filter(|(_, e)| in_run(e)).map(|(k, e)| {
        let as_one = |id: &'g str| at(id).map_or((None, id), |m| (Some(m), ""));
        (k, e, as_one(e.from.node.as_str()), as_one(e.to.node.as_str()))
    }).collect();
    // What `from` leads to over `links`, itself only where they lead back to it.
    fn reached<'g>(from: At<'g>, links: &[(At<'g>, At<'g>)]) -> HashSet<At<'g>> {
        let (mut seen, mut todo) = (HashSet::new(), vec![from]);
        while let Some(x) = todo.pop() {
            todo.extend(links.iter().filter(|l| l.0 == x).map(|l| l.1).filter(|&y| seen.insert(y)));
        }
        seen
    }
    let (mut dropped, mut refused): Again = Again::default();
    // The machines on cycles of the structure itself.
    let mut left: HashSet<&str> = HashSet::new();
    loop {
        let links: Vec<(At, At)> =
            edges.iter().filter(|(k, _, a, b)| a != b && !dropped.contains(k)).map(|&(_, _, a, b)| (a, b)).collect();
        let back: Vec<(At, At)> = links.iter().map(|&(a, b)| (b, a)).collect();
        let machines = runs.iter().map(|r| (Some(r.0), ""));
        let mut machines = machines.filter(|m| !left.contains(m.0.expect("far")));
        let Some(first) = machines.find(|&m| reached(m, &links).contains(&m)) else {
            return (dropped, refused);
        };
        let round: HashSet<At> = reached(first, &links).intersection(&reached(first, &back)).copied().collect();
        // Among the nodes themselves, whether one is made of what itself gives.
        fn node(e: &EdgeSpec) -> (At<'_>, At<'_>) {
            ((None, &e.from.node), (None, &e.to.node))
        }
        let plain = edges.iter().filter(|(_, e, a, b)| !e.iterated && round.contains(a) && round.contains(b));
        let plain: Vec<(At, At)> = plain.map(|(_, e, ..)| node(e)).collect();
        if plain.iter().any(|&(x, _)| reached(x, &plain).contains(&x)) {
            left.extend(round.iter().filter_map(|x| x.0));
            continue;
        }
        // The machine given back what is made of its own; where none is, each waits for the others
        // and the first is said.
        let given_back = |m: &&&'g str| {
            let of = |id: &str| at(id) == Some(**m);
            let apart = edges.iter().filter(|(k, e, ..)| !dropped.contains(k) && !of(&e.from.node));
            let links: Vec<(At, At)> = apart.map(|(_, e, ..)| node(e)).collect();
            let out = edges.iter().filter(|(k, e, ..)| !dropped.contains(k) && of(&e.from.node) && !of(&e.to.node));
            out.flat_map(|(_, e, ..)| reached(node(e).1, &links)).any(|x| of(x.1))
        };
        let on: Vec<&str> = runs.iter().map(|r| r.0).filter(|m| round.contains(&(Some(*m), ""))).collect();
        let machine = on.iter().find(given_back).copied().unwrap_or(on[0]);
        let said = runs.iter().find(|r| r.0 == machine).map_or(machine, |r| r.1);
        let one = (Some(machine), "");
        let closing = edges.iter().filter(|(k, _, a, b)| a != b && (*a == one || *b == one) && !dropped.contains(k));
        let closing: Vec<_> = closing.filter(|(_, _, a, b)| round.contains(a) && round.contains(b)).collect();
        let (_, e, ..) = closing.iter().find(|(_, _, _, b)| *b == one).expect("a way back");
        refused.push(Invalid::new(structure.edge_said(e), format!(
            "machine `{said}` would have to run twice in one run (what it gives is read elsewhere, and what is \
             made of that goes back to it): not built; mark an edge late or asynchronous"
        )));
        dropped.extend(closing.iter().map(|(k, ..)| *k));
    }
}

#[cfg(test)]
mod tests {
    use crate::{Structure, structure::BuiltStructure};

    /// A program of two far machines, each naming a fallback here: two nodes on the one (one of
    /// them by the default unit), one on the other, one here; `lost`, on which unit what stood on
    /// that machine is written instead.
    fn program(lost: [bool; 2]) -> BuiltStructure {
        let s = Structure::default();
        let (here, spare) = (s.unit(&["dev"]).named("here"), s.unit(&["dev"]).named("spare"));
        let (a, b) = (s.unit(&["dev"]).named("a").on_machine("one"), s.unit(&["dev"]).named("b").on_machine("other"));
        s.default_unit(a);
        s.fallback("one", here);
        s.fallback("other", spare);
        let stood = |name: &str, on, instead, lost: bool| s.node("some").named(name).within(if lost { instead } else { on });
        let first = stood("first", a, here, lost[0]);
        // Placed nowhere, so on the default unit.
        let second = s.node("some").named("second");
        let second = if lost[0] { second.within(here) } else { second };
        second.read("in", first.out("out")).late();
        let third = stood("third", b, spare, lost[1]);
        third.read("in", second.out("out")).asynchronous();
        let fourth = s.node("some").named("fourth").within(spare);
        fourth.read("in", third.out("out"));
        s.output(fourth.out("out")).named("o");
        s.built().unwrap()
    }

    /// What stood on a machine lost stands on its fallback, as if written there; nothing else is
    /// another.
    #[test]
    fn a_structure_diverted_is_the_one_written_on_the_fallback() {
        let stated = program([false, false]);
        for lost in [[false, false], [true, false], [false, true], [true, true]] {
            let names = ["one", "other"].into_iter().zip(lost).filter(|l| l.1).map(|l| l.0);
            assert_eq!(super::diverted(&stated, names), program(lost), "{lost:?}");
        }
        assert_eq!(super::diverted(&stated, ["a machine naming none"]), stated);
    }
}
