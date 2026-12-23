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
//! number of bytes and nothing else. It then states what it was built from (the identity of the
//! program's structure and of the library's names, [`identity`]); a caller built from another is
//! refused by name. The caller names the machine it is to be (a name of the program), and the far
//! side runs the nodes of that machine's units only, each edge leaving them an output of its own
//! ([`cut`]), answering one shot per run of the caller's side as a worker answers its parent.
//! Nothing it receives names a path or a command.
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
    graph::{EdgeSpec, End, Graph},
    renderer::Unmade,
    structure::Assembled,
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

/// What a program is built from, as both ends of a far edge compare it: the identity of its
/// structure's text and of its library's components and APIs by name.
pub fn identity(graph: &Graph, lib: &Library) -> String {
    let mut text = graph.to_string();
    for (name, _) in lib.components() {
        text.push_str("\ncomponent ");
        text.push_str(name);
    }
    for (name, _) in lib.apis() {
        text.push_str("\napi ");
        text.push_str(name);
    }
    crate::speed::identity(&text)
}

/// The name of the output the far side gives for edge `k` of `graph`, which leaves the nodes
/// of its machine: the edge as written, told apart from an earlier one between the same ends.
pub(crate) fn output_name(graph: &Graph, k: usize) -> String {
    let e = &graph.edges[k];
    let same = graph.edges[..k].iter().filter(|d| d.from == e.from && d.to == e.to).count();
    let shown = format!("{} -> {}", e.from, e.to);
    if same == 0 { shown } else { format!("{shown} ({})", same + 1) }
}

/// The machine of node `node` of `graph` (an input node's is this one).
pub(crate) fn machine_of<'g>(graph: &'g Graph, node: &str) -> &'g crate::Machine {
    static THIS: crate::Machine = crate::Machine::This;
    match graph.nodes.iter().find(|n| n.id == node) {
        Some(n) => graph.topology.machine_of(n),
        None => &THIS,
    }
}

/// `graph` as far machine `machine` runs it: the nodes of its units, those units on the machine
/// running it (this one, there), each edge between them, and an output for each edge leaving
/// them ([`output_name`]). Refused where it has none of its units.
pub fn cut(graph: &Graph, machine: &str) -> Result<Graph, String> {
    let ours = |id: &str| machine_of(graph, id).far() == Some(machine);
    let mut topology = graph.topology.clone();
    topology.units.retain(|u| u.machine.far() == Some(machine));
    if topology.units.is_empty() {
        return Err(format!("the program has no unit on machine `{machine}`"));
    }
    topology.units.iter_mut().for_each(|u| u.machine = crate::Machine::This);
    if topology.default.as_deref().is_some_and(|d| topology.unit(d).is_none()) {
        topology.default = None;
    }
    let edges: Vec<EdgeSpec> = graph.edges.iter().filter(|e| ours(&e.from.node) && ours(&e.to.node)).cloned().collect();
    let mut outputs = vec![];
    for (k, e) in graph.edges.iter().enumerate() {
        if ours(&e.from.node) && !ours(&e.to.node) {
            outputs.push((output_name(graph, k), e.from.clone()));
        }
    }
    let kept = |end: &End| ours(&end.node);
    Ok(Graph {
        topology,
        inputs: vec![],
        nodes: graph.nodes.iter().filter(|n| ours(&n.id)).cloned().collect(),
        groups: graph.groups.iter().filter(|g| g.members.iter().all(|(_, m)| kept(m))).cloned().collect(),
        edges,
        outputs,
        places: graph.places.clone(),
        ..Graph::default()
    })
}

/// The caller's end of the connection to a far machine, shared by the gates reading from it in
/// one program: one shot of the far side per run of this one.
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
}

impl Session {
    /// Connects to far machine `machine`, as the run says where it is, shows it the key, and
    /// checks it was built from what this program was (`identity`).
    pub(crate) fn open(machine: &str, identity: &str) -> Result<Session, String> {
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
        if said != identity {
            return Err(format!(
                "{at} runs a program built from {said}, and this one is built from {identity}: they differ"
            ));
        }
        Out::new().str(machine).send(&mut stream).map_err(failed)?;
        let state = State { stream: Ok(stream), outputs: vec![], taken: vec![] };
        Ok(Session { machine: machine.into(), address, state: Mutex::new(state) })
    }

    /// The words of the far side's output `name` this run: a shot asked of it where this run
    /// took none yet.
    pub(crate) fn value(&self, name: &str) -> Result<Arc<[u32]>, String> {
        let at = format!("machine `{}` at {}", self.machine, self.address);
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let state = &mut *state;
        if state.outputs.is_empty() || state.taken.iter().any(|t| t == name) {
            let stream = state.stream.as_mut().map_err(|e| e.clone())?;
            match shoot(stream) {
                Ok(Ok(outputs)) => {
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
        found.map(|o| o.words.clone()).ok_or_else(|| format!("{at} gives no output `{name}`"))
    }
}

/// One shot asked of a far side: its outputs, or its failure.
fn shoot(stream: &mut TcpStream) -> io::Result<Result<Vec<crate::compile::Output>, crate::compile::Failure>> {
    worker::asking(&[], &[], true).send(stream)?;
    // What it set first, then the shot.
    let mut set = In::receive(stream)?;
    if set.u32()? != 0 {
        worker::knobs_in(&mut set)?;
        worker::list(&mut set, In::u32)?;
    }
    let mut m = In::receive(stream)?;
    Ok(worker::answered(&mut m)?.and_then(|shot| shot.outputs))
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
    let built = build()?;
    let identity = identity(&built.graph, &built.library);
    println!("far machine listening on {at}");
    let built = Arc::new(built);
    let compile = Arc::new(compile);
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let (key, identity, built, compile) = (key.clone(), identity.clone(), built.clone(), compile.clone());
        let _ = std::thread::Builder::new().name("far caller".into()).spawn(move || {
            caller(stream, &key, &identity, built, move |a| compile(a).map_err(Into::into));
        });
    }
    Ok(())
}

/// One caller: its key checked, reading no more than [`KEY_MOST`] bytes before; told what this
/// side is built from; then served as the machine it names.
fn caller(
    mut stream: TcpStream,
    key: &Key,
    identity: &str,
    built: Arc<Assembled>,
    compile: impl Fn(&Assembled) -> Result<Program, Unmade> + Send + 'static,
) {
    let _ = stream.set_nodelay(true);
    let shown = shown_key(&mut stream);
    if !shown.as_deref().is_some_and(|s| key.is(s)) {
        let _ = Out::new().u32(0).str("the key shown is not the one it was started with").send(&mut stream);
        return;
    }
    if Out::new().u32(1).str(identity).send(&mut stream).is_err() {
        return;
    }
    let Ok(machine) = In::receive(&mut stream).and_then(|mut m| m.str()) else {
        return;
    };
    let made = move |machine: &str| -> Result<Program, Unmade> {
        let graph = cut(&built.graph, machine)?;
        compile(&Assembled { graph, library: built.library.clone(), own: built.own.clone() })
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
