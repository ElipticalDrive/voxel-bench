//! Gates: a simulated gap for data, placed on an edge (`edge A.x -> B.y gate latency=20`).
//!
//! What crosses a gate is serialized and goes through the network stack itself: the value is
//! taken through its type's stored form, its bytes cut into pieces and sent by a local sender
//! over a real loopback connection to the bench's own relay, which sends them on over another
//! to a local receiver, which rebuilds the value from the bytes that arrive. The relay holds
//! each piece back by the gate's latency and paces the pieces by its bandwidth, as a link of
//! that speed would; it needs no rights of any kind. Serializing and sending are part of what
//! the gate costs. One code for every type with a stored form; nothing per type, per
//! component or per pair.
//!
//! The connections are streams (TCP), not datagrams: over loopback, datagrams are dropped
//! when a socket's buffer fills, which would be loss nobody asked for. Each piece is sent as
//! one message saying which value it belongs to and where its bytes go, so the relay can later
//! drop a piece as a lossy link would and the receiver knows which pieces of a value arrived;
//! after a value's pieces its closing message says how many pieces and bytes it has (and, of a
//! value in several parts, the parts' lengths). The
//! relay drops a share of the pieces (knob `loss`), deciding each by a generator seeded by the
//! knob `seed`, the value's number, the round it is sent in and its index, so the same pieces
//! are lost every run; it never drops a closing message or a notice (a value's lengths
//! travel reliably, as a header would). Without `resend` the receiver rebuilds the value with
//! zeros where pieces are missing (a value none of whose pieces arrived is all zeros of its
//! length) and hands it on: whatever the type's decoding makes of those bytes runs, and a
//! decoding or a reader failing on them fails as any node does; nothing per type guards it.
//! With `resend` the receiver sends the sender a notice of the missing pieces back through the
//! relay (held back by the latency too) and the sender sends them again in a new round, until
//! all arrived: the value complete, late.
//!
//! A gate stands in the compiled program as a node of the system's own on its edge (never
//! fused away), its one function, once a run, carrying the value across. Several gates on an
//! edge are passed in turn. A gate keeps its edge's timing: on a plain edge the run waits
//! for what crosses (the latency is added to the run, each gate's in turn); on an edge from
//! the previous run the value crosses within the run it was made in and is read in the
//! next; on an asynchronous edge the gate is passed in the producer, the reader never waiting.
//! A gate and the node it feeds are together an asynchronous node with an asynchronous input:
//! on an asynchronous edge, whatever its source (an input node the caller sets, a node of the
//! caller's part or of a producer, open functions), the source's values reach the first gate over
//! an asynchronous edge with the edge's knobs, so its part never waits for the gates, and each
//! value waits its turn as ungated (as many as `waiting` lets; the caller's and its part's
//! newest replacing the oldest, counted; a producer waiting for room), crosses once, in order,
//! and goes on to its node; the gates run only on a value arriving ([`crate::asynchronous`]).
//! [`crate::Options::gates_async`] makes a gated plain edge asynchronous where its input
//! takes such edges; the edge report says which it changed and which it could not, and why.
//!
//! An edge carrying open functions is gated like any other: what crosses is the state they
//! run over, the words of their node and of every node they call, then the stored words of
//! each value they read, once (the same sequence an asynchronous edge hands between programs),
//! and the far side makes those nodes again, their open functions only, over the words that
//! arrived, each value given to them as it crossed, which its readers then call. Lost pieces
//! leave zeros in those words as in any others. A gate on an edge carrying a type with no stored
//! form is a type mismatch: nothing of such a value can be sent as bytes.
//!
//! In a check's structure a gate may instead be a run behind or stand still ([`GateSpec::holds`]): it
//! has no link, and hands on what reached it the run before (in its first run what reaches it
//! then), or in its second, stored values and open functions alike.
//!
//! What a far machine runs stands among the gates as one node of the system's own
//! ([`crate::far`]): an edge from or to a node there is one from or to that node, the gates it
//! states on it as on any other.
use std::{
    io::{self, BufReader, BufWriter, Read as _, Write as _},
    net::{Shutdown, TcpListener, TcpStream},
    cell::RefCell,
    collections::HashSet,
    sync::{
        Arc, Condvar, Mutex, Weak,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

use crate::{
    Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Library, Mode, Port, Read, Spacing, Stored,
    compile::{EdgeShown, Invalid},
    far::{Run, StatedBy, There, Written, machine_of},
    structure::{EdgeSpec, End, GateSpec, Kept, BuiltStructure, NodeSpec, Through},
    model::{Out, Write},
    scheduler::waiting,
    wire,
};

/// The knobs a gate has.
pub const KNOBS: &[KnobDecl] = &[
    KnobDecl {
        name: "latency",
        default: Some(0.0),
        doc: "how long each piece is held back, in milliseconds",
        range: Some((0.0, 1000.0)),
        ..KnobDecl::NONE
    },
    KnobDecl {
        name: "bandwidth",
        default: Some(0.0),
        doc: "how fast the link carries bytes, in megabytes (10^6 bytes) per second; 0: unlimited",
        range: Some((0.0, 1000.0)),
        ..KnobDecl::NONE
    },
    KnobDecl {
        name: "piece",
        default: Some(1400.0),
        doc: "the most bytes of a value one piece carries (a whole number from 1)",
        range: Some((1.0, 65536.0)),
        step: 1.0,
        spacing: Spacing::Logarithmic,
        ..KnobDecl::NONE
    },
    KnobDecl {
        name: "loss",
        default: Some(0.0),
        doc: "the share of pieces the relay drops, from 0 to 1",
        range: Some((0.0, 1.0)),
        ..KnobDecl::NONE
    },
    KnobDecl {
        name: "seed",
        default: Some(0.0),
        doc: "the seed of the generator deciding which pieces are dropped (a whole number from 0)",
        range: Some((0.0, 255.0)),
        step: 1.0,
        ..KnobDecl::NONE
    },
    KnobDecl {
        name: "resend",
        default: Some(0.0),
        doc: "1: a dropped piece is sent again on the receiver's notice, arriving late; 0: it leaves zeros",
        modes: &[Mode { value: 0.0, name: "off" }, Mode { value: 1.0, name: "on" }],
        ..KnobDecl::NONE
    },
];

/// What the relays of a program's gates have done so far, its producers' and its programs
/// compiled anew included ([`Program::traffic`](crate::Program::traffic)).
#[derive(Debug, Default)]
pub struct Traffic {
    taken: AtomicU64,
    relayed: AtomicU64,
    dropped: AtomicU64,
}

impl Traffic {
    /// Bytes taken in from the senders: what entered the relays, whether passed on yet or not.
    pub fn taken(&self) -> u64 {
        self.taken.load(Ordering::SeqCst)
    }

    /// Bytes passed on, headers of the pieces included.
    pub fn relayed(&self) -> u64 {
        self.relayed.load(Ordering::SeqCst)
    }

    /// Pieces dropped.
    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::SeqCst)
    }
}

