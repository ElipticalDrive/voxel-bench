//! Far machines: units on another machine, run by the same program's worker process there, and
//! the edges between machines, each a gate with a real far end.
//!
//! A program names a far machine where it puts a unit on it ([`crate::structure::Unit::on_machine`]);
//! where that machine is, the run says ([`reach`]), as it gives device slots their hardware: no
//! component or structure holds an address. Compiled, the program runs the nodes of this machine's
//! units; a node on a far machine's unit is run there, and an edge from it to a node here is a
//! gate ([`crate::gate`]) whose far end is the far machine: its value crosses in its type's stored
//! form, in [`wire`](crate::wire) messages, as every gate's and every worker's do; the gates the
//! edge states stand after it, simulating what they simulate. An edge whose type has no stored
//! form is refused before anything runs, naming the edge and both machines, by the rule of gates.
//!
//! The far side is the same program's worker process started there ([`serve`]), holding the same
//! library: it listens (on 127.0.0.1 unless the person starting it gives another address), and
//! takes only a caller showing the key it was started with ([`Key`]: from a file or the
//! environment, never an argument, never printed or logged); before that it reads a bounded
//! number of bytes and nothing else. The caller names the machine it is to be (a name of the
//! program) and, per edge leaving it, the parts of its type the value holds here (what the
//! readers here read, [`crate::parts`]); the far side runs the nodes of that machine's units
//! only, each edge leaving them an output of its own asking those parts ([`cut`]; one of a type
//! of members an output per member held, `NAME.PART`, both ends naming it by one rule,
//! [`output_names`]), and states
//! what it runs (its cut, a line per unit, node and edge, and the library as far as the cut uses
//! it, the code of its components too as the build derived it, and the features the library was
//! built with, [`identity`]): a caller whose program puts other nodes there, whose components
//! there run other code, or whose library has other features, is refused before the first
//! value, naming the machine and what differs, both values (the unit, node or edge, the
//! component, the part of code it shares with others, or the features). A component whose code
//! the build did not derive (made in the process, neither shipped nor built from source through
//! the host) stands on no far machine: the caller's program and the far side are refused naming
//! its node ([`underived`]). It answers one
//! shot per run of the caller's side as a worker answers its parent; each value crossing states
//! the parts it holds, and the gate here refuses, by name, one holding other parts than its edge.
//! Nothing it receives names a path or a command.
//!
//! The connection to a machine is kept while a program holds it: a program compiled anew (a live
//! edit, a switch of features) whose nodes there are the same, asking the same parts, goes on
//! with it, the far side's nodes and their state kept.
//!
//! The far side dying, or the connection dropping, is the failure of the gates reading from it,
//! named with the machine and its address, as a worker's death is; the caller waits for nothing
//! beyond the read that finds it, and no time limit is built in.
//!
//! The connection is not encrypted: what crosses can be read on the way, the key included.
//!
//! A program naming no far machine pays nothing for this: no gate is added, nothing is
//! connected, no code made differs.
use std::{
    io::{self, Read as _},
    net::{SocketAddr, TcpListener, TcpStream},
    sync::{Arc, Mutex, PoisonError},
};

use crate::{
    Library, Program,
    structure::{Assembled, BuiltStructure, EdgeSpec, End},
    renderer::Unmade,
    wire::{In, Out},
    worker,
};

/// The most bytes a serving process reads of a caller before it showed the key: the key's
/// message.
const KEY_MOST: u64 = 4096;

/// A key a far side is started with and a caller shows. Its bytes are never printed.
#[derive(Clone, PartialEq, Eq)]
pub struct Key(Vec<u8>);

impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Key(not shown)")
    }
}

impl Key {
    /// The key held by the environment variable `var` (its bytes).
    pub fn from_env(var: &str) -> Result<Key, String> {
        let v = std::env::var_os(var).ok_or_else(|| format!("{var} is not set"))?;
        Key::of(v.into_encoded_bytes(), var)
    }