/// What a gate on an edge does to what crosses it.
#[derive(Clone, Copy, Debug)]
enum Does {
    /// It sends it over a link of this setting.
    Send(Setting),
    /// It keeps it ([`GateSpec::holds`]).
    Hold(Kept),
}

impl Does {
    fn of(gate: &GateSpec) -> Result<Does, String> {
        gate.holds.map_or_else(|| Setting::of(gate).map(Does::Send), |h| Ok(Does::Hold(h)))
    }
}

impl std::fmt::Display for Does {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Does::Send(setting) => setting.fmt(f),
            Does::Hold(holds) => write!(f, "gate {holds}"),
        }
    }
}

/// A gate's knobs, as what it acts on.
#[derive(Clone, Copy, Debug)]
struct Setting {
    latency: Duration,
    /// `None`: unlimited.
    bytes_per_second: Option<f64>,
    piece: usize,
    loss: f64,
    seed: u64,
    resend: bool,
}

impl Setting {
    fn of(gate: &GateSpec) -> Result<Setting, String> {
        for (name, _) in &gate.knobs {
            if !KNOBS.iter().any(|k| k.name == name) {
                let has: Vec<_> = KNOBS.iter().map(|k| k.name).collect();
                return Err(format!("a gate has no knob `{name}` (it has {})", has.join(", ")));
            }
        }
        let knob = |n| gate.knob(n).expect("declared");
        let (latency, bandwidth, piece) = (knob("latency"), knob("bandwidth"), knob("piece"));
        let (loss, seed, resend) = (knob("loss"), knob("seed"), knob("resend"));
        if !(latency.is_finite() && latency >= 0.0) {
            return Err(format!("a gate's `latency` is milliseconds from 0, not {latency}"));
        }
        if !(bandwidth.is_finite() && bandwidth >= 0.0) {
            return Err(format!(
                "a gate's `bandwidth` is megabytes per second from 0 (0: unlimited), not {bandwidth}"
            ));
        }
        if !(piece >= 1.0 && piece <= u32::MAX as f64) {
            return Err(format!("a gate's `piece` is a whole number of bytes from 1, not {piece}"));
        }
        if !(0.0..=1.0).contains(&loss) {
            return Err(format!("a gate's `loss` is a share from 0 to 1, not {loss}"));
        }
        if !(seed >= 0.0 && seed <= (1u64 << 53) as f64) {
            return Err(format!("a gate's `seed` is a whole number from 0, not {seed}"));
        }
        if resend != 0.0 && resend != 1.0 {
            return Err(format!("a gate's `resend` is 0 or 1, not {resend}"));
        }
        if resend == 1.0 && loss == 1.0 {
            return Err("a gate resending with `loss=1` never delivers a value".into());
        }
        Ok(Setting {
            latency: Duration::from_secs_f64(latency / 1e3),
            bytes_per_second: (bandwidth > 0.0).then_some(bandwidth * 1e6),
            piece: piece as usize,
            loss,
            seed: seed as u64,
            resend: resend == 1.0,
        })
    }
}

impl std::fmt::Display for Setting {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "gate latency={} ms bandwidth=", self.latency.as_secs_f64() * 1e3)?;
        match self.bytes_per_second {
            Some(b) => write!(f, "{} MB/s", b / 1e6)?,
            None => write!(f, "unlimited")?,
        }
        write!(f, " piece={} bytes loss={} seed={} resend={}", self.piece, self.loss, self.seed, u8::from(self.resend))
    }
}

/// A gate as the compiler sees it: the system's node standing on its edge, or in the place of a
/// far machine's nodes.
#[derive(Clone)]
pub(crate) struct Gate {
    pub(crate) node: String,
    crosses: Crosses,
    /// Where its relay counts what it does: the program's ([`Expanded::sharing`]).
    traffic: Arc<Traffic>,
    /// What the program's views request of the system, told to a far machine.
    requests: Arc<crate::of_system::Requests>,
}

/// What a gate's node carries its values over.
#[derive(Clone)]
enum Crosses {
    /// Its one edge: the bench's own relay there, or what it holds.
    Edge {
        port: Box<Port>,
        how: Out,
        does: Does,
        /// It carries open functions: their state's words cross, made again past it.
        open: bool,
    },
    /// The connection to a far machine, whose nodes run between what enters and what leaves.
    Far(Box<Run>),
}

/// The id of node `id` made again on the far side of gate `gate`, over the state words that
/// crossed it.
pub(crate) fn across(id: &str, gate: &str) -> String {
    format!("{id} across {gate}")
}

/// Made only by the system, from a [`Gate`].
fn made_by_the_system(_: &crate::Knobs) -> Box<dyn DynNode> {
    unreachable!("a gate's node is made by the system")
}

impl Gate {
    /// Whether it carries open functions.
    pub(crate) fn open(&self) -> bool {
        matches!(self.crosses, Crosses::Edge { open: true, .. })
    }

    /// What it runs on a far machine, where it is no gate on an edge.
    pub(crate) fn far(&self) -> Option<&Run> {
        match &self.crosses {
            Crosses::Far(run) => Some(run),
            Crosses::Edge { .. } => None,
        }
    }

    /// [`Gate::far`], to connect it.
    pub(crate) fn far_mut(&mut self) -> Option<&mut Run> {
        match &mut self.crosses {
            Crosses::Far(run) => Some(run),
            Crosses::Edge { .. } => None,
        }
    }

    /// Its declaration: the edge's type in and out, one function once a run reading the
    /// whole value and writing it whole, with no code of its own, so run by any native API.
    pub(crate) fn component(&self, lib: &Library) -> Component {
        let (port, how, open) = match &self.crosses {
            Crosses::Edge { port, how, open, .. } => (port, *how, *open),
            Crosses::Far(run) => return run.component(lib),
        };
        // Its input takes an asynchronous edge: a gate and the node it feeds are together an
        // asynchronous node with an asynchronous input.
        let port = Port {
            within: vec![],
            offers: vec![],
            uses: vec![],
            asynchronous: true,
            ..(**port).clone()
        };
        let apis: Vec<&'static str> = lib.apis().iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect();
        if open {
            // Open functions: `cross` carries the words of the nodes they are made over (the
            // program gives and takes them, see `Program::cross_closure`) and holds what
            // arrived; the nodes made again over those stand for its open function, which is
            // never called.
            return Component {
                inputs: vec![port.clone()],
                outputs: vec![port.handed_on()],
                functions: vec![
                    FnDecl { writes: vec![Write::State], apis: apis.clone(), pure: false, ..FnDecl::new("cross", Domain::Once) },
                    FnDecl {
                        reads: vec![Read::State],
                        writes: vec![Write::Output { port: 0, how: Out::Callable }],
                        apis,
                        ..FnDecl::new("crossed", Domain::Open)
                    },
                ],
                ..Component::new(
                    "Carries the state of open functions across a gate.",
                    crate::node_maker(made_by_the_system),
                )
            };
        }
        Component {
            inputs: vec![port.clone()],
            outputs: vec![port.handed_on()],
            functions: vec![FnDecl {
                reads: vec![Read::Input {
                    input: 0,
                    how: Access::AtAny,
                }],
                writes: vec![Write::Output { port: 0, how }],
                apis,
                pure: false,
                ..FnDecl::new("cross", Domain::Once)
            }],
            ..Component::new(
                "Carries a value across a gate.",
                crate::node_maker(made_by_the_system),
            )
        }
    }