    /// The key held by the file at `path`, a line's end after it left out.
    pub fn from_file(path: &std::path::Path) -> Result<Key, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("the key file {}: {e}", path.display()))?;
        let mut bytes = bytes;
        while bytes.last().is_some_and(|b| *b == b'\n' || *b == b'\r') {
            bytes.pop();
        }
        Key::of(bytes, &format!("the key file {}", path.display()))
    }

    fn of(bytes: Vec<u8>, from: &str) -> Result<Key, String> {
        if bytes.is_empty() || bytes.len() as u64 > KEY_MOST - 8 {
            return Err(format!("{from}: a key is 1 to {} bytes", KEY_MOST - 8));
        }
        Ok(Key(bytes))
    }

    /// Whether `shown` is it, in a time that does not depend on where they differ.
    fn is(&self, shown: &[u8]) -> bool {
        let differ = self.0.iter().zip(shown).fold(0u8, |d, (a, b)| d | (a ^ b));
        differ == 0 && self.0.len() == shown.len()
    }
}

/// Where a far machine is, and the key it takes.
#[derive(Clone, Debug)]
pub struct Reach {
    /// Its serving process's address.
    pub address: SocketAddr,
    /// The key it was started with.
    pub key: Key,
}

/// The far machines of this run, by name.
static REACHED: Mutex<Vec<(String, Reach)>> = Mutex::new(vec![]);

/// The run's configuration: the far machine the program names `machine` is at `address`,
/// taking `key`. Said again, it is where it was said last.
pub fn reach(machine: &str, address: SocketAddr, key: Key) {
    let mut reached = REACHED.lock().unwrap_or_else(PoisonError::into_inner);
    reached.retain(|(m, _)| m != machine);
    reached.push((machine.into(), Reach { address, key }));
}

/// Where the far machine `machine` is, as the run said.
fn reached(machine: &str) -> Option<Reach> {
    let reached = REACHED.lock().unwrap_or_else(PoisonError::into_inner);
    reached.iter().find(|(m, _)| m == machine).map(|(_, r)| r.clone())
}

/// What the code of a library's parts is, as the build derives it (a library's, [`Library::code`]):
/// each part's digest by name (a part: a component's directory, an edge type's, a module the parts
/// share, the core, a program's source), per component, by name, the parts it runs, its own
/// first, the parts every program runs (the core, whose components too run there), and the
/// features the library was built with. Its texts as compared, two checkouts of the same source
/// agree on every machine, wherever they lie.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Code {
    /// Each part's digest, by name.
    pub parts: Vec<(String, String)>,
    /// Per component, by name, the parts it runs.
    pub runs: Vec<(String, Vec<String>)>,
    /// The parts every program runs.
    pub always: Vec<String>,
    /// The cargo features the library was built with, by name, sorted.
    pub features: Vec<String>,
}

impl Code {
    /// The code of parts `parts` (by name, each one's digest), components running `runs`, every
    /// program `always`, built with `features`.
    pub fn of(
        parts: &[(&str, &str)],
        runs: &[(&str, &[&str])],
        always: &[&str],
        features: &[&str],
    ) -> Code {
        let owned = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        Code {
            parts: parts.iter().map(|(p, d)| (p.to_string(), d.to_string())).collect(),
            runs: runs.iter().map(|(c, r)| (c.to_string(), owned(r))).collect(),
            always: owned(always),
            features: owned(features),
        }
    }

    /// The parts component `component` runs, where they are known.
    pub fn runs(&self, component: &str) -> Option<&[String]> {
        self.runs.iter().rev().find(|(c, _)| c == component).map(|(_, r)| &r[..])
    }

    /// The digest of part `part`, where it is known.
    pub fn digest(&self, part: &str) -> Option<&str> {
        self.parts.iter().find(|(p, _)| p == part).map(|(_, d)| d.as_str())
    }
}