    /// Its node: the connections opened, the relay running.
    pub(crate) fn crossing(&self) -> Result<Box<dyn DynNode>, String> {
        let (port, does, open) = match &self.crosses {
            Crosses::Edge { port, does, open, .. } => (port, *does, *open),
            Crosses::Far(run) => return Ok(run.running(&self.requests)),
        };
        let link = match does {
            Does::Send(setting) => Over::Link(Box::new(
                Link::open(setting, &self.traffic).map_err(|e| format!("its connections could not be opened: {e}"))?,
            )),
            Does::Hold(Kept::Behind) => Over::Run(None),
            Does::Hold(Kept::Still) => Over::Still(Box::new(Still {
                changes: port.changes.is_some(),
                number: port.numbered.and_then(|n| port.stored?.fields.iter().find(|f| f.name == n)).map(|f| f.word),
                ..Still::default()
            })),
        };
        if open {
            return Ok(Box::new(OpenGate { link, layout: vec![], words: vec![] }));
        }
        Ok(Box::new(ValueGate {
            stored: port.stored.expect("checked: stored"),
            link,
        }))
    }
}

/// A structure with each gate stood on its edge as a node ([`BuiltStructure::gated`] says which),
/// and how to say what became of it.
pub(crate) struct Expanded {
    pub(crate) structure: BuiltStructure,
    pub(crate) gates: Vec<Gate>,
    /// Per edge of the structure given, the edge into its input here (an index; several entering a
    /// far machine as one value have one); `Err`: why there is none, as its report says.
    last: Vec<Result<usize, String>>,
    /// The gated ones.
    edges: Vec<Gated>,
    /// Per edge of the structure given, as written.
    given: Vec<String>,
    /// Per node of a far machine, the node standing for what that machine runs.
    away: Vec<(String, String)>,
}

/// A gated edge: its index in the structure given, its gates as shown, whether it was forced
/// asynchronous.
struct Gated {
    of: usize,
    gates: Vec<String>,
    forced: Option<Result<(), String>>,
}

fn invalid(at: impl ToString, reason: impl ToString) -> Invalid {
    Invalid::new(at, reason)
}

/// The run of id `run` among `runs`.
fn run_of<'r>(runs: &'r mut [Run], run: &str) -> &'r mut Run {
    runs.iter_mut().find(|r| r.node() == run).expect("a run of each section of a far machine")
}

/// The far run of `there` node `id` of `structure` is of, by its id.
fn far_of<'g>(structure: &'g BuiltStructure, there: &'g [There], inputs: &[crate::input::Input], id: &str) -> Option<&'g str> {
    let m = machine_of(structure, id).far().filter(|_| !inputs.iter().any(|i| i.node == id))?;
    let of = || there.iter().filter(|t| t.machine() == m);
    of().find(|t| t.has(id)).or_else(|| of().next()).map(There::label)
}

/// The machine of the far run of id `run` among `there`.
fn machine_at<'g>(there: &'g [There], run: &str) -> &'g str {
    there.iter().find(|t| t.label() == run).map_or("", There::machine)
}

/// The far runs of `structure` whose values something here is made of (`far`: the far run of a
/// node, by its id).
fn read_here<'g>(structure: &'g BuiltStructure, far: &impl Fn(&str) -> Option<&'g str>) -> HashSet<&'g str> {
    // Whoever observes an edge reads its value here, wherever its ends run.
    let observed = structure.edges.iter().filter(|e| e.observe.is_some()).map(|e| &e.to);
    let mut read: HashSet<&str> =
        structure.outputs.iter().map(|(_, end)| end).chain(observed).filter_map(|end| far(&end.node)).collect();
    loop {
        let before = read.len();
        for e in &structure.edges {
            if let Some(m) = far(&e.from.node)
                && far(&e.to.node).is_none_or(|to| to != m && read.contains(to))
            {
                read.insert(m);
            }
        }
        if read.len() == before {
            return read;
        }
    }
}

/// `structure` with every gate a node of its own on its edge: `A.x -> B.y gate gate` becomes
/// `A.x -> g1`, `g1 -> g2` (in this run) and `g2 -> B.y` (the edge's own timing). With
/// `force`, a gated plain edge into an input taking asynchronous edges becomes one. And what is
/// refused, the checks after it going on: an edge refused, here or before
/// ([`BuiltStructure::refused`](field@BuiltStructure::refused)), stays without its gates.
///
/// What `there` says each far machine runs ([`crate::far`]) stands as one node in the place of
/// its nodes, `origins` saying of which edge of the structure as given each edge here is made: an
/// edge from one of them is one from that node, an edge into one of them one into it, gated as
/// it states, one refused gone; one between two of them is run there. A machine nothing here is
/// made of is asked nothing.
pub(crate) fn expand(
    structure: &BuiltStructure,
    lib: &Library,
    force: bool,
    inputs: &[crate::input::Input],
    (there, origins): (&[There], &[usize]),
) -> (Expanded, Vec<Invalid>) {
    let mut out = Expanded {
        structure: BuiltStructure {
            edges: vec![],
            ..structure.clone()
        },
        gates: vec![],
        last: vec![],
        edges: vec![],
        given: structure.edges.iter().map(|e| format!("{} -> {}", e.from, e.to)).collect(),
        away: vec![],
    };
    let mut errors = vec![];
    let mut runs: Vec<Run> = there.iter().map(|t| Run::of(t, structure)).collect();
    // The far run a node is of, by its id (one of no section known: the machine's first): an input
    // node is this machine's, wherever nodes placed nowhere run.
    let far = |id: &str| far_of(structure, there, inputs, id);
    let on = |run: &str| machine_at(there, run);
    let places: Vec<(&str, &str)> = there.iter().map(|t| (t.label(), t.machine())).collect();
    for n in structure.nodes.iter().filter(|n| far(&n.id).is_some() && lib.component(&n.component).is_none()) {
        errors.push(invalid(&n.id, format!("no component `{}` in the library", n.component)));
    }
    let component = |end: &End| {
        let spec = structure.nodes.iter().find(|n| n.id == end.node)?;
        match inputs.iter().find(|i| i.node == spec.id) {
            Some(i) => Some(i.component(lib)),
            None => crate::parts::component(lib, structure, spec),
        }
    };
    let crosses = |e: &EdgeSpec| far(&e.from.node) != far(&e.to.node);
    let plain = |e: &EdgeSpec| !(e.iterated || e.late || e.asynchronous);
    // Whether it becomes an asynchronous edge, where asked of it.
    let takes = |e: &EdgeSpec| component(&e.to).and_then(|c| c.inputs.iter().find(|p| p.name == e.to.port).map(|p| p.asynchronous));
    let forced = |e: &EdgeSpec| force && plain(e) && (crosses(e) || !e.gates.is_empty()) && takes(e) == Some(true);
    let (twice, wrong) = crate::far::again(structure, &places, far, |e| {
        !structure.refused.contains(&e.to) && !e.late && !e.asynchronous && !forced(e)
    });
    errors.extend(wrong);
    let read = read_here(structure, &far);
    // Every section of a machine something here is made of runs: a node there that nothing
    // reads runs each run, as one here does.
    let read: HashSet<&str> = places.iter().filter(|p| read.iter().any(|r| on(r) == p.1)).map(|p| p.0).collect();
    // Open functions between machines: what crosses is the state of the nodes they are made
    // over, once a run, and the other side makes those nodes again. Why those of `e` do not.
    let marked = |e: &EdgeSpec| !plain(e) || !e.gates.is_empty() || forced(e);
    let open_refused = |e: &EdgeSpec| -> Option<String> {
        if marked(e) {
            return Some(
                "open functions between machines over an edge that is late, asynchronous, iterated or gated: not \
                 built; their state crosses once a run, over an edge with no mark"
                    .into(),
            );
        }
        let (nodes, through) = crate::far::made_over(structure, lib, &e.from)?;
        if let Some(d) = through.iter().map(|&j| &structure.edges[j]).find(|d| marked(d)) {
            return Some(format!(
                "open functions between machines that call through an edge that is late, asynchronous, iterated or \
                 gated ({} -> {}): not built",
                d.from, d.to
            ));
        }
        let other = nodes.iter().find(|n| far(n) != far(&e.from.node))?;
        Some(format!(
            "open functions between machines that call those of a node of another machine than theirs (`{other}`): \
             not built; put the nodes they are made over on one machine"
        ))
    };
    let mut mixed: Vec<usize> = vec![];
    // The edges observed between two nodes of one far run: each observation's name, and the output
    // of the run its value is.
    let mut observed: Vec<(String, End)> = vec![];
    for (of, e) in structure.edges.iter().enumerate() {
        let (from_far, to_far) = (far(&e.from.node), far(&e.to.node));
        let crossing = crosses(e);
        let shown = format!("{} -> {}", e.from, e.to);
        if let Some(m) = from_far.filter(|_| !crossing) {
            if run_of(&mut runs, m).takes(origins[of]) && !mixed.contains(&origins[of]) {
                mixed.push(origins[of]);
                errors.push(invalid(&shown, format!(
                    "a group of values made on machine `{}` and of others, read whole there: not built; read each of its members",
                    on(m)
                )));
            }
            if let Some(name) = e.observe.as_ref().filter(|_| !structure.refused.contains(&e.to)) {
                // Its source's value leaves the run as any other, under the observation's name.
                let before = structure.edges[..of].iter().zip(origins).filter(|(_, o)| **o != origins[of]);
                let taken = structure.outputs.iter().any(|(n, _)| n == name) || before.map(|d| &d.0.observe).any(|o| o.as_ref() == Some(name));
                let pieces = origins.iter().filter(|o| **o == origins[of]).count() > 1;
                let source = component(&e.from).and_then(|c| {
                    let o = c.outputs.iter().position(|p| p.name == e.from.port)?;
                    Some((c.outputs[o].clone(), Written::of(&c, o)))
                });
                let there = format!("observed on machine `{}`, both its ends there", on(m));
                let refused = match source {
                    _ if taken => Some(format!("observed as `{name}`, a name another output has")),
                    _ if e.late || e.iterated => Some(format!(
                        "{there}, and late or iterated: not built; observe an edge with no such mark, or one read on \
                         this machine"
                    )),
                    _ if pieces => Some(format!("{there}, and read member by member: not built; observe a member's edge")),
                    Some((port, written)) if port.stored.is_some() && written.how != Some(Out::Callable) => {
                        observed.push((name.clone(), run_of(&mut runs, m).leaves(&e.from, &port, written, None)));
                        None
                    }
                    Some((port, _)) => Some(format!(
                        "{there}, and it carries {}, which has no stored form to hand out: not built",
                        port.category_name()
                    )),
                    None => Some(format!("{there}, and its source is a group or not known: not built")),
                };
                errors.extend(refused.map(|why| invalid(structure.edge_said(e), why)));
            }
            out.last.push(Err(format!("it is run on machine `{}`, both its ends there", on(m))));
            continue;
        }
        let stay = |out: &mut Expanded, e: EdgeSpec| {
            out.last.push(Ok(out.structure.edges.len()));
            out.structure.edges.push(e);
        };
        if structure.refused.contains(&e.to) || twice.contains(&of) {
            match crossing {
                true => {
                    out.structure.refused.push(e.to.clone());
                    out.last.push(Err("it is refused".into()));
                }
                false => stay(&mut out, EdgeSpec { gates: vec![], ..e.clone() }),
            }
            continue;
        }
        if e.gates.is_empty() && !crossing {
            stay(&mut out, e.clone());
            continue;
        }
        let ends = (component(&e.from), component(&e.to));
        let known = |c: &Option<Component>, end: &End, outputs: bool| -> Result<usize, Option<Invalid>> {
            let Some(c) = c else {
                // One of an unknown component is said once, where it is made.
                let none = !structure.nodes.iter().any(|n| n.id == end.node);
                return Err(none.then(|| invalid(end, format!("no node `{}`", end.node))));
            };
            let (ports, kind) = if outputs { (&c.outputs, "output") } else { (&c.inputs, "input") };
            ports.iter().position(|p| p.name == end.port).ok_or_else(|| {
                let names: Vec<_> = ports.iter().map(|p| p.name).collect();
                Some(invalid(end, format!("no {kind} `{}` (it has: {})", end.port, names.join(", "))))
            })
        };
        let at = (known(&ends.0, &e.from, true), known(&ends.1, &e.to, false));
        if crossing && (at.0.is_err() || at.1.is_err()) {
            errors.extend([at.0.err(), at.1.err()].into_iter().flatten().flatten());
            out.structure.refused.push(e.to.clone());
            out.last.push(Err("it is refused".into()));
            continue;
        }
        // Of an edge staying here, ends that are not known are refused when the structure compiles.
        let (Ok(o), (Some(fc), Some(tc))) = (at.0, ends) else {
            stay(&mut out, e.clone());
            continue;
        };
        let port = fc.outputs[o].clone();
        let into = tc.inputs.iter().find(|p| p.name == e.to.port);
        let written = Written::of(&fc, o);
        let how = written.how;
        let settings: Result<Vec<Does>, String> = e.gates.iter().map(Does::of).collect();
        // Between two machines, said where it is refused.
        let machine = |m: Option<&str>| m.map_or(crate::Machine::This, |m| crate::Machine::Far(m.into()));
        let between = match crossing {
            true => format!(" (it goes from {} to {})", machine(from_far.map(on)), machine(to_far.map(on))),
            false => String::new(),
        };
        let other = into.filter(|p| crossing && p.ty != port.ty);
        // Of open functions between machines, what they are made over.
        let mut over = None;
        let refused = if let Some(p) = other {
            let why = crate::split::whole_or_piece(&port, p).unwrap_or_default();
            Some(format!("mismatched types: {} carries {}, {} takes {}{why}", e.from, port.category_name(), e.to, p.category_name()))
        } else if to_far.is_some() && e.asynchronous && into.is_some_and(|p| !p.asynchronous) {
            Some(format!("mismatched types: {} does not take an asynchronous edge", e.to))
        } else if e.fuse == Some(true) {
            Some(format!("a gated edge is never fused: its gates stand on it in the compiled program{between}"))
        } else if how != Some(Out::Callable) && port.stored.is_none() {
            Some(format!(
                "mismatched types: a gate on an edge carrying {}, which has no stored form to send: a gate sends what crosses as bytes, and a value is bytes only in its type's stored form{between}",
                port.category_name()
            ))
        } else if crossing && how == Some(Out::Callable) {
            let made = open_refused(e).map_or_else(|| crate::asynchronous::handed(structure, lib, inputs, &e.from), Err);
            match made {
                Ok(made) => {
                    over = Some(made);
                    None
                }
                Err(why) => Some(format!("{why}{between}")),
            }
        } else {
            settings.as_ref().err().cloned()
        };
        if let Some(reason) = refused {
            errors.push(invalid(&shown, reason));
            out.structure.refused.push(e.to.clone());
            match crossing {
                true => out.last.push(Err("it is refused".into())),
                false => stay(&mut out, EdgeSpec { gates: vec![], ..e.clone() }),
            }
            continue;
        }
        if let Some(m) = to_far.filter(|m| !read.contains(m)) {
            out.last.push(Err(format!("nothing here is made of what machine `{}` gives: it is asked nothing", on(m))));
            continue;
        }
        let settings = settings.expect("checked");
        let mut last = EdgeSpec {
            gates: vec![],
            ..e.clone()
        };
        let forced = match into {
            Some(_) if forced(e) => {
                last.asynchronous = true;
                last.fuse = None;
                Some(Ok(()))
            }
            Some(_) if force && plain(e) => {
                Some(Err(format!("{} does not take an asynchronous edge", e.to)))
            }
            _ => None,
        };
        // Each gate a node; the value passes them in turn within the run, then the edge's
        // own timing takes it to its input. An asynchronous edge reaches its first gate
        // asynchronously too, with the edge's knobs: its source's part never waits for the
        // gates, and the values it gives wait for them as for the node ungated, each crossing
        // once, in order.
        let caller = last.asynchronous;
        let mut from = match from_far {
            Some(m) => run_of(&mut runs, m).leaves(&e.from, &port, written, over.clone()),
            None => e.from.clone(),
        };
        for (i, does) in settings.iter().enumerate() {
            let node = format!("gate {} of {shown}", i + 1);
            out.structure.nodes.push(NodeSpec::system(node.clone(), e.gates[i].places.clone()));
            out.gates.push(Gate {
                node: node.clone(),
                crosses: Crosses::Edge {
                    port: Box::new(port.clone()),
                    how: match how {
                        Some(o) if o.emits() => o,
                        _ => Out::One,
                    },
                    does: *does,
                    open: how == Some(Out::Callable),
                },
                traffic: Arc::default(),
                requests: Arc::default(),
            });
            let through = Through { edge: shown.clone(), source: e.from.clone(), gate: i + 1 };
            out.structure.gated.push((node.clone(), through));
            let to = End {
                node,
                port: port.name.into(),
            };
            out.structure.edges.push(EdgeSpec {
                from: from.clone(),
                to: to.clone(),
                fuse: None,
                iterated: false,
                late: false,
                asynchronous: caller && i == 0,
                knobs: if caller && i == 0 { e.knobs.clone() } else { vec![] },
                gates: vec![],
                observe: None,
                places: e.places.clone(),
            });
            from = to;
        }
        last.from = from;
        if let Some(m) = to_far {
            let reader = into.expect("checked: known");
            // Made on another far machine, their state is held here by the nodes made again.
            let over = over.map(|c| if from_far.is_some() { c.named(crate::compile::arrived_id) } else { c });
            let knobs = &structure.held(&e.to.node).knobs;
            // Its writer's grid is known here; else a late one is fitted to its reader's.
            let fitted = tc.inputs.iter().position(|p| e.late && written.over.is_none() && p.name == e.to.port);
            let grid = fitted.and_then(|i| tc.functions.iter().find_map(|f| f.grid_read(i))).map(|g| StatedBy::of(&tc, g));
            last.to = run_of(&mut runs, m).enters(origins[of], &e.to, &port, (reader, e.late, grid), knobs, over);
        }
        // Entering with others as one value, it is there already.
        let one = out.structure.edges.iter().position(|d| to_far.is_some() && d.to == last.to);
        match one {
            Some(k) => out.last.push(Ok(k)),
            None => stay(&mut out, last),
        }
        let end = |m: Option<&str>| m.map(|m| format!("far end on machine `{}`", on(m)));
        let gates = settings.iter().map(Does::to_string);
        out.edges.push(Gated {
            of,
            gates: end(from_far).into_iter().chain(gates).chain(end(to_far)).collect(),
            forced,
        });
    }
    // An output shows a far machine's value as anything here reads it.
    out.structure.outputs.clear();
    for (name, end) in &structure.outputs {
        let shown = far(&end.node).and_then(|m| {
            let c = component(end)?;
            let o = c.outputs.iter().position(|p| p.name == end.port)?;
            Some((m, c.outputs[o].clone(), Written::of(&c, o)))
        });
        let Some((m, port, written)) = shown else {
            match far(&end.node) {
                // Of an unknown component, said already.
                Some(_) if component(end).is_none() => {}
                Some(_) => errors.push(invalid(end, format!("no output `{}`", end.port))),
                None => out.structure.outputs.push((name.clone(), end.clone())),
            }
            continue;
        };
        if port.stored.is_none() || written.how == Some(Out::Callable) {
            errors.push(invalid(end, format!("mismatched types: output `{name}` carries {}, which has no stored form", port.category_name())));
            continue;
        }
        let end = run_of(&mut runs, m).leaves(end, &port, written, None);
        out.structure.outputs.push((name.clone(), end));
    }
    out.structure.outputs.extend(observed);
    // The far machines' nodes run there, one node here for each machine.
    let away = structure.nodes.iter().filter_map(|n| Some((n.id.clone(), run_of(&mut runs, far(&n.id)?).node())));
    out.away = away.collect();
    out.structure.nodes.retain(|n| far(&n.id).is_none());
    for mut run in runs.into_iter().filter(|r| read.contains(r.node().as_str())) {
        errors.extend(run.settle());
        let node = run.node();
        out.structure.nodes.push(NodeSpec::system(node.clone(), crate::source::Places::default()));
        let source = End { node: node.clone(), port: String::new() };
        out.structure.gated.push((node.clone(), Through { edge: node.clone(), source, gate: 0 }));
        out.gates.push(Gate { node, crosses: Crosses::Far(Box::new(run)), traffic: Arc::default(), requests: Arc::default() });
    }
    (out, errors)
}