/// What a far machine runs, as both ends of a far edge compare it: `cut` (a program's [`cut`]),
/// a line per unit, node, group, edge and output ([`cut_lines`]); per component it uses, by
/// name, the ports (name and type) and functions (name and APIs) the library declares of it,
/// and the parts of code it runs ([`Code`]); the features the library was built with; then the
/// digest of each of those parts. A line per item, so a difference is named by its line, both
/// values in it: a unit, a node's component or knob, an edge, a component, the features or a
/// part whose code differs; one the cut does not use is not in it.
pub fn identity(cut: &BuiltStructure, lib: &Library) -> String {
    let mut text = cut_lines(cut).join("\n");
    for name in used_components(cut) {
        text.push_str(&format!("\ncomponent {name}:"));
        let Some(c) = lib.component(name) else {
            text.push_str(" none");
            continue;
        };
        for (side, ports) in [("in", &c.inputs), ("out", &c.outputs)] {
            ports.iter().for_each(|p| text.push_str(&format!(" {side} {}: {}", p.name, p.ty_name)));
        }
        c.functions.iter().for_each(|f| text.push_str(&format!(" fn {} on {}", f.name, f.apis.join(", "))));
    }
    let features = &lib.code().features;
    let said = if features.is_empty() { "none".into() } else { features.join(" ") };
    text.push_str(&format!("\nthe library is built with the features {said}"));
    let mut parts: Vec<&str> = lib.code().always.iter().map(String::as_str).collect();
    for name in used_components(cut) {
        let runs = lib.code().runs(name);
        let said = runs.map_or("not derived by the build".into(), |r| r.join(" "));
        text.push_str(&format!("\ncomponent {name} runs the code of {said}"));
        parts.extend(runs.unwrap_or_default().iter().map(String::as_str));
    }
    parts.sort_unstable();
    parts.dedup();
    for part in parts {
        text.push_str(&format!("\nthe code of {part} is {}", lib.code().digest(part).unwrap_or("not derived")));
    }
    text
}

/// `cut` as [`identity`] writes it: a line per unit, node, group, edge and output, each with
/// everything it states but where its program said it (a source's path is where its checkout
/// lies), so the first line two cuts differ in names the part that differs. Every field is
/// named here, so one added to a structure is written or left out on purpose.
fn cut_lines(cut: &BuiltStructure) -> Vec<String> {
    let BuiltStructure {
        topology,
        inputs,
        nodes,
        groups,
        edges,
        outputs,
        without,
        held,
        asked,
        stated,
        gated,
        refused,
        checked,
        unoffered,
        places: _,
    } = cut;
    let knobs = |k: &[(String, f64)]| k.iter().map(|(n, v)| format!(" {n} {v}")).collect::<String>();
    let mut lines = vec![];
    for crate::UnitSpec { name, machine, devices, cores, driver, members, places: _ } in &topology.units {
        let mut line = format!("unit {name} on {machine} with {}", devices.join(" "));
        cores.iter().for_each(|c| line.push_str(&format!(", {c} cores")));
        driver.iter().for_each(|d| line.push_str(&format!(", driven by {d}")));
        if !members.is_empty() {
            line.push_str(&format!(", of the members {}", members.join(" ")));
        }
        lines.push(line);
    }
    lines.extend(topology.default.iter().map(|d| format!("the default unit {d}")));
    lines.extend(inputs.iter().map(|i| format!("input {} of {}, fields{}", i.name, i.ty, knobs(&i.fields))));
    for crate::structure::NodeSpec { id, component, knobs: set, unit, api, on, by, places: _ } in nodes {
        let mut line = format!("node {id} runs {component}");
        unit.iter().for_each(|u| line.push_str(&format!(" on unit {u}")));
        api.iter().for_each(|a| line.push_str(&format!(" in {a}")));
        if !on.is_empty() {
            line.push_str(&format!(" on the devices {}", on.join(" ")));
        }
        by.iter().for_each(|b| line.push_str(&format!(" by {b}")));
        if !set.is_empty() {
            line.push_str(&format!(", knobs{}", knobs(set)));
        }
        lines.push(line);
    }
    for crate::structure::GroupSpec { name, ty, members, places: _ } in groups {
        let members: Vec<String> = members.iter().map(|(m, end)| format!("{m} {end}")).collect();
        lines.push(format!("group {name} of {ty}: {}", members.join(", ")));
    }
    for EdgeSpec { from, to, fuse, iterated, late, asynchronous, knobs: set, gates, observe, places: _ } in edges {
        let mut line = format!("edge {from} -> {to}");
        fuse.iter().for_each(|f| line.push_str(if *f { ", fused" } else { ", apart" }));
        for (is, said) in [(iterated, ", iterated"), (late, ", late"), (asynchronous, ", asynchronous")] {
            if *is {
                line.push_str(said);
            }
        }
        if !set.is_empty() {
            line.push_str(&format!(", knobs{}", knobs(set)));
        }
        for crate::structure::GateSpec { knobs: k, places: _ } in gates {
            line.push_str(&format!(", a gate of knobs{}", knobs(k)));
        }
        observe.iter().for_each(|o| line.push_str(&format!(", observed as {o}")));
        lines.push(line);
    }
    lines.extend(outputs.iter().map(|(name, end)| format!("output {name} shows {end}")));
    lines.extend(asked.iter().map(|(name, parts)| format!("output {name} asks the parts {}", parts.join(" "))));
    // Set by the compiler, the system or the checks, never in a cut as made: written all the same.
    let set = [
        (!without.is_empty()).then(|| format!("without {without:?}")),
        (!held.is_empty()).then(|| format!("held {held:?}")),
        (!stated.is_empty()).then(|| format!("stated {stated:?}")),
        (!gated.is_empty()).then(|| format!("gated {gated:?}")),
        (!refused.is_empty()).then(|| format!("refused {refused:?}")),
        checked.then(|| "checked".to_string()),
        (!unoffered.is_empty()).then(|| format!("unoffered {unoffered:?}")),
    ];
    lines.extend(set.into_iter().flatten());
    lines
}