impl Expanded {
    /// Its gates' relays count what they do in `traffic`, and its far runs tell their machines
    /// `requests`: the program's.
    pub(crate) fn sharing(&mut self, traffic: &Arc<Traffic>, requests: &Arc<crate::of_system::Requests>) {
        for g in &mut self.gates {
            (g.traffic, g.requests) = (traffic.clone(), requests.clone());
        }
    }

    /// The nodes a joining part ([`crate::groups`]) of `joined` stands beside, each set's in one
    /// program: the makers it joins, named by the part, and the gates its joined value passes
    /// into one reader.
    pub(crate) fn together(&self, joined: &[crate::groups::Joined]) -> Vec<crate::asynchronous::Together> {
        let mut sets = vec![];
        for j in joined {
            // A far machine's nodes make what its run gives.
            let here = |m: &String| self.away.iter().find(|a| a.0 == *m).map_or(m, |a| &a.1).clone();
            sets.push((Some(j.join.name.clone()), j.makers.iter().map(here).collect()));
            for read in &j.reads {
                let gates = self.edges.iter().filter(|g| read.contains(&g.of));
                let edge = |of: usize| {
                    let nodes = &self.structure.gated;
                    let Ok(last) = self.last[of] else { return vec![] };
                    let mut at = &self.structure.edges[last].from.node;
                    let mut own = vec![];
                    // Back from the edge's last piece, gate by gate.
                    while nodes.iter().any(|(n, through)| n == at && through.gate > 0) {
                        own.push(at.clone());
                        at = &self.structure.edges.iter().find(|e| e.to.node == *at).expect("a gate is fed").from.node;
                    }
                    own
                };
                sets.push((None, gates.flat_map(|g| edge(g.of)).collect()));
            }
        }
        sets
    }