/// The nodes of the far machines of `structure` whose component the library has and the build
/// derived no code of (one made in the process, neither shipped nor built from source through
/// the host), each refused by name: what runs there could not be held to what runs here.
pub fn underived(structure: &BuiltStructure, lib: &Library) -> Vec<crate::Invalid> {
    let mut refused = vec![];
    for machine in structure.topology.far_machines() {
        let Ok(cut) = cut(structure, machine, &[]) else { continue };
        for n in cut.nodes.iter().filter(|n| lib.component(&n.component).is_some() && lib.code().runs(&n.component).is_none()) {
            refused.push(crate::Invalid::new(
                &n.id,
                format!(
                    "on machine `{machine}` it runs `{}`, whose code the build did not derive (a component made in \
                     this process): a component stands on a far machine only where its code is known, its program \
                     built from source through the host, or the component shipped in the library",
                    n.component
                ),
            ));
        }
    }
    refused
}

/// The components the nodes of `cut` are of, by name, sorted.
fn used_components(cut: &BuiltStructure) -> Vec<&str> {
    let mut used: Vec<&str> = cut.nodes.iter().map(|n| n.component.as_str()).collect();
    used.sort_unstable();
    used.dedup();
    used
}

/// Where what machine `machine` runs (`there`, its [`identity`]) and what this program puts
/// there (`here`) differ: their first lines that differ.
fn differs(machine: &str, there: &str, here: &str) -> String {
    let (mut a, mut b) = (there.lines(), here.lines());
    loop {
        match (a.next(), b.next()) {
            (Some(x), Some(y)) if x == y => continue,
            (x, y) => {
                let said = |l: Option<&str>| l.map_or("nothing".into(), |l| format!("`{}`", l.trim()));
                return format!(
                    "machine `{machine}` runs other than this program puts there: it has {} where this program has {}",
                    said(x),
                    said(y)
                );
            }
        }
    }
}

/// The name of the output the far side gives for edge `k` of `structure`, which leaves the nodes
/// of its machine: the edge as written, told apart from an earlier one between the same ends.
pub(crate) fn output_name(structure: &BuiltStructure, k: usize) -> String {
    let e = &structure.edges[k];
    let same = structure.edges[..k].iter().filter(|d| d.from == e.from && d.to == e.to).count();
    let shown = format!("{} -> {}", e.from, e.to);
    if same == 0 { shown } else { format!("{shown} ({})", same + 1) }
}

/// Per edge of `traced` (a structure with its members traced, [`crate::members`]; `split_of`, per
/// edge, the edge of `featured` it is made from), the name of the output a far side gives for
/// it where it leaves the far side's nodes, and the member it is: by one rule for both ends, the
/// name of the edge it is made from ([`output_name`] in `featured`, as the far side's structure has
/// it), and where it is the member `PART` of a type of members (its reader's port `PORT.PART`
/// where that edge's is `PORT`), `NAME.PART`, as the far side's output of that type stands as its
/// members held. A member's: (that name, (the whole's name, the member)).
pub(crate) fn output_names(featured: &BuiltStructure, traced: &BuiltStructure, split_of: &[usize]) -> Vec<OutputName> {
    let mut names = vec![];
    for (k, e) in traced.edges.iter().enumerate() {
        let Some(given) = split_of.get(k).and_then(|&j| Some((j, featured.edges.get(j)?))) else {
            names.push((output_name(traced, k), None));
            continue;
        };
        let whole = output_name(featured, given.0);
        match e.to.port.strip_prefix(given.1.to.port.as_str()).and_then(|p| p.strip_prefix('.')) {
            Some(part) => names.push((format!("{whole}.{part}"), Some((whole, part.to_string())))),
            None => names.push((whole, None)),
        }
    }
    names
}