    /// The report of the edges of the structure given, from that of the edges they became (`shown`,
    /// by index): a gated edge as one, how its last part came out (its own timing), with its
    /// gates.
    pub(crate) fn show(&self, shown: Vec<Option<EdgeShown>>) -> Vec<EdgeShown> {
        let mut edges: Vec<EdgeShown> = (self.last.iter().zip(&self.given))
            .map(|(k, edge)| match k {
                Ok(k) => EdgeShown { edge: edge.clone(), ..shown[*k].clone().expect("in one part") },
                Err(why) => EdgeShown {
                    edge: edge.clone(),
                    how: crate::compile::EdgeHow::Stored(why.clone()),
                    gates: vec![],
                    forced: None,
                    replaces: false,
                    lockstep: None,
                    observed: None,
                    functions: vec![],
                    parts: vec![],
                    joined: None,
                },
            })
            .collect();
        for g in &self.edges {
            let e = &mut edges[g.of];
            e.gates = g.gates.clone();
            e.forced = g.forced.clone();
        }
        edges
    }
}

/// What a gate's words cross: a link, the time to the next run, holding the words and the
/// header that reached it last (none before the first), or all runs after the first.
enum Over {
    Link(Box<Link>),
    Run(Option<(Vec<u32>, Vec<u32>)>),
    Still(Box<Still>),
}

/// What a gate standing still holds ([`Kept::Still`]).
#[derive(Default)]
struct Still {
    /// The words and the header it gave last, before what goes on in them went on.
    held: (Vec<u32>, Vec<u32>),
    /// The runs so far.
    runs: u32,
    /// Whether the words are changes: none after the second run.
    changes: bool,
    /// The word holding the number of the value's frame, if one does.
    number: Option<usize>,
}

impl Still {
    /// What it gives where `now` reaches it.
    fn give(&mut self, now: (Vec<u32>, Vec<u32>)) -> (Vec<u32>, Vec<u32>) {
        self.runs += 1;
        let Some(since) = self.runs.checked_sub(2).filter(|&n| n > 0) else {
            self.held = now;
            return self.held.clone();
        };
        let (mut words, header) = self.held.clone();
        if self.changes {
            words.clear();
        }
        if let Some(n) = self.number.and_then(|n| words.get_mut(n)) {
            *n = n.wrapping_add(since);
        }
        (words, header)
    }
}

impl Over {
    /// `words` and their `header` across: what arrives on the far side.
    fn cross(&mut self, words: Vec<u32>, header: Vec<u32>) -> (Vec<u32>, Vec<u32>) {
        match self {
            Over::Link(link) => waiting(|| link.cross(&words, &header)).unwrap_or_else(|e| link.failed(e)),
            Over::Run(last) => {
                let now = (words, header);
                last.replace(now.clone()).unwrap_or(now)
            }
            Over::Still(held) => held.give((words, header)),
        }
    }
}

/// A gate's node: each value it is given, through its stored form, across the relay and back.
struct ValueGate {
    stored: Stored,
    link: Over,
}

impl DynNode for ValueGate {
    fn call(&mut self, _: usize, io: &mut Io) {
        let words = io.value(0).map(|v| (self.stored.upload)(v)).unwrap_or_default();
        let (arrived, _) = self.link.cross(words, vec![]);
        io.outputs[0] = Some((self.stored.download)(&arrived, None, self.stored.held));
    }
}

/// A gate's node on an edge of open functions: the words it is given (the state of the nodes
/// they are made over) and their layout ([`crate::compile`]'s), across the relay and back, the
/// layout as a header; it holds what arrived.
struct OpenGate {
    link: Over,
    layout: Vec<u32>,
    words: Vec<u32>,
}

impl DynNode for OpenGate {
    fn call(&mut self, _: usize, _: &mut Io) {
        (self.words, self.layout) = self.link.cross(std::mem::take(&mut self.words), std::mem::take(&mut self.layout));
    }

    fn takes_words(&self) -> bool {
        true
    }

    fn take_words(&mut self, mut words: Vec<Vec<u32>>) {
        self.words = words.pop().unwrap_or_default();
        self.layout = words.pop().unwrap_or_default();
    }

    fn words(&self) -> Vec<Vec<u32>> {
        vec![self.layout.clone(), self.words.clone()]
    }
}

/// A sender and a receiver joined through a relay, each over a loopback connection of its own;
/// the receiver's notices go back to the sender through the relay over the same connections.
struct Link {
    send: BufWriter<TcpStream>,
    /// The sender's connection read: the receiver's notices, passed on by the relay.
    notices: BufReader<TcpStream>,
    receive: BufReader<TcpStream>,
    /// The receiver's connection written: its notices.
    answer: BufWriter<TcpStream>,
    piece: usize,
    resend: bool,
    /// How many values were sent: the number of the next.
    sent: u64,
    relay: Vec<JoinHandle<()>>,
    closing: Arc<Closing>,
}

/// What ends a link at once: its relay's waits wake and end, a crossing under way fails, its
/// connections shut. Nothing still crossing is owed to anyone once it closed.
struct Closing {
    closed: Mutex<bool>,
    wake: Condvar,
    /// The link's sender's and receiver's connections.
    connections: [TcpStream; 2],
}