/// The name of a far side's output, and where it is a member, the whole's and the member's
/// ([`output_names`]).
pub(crate) type OutputName = (String, Option<(String, String)>);

/// The machine of node `node` of `structure` (an input node's is this one).
pub(crate) fn machine_of<'g>(structure: &'g BuiltStructure, node: &str) -> &'g crate::Machine {
    static THIS: crate::Machine = crate::Machine::This;
    match structure.nodes.iter().find(|n| n.id == node) {
        Some(n) => structure.topology.machine_of(n),
        None => &THIS,
    }
}

/// `structure` as far machine `machine` runs it: the nodes of its units, those units on the machine
/// running it (this one, there), each edge between them, and an output for each edge leaving
/// them ([`output_name`]), asking the parts `asked` names for it (by output; one not named asks
/// every part). Its input nodes stand there by name and type alone, read by nothing, so that what
/// a view requests of the system ([`crate::of_system`]) is requested there too. Refused where it
/// has none of its units.
pub fn cut(structure: &BuiltStructure, machine: &str, asked: &[(String, Vec<String>)]) -> Result<BuiltStructure, String> {
    let ours = |id: &str| machine_of(structure, id).far() == Some(machine);
    let mut topology = structure.topology.clone();
    topology.units.retain(|u| structure.topology.machine(u).far() == Some(machine));
    if topology.units.is_empty() {
        return Err(format!("the program has no unit on machine `{machine}`"));
    }
    topology.units.iter_mut().for_each(|u| u.machine = crate::Machine::This);
    if topology.default.as_deref().is_some_and(|d| topology.unit(d).is_none()) {
        topology.default = None;
    }
    let edges: Vec<EdgeSpec> = structure.edges.iter().filter(|e| ours(&e.from.node) && ours(&e.to.node)).cloned().collect();
    let mut outputs = vec![];
    for (k, e) in structure.edges.iter().enumerate() {
        if ours(&e.from.node) && !ours(&e.to.node) {
            outputs.push((output_name(structure, k), e.from.clone()));
        }
    }
    let kept = |end: &End| ours(&end.node);
    Ok(BuiltStructure {
        topology,
        inputs: structure.inputs.iter().map(|i| crate::structure::InputSpec { fields: vec![], knobs: vec![], ..i.clone() }).collect(),
        nodes: structure.nodes.iter().filter(|n| ours(&n.id)).cloned().collect(),
        groups: structure.groups.iter().filter(|g| g.members.iter().all(|(_, m)| kept(m))).cloned().collect(),
        asked: asked.iter().filter(|(o, _)| outputs.iter().any(|(n, _)| n == o)).cloned().collect(),
        edges,
        outputs,
        places: structure.places.clone(),
        ..BuiltStructure::default()
    })
}

/// The caller's end of the connection to a far machine, shared by the gates reading from it in
/// every program holding it: one shot of the far side per run of the program running.
pub(crate) struct Session {
    machine: String,
    address: SocketAddr,
    state: Mutex<State>,
}

struct State {
    /// The connection; why there is none, once it failed.
    stream: Result<TcpStream, String>,
    /// The far side's outputs of its last shot.
    outputs: Vec<crate::compile::Output>,
    /// Those taken since.
    taken: Vec<String>,
    /// What it was told the views request of the system.
    told: Vec<crate::renderer::Knob>,
}

/// The connections to far machines some program holds: per machine, what it runs ([`identity`])
/// and the parts it is asked, the connection.
type Open = Vec<((String, String, Asked), std::sync::Weak<Session>)>;
static OPEN: Mutex<Open> = Mutex::new(vec![]);

/// Per output of a far machine, the parts of its type its value holds here, by name.
pub(crate) type Asked = Vec<(String, Vec<String>)>;