impl Closing {
    fn close(&self) {
        *self.closed.lock().unwrap_or_else(|e| e.into_inner()) = true;
        self.wake.notify_all();
        for c in &self.connections {
            let _ = c.shutdown(Shutdown::Both);
        }
    }

    fn closed(&self) -> bool {
        *self.closed.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Waits until `due` or the link closes; whether it closed.
    fn wait_until(&self, due: Instant) -> bool {
        let mut closed = self.closed.lock().unwrap_or_else(|e| e.into_inner());
        while !*closed {
            let Some(left) = due.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()) else {
                return false;
            };
            closed = self.wake.wait_timeout(closed, left).unwrap_or_else(|e| e.into_inner()).0;
        }
        true
    }
}

/// The links of a program whose owner ends them at once when it goes (a producer's, its program
/// running a gate on a core of the scheduler while the program that owns it is dropped).
/// `None` once closed: a link opened into it then closes at once.
pub(crate) struct Links(Mutex<Option<Vec<Weak<Closing>>>>);

impl Default for Links {
    fn default() -> Links {
        Links(Mutex::new(Some(vec![])))
    }
}

impl Links {
    /// Every link opened into it, and every one opened into it from now on, closes.
    pub(crate) fn close(&self) {
        let links = self.0.lock().unwrap_or_else(|e| e.into_inner()).take();
        links.iter().flatten().filter_map(Weak::upgrade).for_each(|c| c.close());
    }

    fn join(&self, link: &Arc<Closing>) {
        match &mut *self.0.lock().unwrap_or_else(|e| e.into_inner()) {
            Some(links) => {
                links.retain(|l| l.strong_count() > 0);
                links.push(Arc::downgrade(link));
            }
            None => link.close(),
        }
    }
}

thread_local! {
    /// Where links opened on this thread join ([`opening_into`]).
    static OPENED_INTO: RefCell<Option<Arc<Links>>> = const { RefCell::new(None) };
}

/// `work`, the links opened on this thread meanwhile joining `links`.
pub(crate) fn opening_into<T>(links: &Arc<Links>, work: impl FnOnce() -> T) -> T {
    /// Puts back what was there, on a panic too.
    struct Before(Option<Arc<Links>>);
    impl Drop for Before {
        fn drop(&mut self) {
            OPENED_INTO.set(self.0.take());
        }
    }
    let _before = Before(OPENED_INTO.replace(Some(links.clone())));
    work()
}

/// A message carrying a piece of a value: kind, value no., round, index, count, total bytes,
/// offset, bytes.
const PIECE: u32 = 0;
/// A message closing a value's round: kind, value no., round, count, total bytes, header.
const END: u32 = 1;

/// A connection made on loopback through `listener`, checked to come from `from`.
fn connect(listener: &TcpListener) -> io::Result<(TcpStream, TcpStream)> {
    let from = TcpStream::connect(listener.local_addr()?)?;
    let (to, peer) = listener.accept()?;
    if peer != from.local_addr()? {
        return Err(io::Error::other(format!("a stranger ({peer}) connected first")));
    }
    for s in [&from, &to] {
        s.set_nodelay(true)?;
    }
    Ok((from, to))
}

fn thread(name: &str, f: impl FnOnce() + Send + 'static) -> io::Result<JoinHandle<()>> {
    std::thread::Builder::new().name(name.into()).spawn(f)
}

impl Link {
    fn open(setting: Setting, traffic: &Arc<Traffic>) -> io::Result<Link> {
        let relay_side = TcpListener::bind(("127.0.0.1", 0))?;
        let receiver_side = TcpListener::bind(("127.0.0.1", 0))?;
        let (send, inbound) = connect(&relay_side)?;
        let (outbound, receive) = connect(&receiver_side)?;
        let (back_in, back_out) = (outbound.try_clone()?, inbound.try_clone()?);
        let (notices, answer) = (send.try_clone()?, receive.try_clone()?);
        let (tell, held) = mpsc::channel();
        let closing = Arc::new(Closing {
            closed: Mutex::new(false),
            wake: Condvar::new(),
            connections: [send.try_clone()?, receive.try_clone()?],
        });
        OPENED_INTO.with(|o| o.borrow().iter().for_each(|l| l.join(&closing)));
        let (out, back) = (closing.clone(), closing.clone());
        let (into, onto) = (traffic.clone(), traffic.clone());
        let relay = vec![
            thread("gate relay (in)", move || take_in(inbound, tell, setting, &into))?,
            thread("gate relay (out)", move || pass_on(outbound, held, setting, &out, &onto))?,
            thread("gate relay (back)", move || pass_back(back_in, back_out, setting, &back))?,
        ];
        Ok(Link {
            send: BufWriter::new(send),
            notices: BufReader::new(notices),
            receive: BufReader::new(receive),
            answer: BufWriter::new(answer),
            piece: setting.piece,
            resend: setting.resend,
            sent: 0,
            relay,
            closing,
        })
    }

    /// A crossing failed: a panic, or, the link closed under it, an unwinding no one is told
    /// of (the program running it is going).
    fn failed(&self, e: io::Error) -> ! {
        if self.closing.closed() {
            std::panic::resume_unwind(Box::new("the gate closed"));
        }
        panic!("the gate's connection failed: {e}")
    }

    /// Sends `words` as pieces and receives what arrives of them, until the value's closing
    /// message (which carries `header`); with resending, the missing pieces asked for and sent
    /// again until all arrived. The words rebuilt from the bytes that arrived, zeros where none
    /// did, and the header.
    fn cross(&mut self, words: &[u32], header: &[u32]) -> io::Result<(Vec<u32>, Vec<u32>)> {
        let value = self.sent;
        self.sent += 1;
        let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        let count = bytes.len().div_ceil(self.piece).max(1);
        let mut missing: Vec<u32> = (0..count as u32).collect();
        // What the receiver knows of the value, from the messages that reached it: its count
        // of pieces and bytes, the bytes, which pieces arrived.
        let mut known: Option<(u32, u64)> = None;
        let (mut rebuilt, mut arrived, mut headed) = (vec![], vec![], vec![]);
        for round in 0u32.. {
            for &i in &missing {
                let at = i as usize * self.piece;
                let piece = &bytes[at..(at + self.piece).min(bytes.len())];
                wire::Out::new()
                    .u32(PIECE)
                    .u64(value)
                    .u32(round)
                    .u32(i)
                    .u32(count as u32)
                    .u64(bytes.len() as u64)
                    .u64(at as u64)
                    .bytes(piece)
                    .put(&mut self.send)?;
            }
            wire::Out::new()
                .u32(END)
                .u64(value)
                .u32(round)
                .u32(count as u32)
                .u64(bytes.len() as u64)
                .words(header)
                .put(&mut self.send)?;
            self.send.flush()?;
            // The receiver.
            let strange = || io::Error::other("a message arrived that the sender did not send");
            loop {
                let mut m = wire::In::receive(&mut self.receive)?;
                let (kind, of, r) = (m.u32()?, m.u64()?, m.u32()?);
                if of < value {
                    continue; // of a value given up on
                }
                let i = if kind == PIECE { Some(m.u32()?) } else { None };
                let (n, total) = (m.u32()?, m.u64()?);
                if of != value || r > round || *known.get_or_insert((n, total)) != (n, total) {
                    return Err(strange());
                }
                if rebuilt.is_empty() && arrived.is_empty() {
                    rebuilt = vec![0u8; usize::try_from(total).map_err(|_| strange())?];
                    arrived = vec![false; n as usize];
                }
                match (kind, i) {
                    (PIECE, Some(i)) => {
                        let (at, data) = (m.u64()?, m.bytes()?);
                        let end = usize::try_from(at).ok().and_then(|a| a.checked_add(data.len()));
                        let Some(end) = end.filter(|&e| e <= rebuilt.len() && i < n) else {
                            return Err(strange());
                        };
                        rebuilt[at as usize..end].copy_from_slice(&data);
                        arrived[i as usize] = true;
                    }
                    (END, None) if r == round => {
                        headed = m.words()?;
                        break;
                    }
                    (END, None) => {}
                    _ => return Err(strange()),
                }
            }
            let lost: Vec<u32> = (0..arrived.len() as u32).filter(|&i| !arrived[i as usize]).collect();
            if lost.is_empty() || !self.resend {
                break;
            }
            wire::Out::new().u64(value).u32(round).words(&lost).send(&mut self.answer)?;
            // The sender, told.
            let mut notice = wire::In::receive(&mut self.notices)?;
            let (of, r, asked) = (notice.u64()?, notice.u32()?, notice.words()?);
            if of != value || r != round || asked.iter().any(|&i| i as usize >= count) {
                return Err(strange());
            }
            missing = asked;
        }
        Ok((rebuilt.as_chunks::<4>().0.iter().map(|&w| u32::from_le_bytes(w)).collect(), headed))
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        // The relay ends when the connections close, at once: what it holds back is owed to
        // no one.
        let _ = self.send.flush();
        self.closing.close();
        for t in self.relay.drain(..) {
            let _ = t.join();
        }
    }
}

/// A number from 0 to 1, the same for the same seed, value, round and piece.
fn chance(seed: u64, value: u64, round: u32, piece: u32) -> f64 {
    let mix = |mut x: u64| {
        // splitmix64's finalizer
        x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        x ^ (x >> 31)
    };
    let x = [value, u64::from(round), u64::from(piece)].into_iter().fold(mix(seed), |h, v| mix(h ^ v));
    (x >> 11) as f64 / (1u64 << 53) as f64
}

/// The next message on a connection, whole (its length and bytes as sent); `None` once the
/// connection closed.
fn whole(from: &mut impl io::Read) -> Option<Vec<u8>> {
    let mut len = [0; 8];
    from.read_exact(&mut len).ok()?;
    let n = u64::from_le_bytes(len);
    let mut message = len.to_vec();
    from.by_ref().take(n).read_to_end(&mut message).ok()?;
    (message.len() as u64 == n + 8).then_some(message)
}

/// One message as the relay holds it: when it came, whether it is lost, its bytes as sent.
type Held = (Instant, bool, Vec<u8>);

/// The relay's receiving side: each message as it comes in, with when it came, whole (its
/// length and bytes as sent), a piece decided lost or not, until the sender's connection
/// closes.
fn take_in(inbound: TcpStream, tell: mpsc::Sender<Held>, setting: Setting, traffic: &Traffic) {
    let mut inbound = BufReader::new(inbound);
    loop {
        let Some(piece) = whole(&mut inbound) else {
            return;
        };
        let word = |at: usize| piece.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
        let lost = match (word(8), piece.get(12..20), word(20), word(24)) {
            (Some(PIECE), Some(value), Some(round), Some(i)) => {
                let value = u64::from_le_bytes(value.try_into().unwrap());
                chance(setting.seed, value, round, i) < setting.loss
            }
            _ => false,
        };
        traffic.taken.fetch_add(piece.len() as u64, Ordering::SeqCst);
        if tell.send((Instant::now(), lost, piece)).is_err() {
            return;
        }
    }
}

/// The relay's sending side: each message leaves once the link is free and it has gone through
/// it at the bandwidth, and arrives after the latency more, the order kept; a lost piece takes
/// its time on the link and is not passed on; until the link closes.
fn pass_on(
    outbound: TcpStream,
    held: mpsc::Receiver<Held>,
    setting: Setting,
    closing: &Closing,
    traffic: &Traffic,
) {
    let mut outbound = BufWriter::new(outbound);
    let mut free = Instant::now();
    let mut next = held.recv().ok();
    while let Some((came, lost, piece)) = next {
        let start = came.max(free);
        free = match setting.bytes_per_second {
            Some(b) => start + Duration::from_secs_f64(piece.len() as f64 / b),
            None => start,
        };
        if lost {
            traffic.dropped.fetch_add(1, Ordering::SeqCst);
        } else {
            let due = free + setting.latency;
            if due > Instant::now() && (outbound.flush().is_err() || closing.wait_until(due)) {
                return;
            }
            if outbound.write_all(&piece).is_err() {
                return;
            }
            traffic.relayed.fetch_add(piece.len() as u64, Ordering::SeqCst);
        }
        next = match held.try_recv() {
            Ok(p) => Some(p),
            Err(mpsc::TryRecvError::Empty) => {
                if outbound.flush().is_err() {
                    return;
                }
                held.recv().ok()
            }
            Err(mpsc::TryRecvError::Disconnected) => None,
        };
    }
    let _ = outbound.flush();
}

/// The relay's way back: each notice of the receiver held back by the latency and passed on to
/// the sender (never dropped), until the receiver's connection or the link closes.
fn pass_back(from: TcpStream, to: TcpStream, setting: Setting, closing: &Closing) {
    let (mut from, mut to) = (BufReader::new(from), to);
    loop {
        let Some(notice) = whole(&mut from) else {
            return;
        };
        if closing.wait_until(Instant::now() + setting.latency) {
            return;
        }
        if to.write_all(&notice).is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A gate standing still gives the first run what reaches it, and each later one what reached it
    /// in the second, but for the number of its frame, which goes on by one a run; of changes, none
    /// after the second.
    #[test]
    fn a_value_standing_still_is_the_second_its_frames_number_going_on() {
        let given = |still: Still| {
            let mut gate = Over::Still(Box::new(still));
            [[5, 7], [6, 8], [9, 1], [2, 2]].map(|v| gate.cross(v.to_vec(), vec![v[0]]))
        };
        assert_eq!(given(Still::default()), [(vec![5, 7], vec![5]), (vec![6, 8], vec![6]), (vec![6, 8], vec![6]), (vec![6, 8], vec![6])]);
        let numbered = given(Still { number: Some(1), ..Still::default() });
        assert_eq!(numbered.map(|v| v.0), [vec![5, 7], vec![6, 8], vec![6, 9], vec![6, 10]]);
        let changes = given(Still { changes: true, ..Still::default() });
        assert_eq!(changes.map(|v| v.0), [vec![5, 7], vec![6, 8], vec![], vec![]]);
    }
}