impl Session {
    /// The connection to far machine `machine` running `identity` (its [`cut`]'s, of this
    /// program), asked the parts `asked`: one a program holds already where there is one, else
    /// [`Session::open`].
    pub(crate) fn of(machine: &str, identity: &str, asked: &Asked) -> Result<Arc<Session>, String> {
        let key = (machine.to_string(), identity.to_string(), asked.clone());
        let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
        open.retain(|(_, s)| s.strong_count() > 0);
        if let Some(s) = open.iter().find(|(k, _)| *k == key).and_then(|(_, s)| s.upgrade()) {
            return Ok(s);
        }
        let s = Arc::new(Session::open(machine, identity, asked)?);
        open.push((key, Arc::downgrade(&s)));
        Ok(s)
    }

    /// Connects to far machine `machine`, as the run says where it is, shows it the key, asks
    /// the parts `asked`, and checks it runs what this program puts there (`identity`).
    fn open(machine: &str, identity: &str, asked: &Asked) -> Result<Session, String> {
        let Some(reach) = reached(machine) else {
            return Err(format!("the run says nowhere where machine `{machine}` is"));
        };
        let address = reach.address;
        let at = format!("machine `{machine}` at {address}");
        let failed = |e: io::Error| format!("{at}: {e}");
        let mut stream = TcpStream::connect(address).map_err(failed)?;
        stream.set_nodelay(true).map_err(failed)?;
        Out::new().bytes(&reach.key.0).send(&mut stream).map_err(failed)?;
        let mut m = In::receive(&mut stream).map_err(|e| format!("{at} refused the connection: {e}"))?;
        let (taken, said) = (m.u32().map_err(failed)?, m.str().map_err(failed)?);
        if taken == 0 {
            return Err(format!("{at} refused the connection: {said}"));
        }
        let mut m = Out::new().str(machine).u64(asked.len() as u64);
        for (output, parts) in asked {
            m = parts.iter().fold(m.str(output).u64(parts.len() as u64), |m, p| m.str(p));
        }
        m.send(&mut stream).map_err(failed)?;
        let mut m = In::receive(&mut stream).map_err(|e| format!("{at} refused the connection: {e}"))?;
        let (runs, said) = (m.u32().map_err(failed)?, m.str().map_err(failed)?);
        if runs == 0 {
            return Err(format!("{at} refused the connection: {said}"));
        }
        if said != identity {
            return Err(format!("{at}: {}", differs(machine, &said, identity)));
        }
        let state = State { stream: Ok(stream), outputs: vec![], taken: vec![], told: vec![] };
        Ok(Session { machine: machine.into(), address, state: Mutex::new(state) })
    }

    /// The far side's output `name` this run: a shot asked of it where this run took none yet,
    /// told what of `requests` it was not told before.
    pub(crate) fn value(&self, name: &str, requests: &crate::of_system::Requests) -> Result<crate::compile::Output, String> {
        let at = format!("machine `{}` at {}", self.machine, self.address);
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let state = &mut *state;
        if state.outputs.is_empty() || state.taken.iter().any(|t| t == name) {
            let stream = state.stream.as_mut().map_err(|e| e.clone())?;
            let mut asked = requests.knobs();
            let news: Vec<_> = asked.iter().filter(|k| !state.told.contains(k)).cloned().collect();
            match shoot(stream, &news) {
                Ok(Ok(outputs)) => {
                    std::mem::swap(&mut state.told, &mut asked);
                    state.outputs = outputs;
                    state.taken.clear();
                }
                Ok(Err(f)) => return Err(format!("{at}: {}: {}", f.at, f.reason)),
                Err(e) => {
                    let lost = format!("{at}: the connection failed ({e}): the far side ended or is cut off");
                    state.stream = Err(lost.clone());
                    return Err(lost);
                }
            }
        }
        state.taken.push(name.into());
        let found = state.outputs.iter().find(|o| o.name == name);
        found.cloned().ok_or_else(|| format!("{at} gives no output `{name}`"))
    }
}

/// One shot asked of a far side, `knobs` set first: its outputs, or its failure, a knob it
/// refuses one.
fn shoot(stream: &mut TcpStream, knobs: &[crate::renderer::Knob]) -> io::Result<Result<Vec<crate::compile::Output>, crate::compile::Failure>> {
    worker::asking(knobs, &[], true).send(stream)?;
    // What it set first, then the shot.
    let mut set = In::receive(stream)?;
    if set.u32()? != 0 {
        worker::knobs_in(&mut set)?;
        worker::list(&mut set, In::u32)?;
    }
    let mut m = In::receive(stream)?;
    Ok(worker::answered(&mut m)?.and_then(|shot| match shot.refused.is_empty() {
        true => shot.outputs,
        false => Err(crate::compile::Failure { at: "its knobs".into(), reason: shot.refused.join("; ") }),
    }))
}

/// Serves as far machine for callers of the same program: listens on `address` (127.0.0.1 and a
/// port the system takes, where `None`), says on the standard output where it listens (the
/// address alone), and serves each caller showing `key` on a thread of its own: its program is
/// the structure `build` builds, as the machine the caller names runs it ([`cut`]), compiled by
/// `compile`. An error only if it cannot listen or build.
pub fn serve<E: Into<Unmade>>(
    address: Option<SocketAddr>,
    key: Key,
    build: impl Fn() -> Result<Assembled, String> + Send + Sync + 'static,
    compile: impl Fn(&Assembled) -> Result<Program, E> + Send + Sync + 'static,
) -> Result<(), String> {
    let address = address.unwrap_or_else(|| SocketAddr::from(([127, 0, 0, 1], 0)));
    let listener = TcpListener::bind(address).map_err(|e| format!("cannot listen on {address}: {e}"))?;
    let at = listener.local_addr().map_err(|e| format!("cannot listen on {address}: {e}"))?;
    let built = Arc::new(build()?);
    let unknown = underived(&built.structure, &built.library);
    if !unknown.is_empty() {
        return Err(unknown.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n"));
    }
    println!("far machine listening on {at}");
    let compile = Arc::new(compile);
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let (key, built, compile) = (key.clone(), built.clone(), compile.clone());
        let _ = std::thread::Builder::new().name("far caller".into()).spawn(move || {
            caller(stream, &key, built, move |a| compile(a).map_err(Into::into));
        });
    }
    Ok(())
}

/// One caller: its key checked, reading no more than [`KEY_MOST`] bytes before; told what this
/// side runs as the machine it names, asked the parts it asks ([`cut`], [`identity`]); then
/// served so.
fn caller(
    mut stream: TcpStream,
    key: &Key,
    built: Arc<Assembled>,
    compile: impl Fn(&Assembled) -> Result<Program, Unmade> + Send + 'static,
) {
    let _ = stream.set_nodelay(true);
    let shown = shown_key(&mut stream);
    if !shown.as_deref().is_some_and(|s| key.is(s)) {
        let _ = Out::new().u32(0).str("the key shown is not the one it was started with").send(&mut stream);
        return;
    }
    if Out::new().u32(1).str("").send(&mut stream).is_err() {
        return;
    }
    let asking = |m: &mut In| -> io::Result<(String, Asked)> {
        let machine = m.str()?;
        let asked = (0..m.u64()?).map(|_| Ok((m.str()?, (0..m.u64()?).map(|_| m.str()).collect::<io::Result<_>>()?))).collect::<io::Result<_>>()?;
        Ok((machine, asked))
    };
    let Ok((machine, asked)) = In::receive(&mut stream).and_then(|mut m| asking(&mut m)) else {
        return;
    };
    let structure = match cut(&built.structure, &machine, &asked) {
        Ok(structure) => structure,
        Err(e) => {
            let _ = Out::new().u32(0).str(&e).send(&mut stream);
            return;
        }
    };
    let ran = identity(&cut(&built.structure, &machine, &[]).expect("cut above"), &built.library);
    if Out::new().u32(1).str(&ran).send(&mut stream).is_err() {
        return;
    }
    let made = move |_: &str| -> Result<Program, Unmade> {
        compile(&Assembled { structure: structure.clone(), library: built.library.clone(), own: built.own.clone() })
    };
    worker::answer(stream, &worker::Built::default(), machine, made);
}

/// The key a caller's first message shows: its length read, and the rest only where it ends
/// within [`KEY_MOST`] bytes; `None` where it does not, or is no key's message.
fn shown_key(stream: &mut TcpStream) -> Option<Vec<u8>> {
    let mut len = [0; 8];
    stream.read_exact(&mut len).ok()?;
    let n = u64::from_le_bytes(len);
    if n > KEY_MOST - 8 {
        return None;
    }
    let mut message = len.to_vec();
    stream.take(n).read_to_end(&mut message).ok()?;
    In::receive(&mut &message[..]).ok()?.bytes().ok()
}
