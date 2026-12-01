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
//! drop a piece as a lossy link would and the receiver knows which pieces of a value arrived.
//! Loss itself is not built: what the bytes of a lost piece hold when the value is rebuilt is
//! not stated yet.
//!
//! A gate stands in the compiled program as a node of the system's own on its edge (never
//! fused away), its one function, once a frame, carrying the value across. Several gates on an
//! edge are passed in turn. A gate keeps its edge's timing: on an in-frame edge the frame waits
//! for what crosses (the latency is added to the frame, each gate's in turn); on an edge from
//! the previous frame the value crosses within the frame it was made in and is read in the
//! next; on an asynchronous edge the gate is passed in the producer, the frame never waiting.
//! [`crate::Options::gates_async`] makes a gated in-frame edge asynchronous where its input
//! takes such edges; the edge report says which it changed and which it could not, and why.
//!
//! Not yet: a gate on an edge carrying an open value or a type with no stored form (an open
//! value crosses between devices as its node's state; a gate does not carry that yet).
use std::{
    collections::HashSet,
    io::{self, BufReader, BufWriter, Read as _, Write as _},
    net::{Shutdown, TcpListener, TcpStream},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

use crate::{
    Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Library, Port, Read, Role, Stored,
    compile::{EdgeShown, Invalid},
    graph::{EdgeSpec, End, GateSpec, Graph, NodeSpec},
    model::{Out, Write},
    wire,
};

/// The knobs a gate has.
pub const KNOBS: &[KnobDecl] = &[
    KnobDecl {
        name: "latency",
        default: 0.0,
        doc: "how long each piece is held back, in milliseconds",
        modes: &[],
    },
    KnobDecl {
        name: "bandwidth",
        default: 0.0,
        doc: "how fast the link carries bytes, in megabytes (10^6 bytes) per second; 0: unlimited",
        modes: &[],
    },
    KnobDecl {
        name: "piece",
        default: 1400.0,
        doc: "the most bytes of a value one piece carries (a whole number from 1)",
        modes: &[],
    },
];

/// Bytes every relay of this process has passed on, headers of the pieces included.
static RELAYED: AtomicU64 = AtomicU64::new(0);

/// How many bytes the relays of all gates in this process have passed on so far.
pub fn relayed() -> u64 {
    RELAYED.load(Ordering::SeqCst)
}

/// A gate's knobs, as what it acts on.
#[derive(Clone, Copy, Debug)]
struct Setting {
    latency: Duration,
    /// `None`: unlimited.
    bytes_per_second: Option<f64>,
    piece: usize,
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
        if !(latency.is_finite() && latency >= 0.0) {
            return Err(format!("a gate's `latency` is milliseconds from 0, not {latency}"));
        }
        if !(bandwidth.is_finite() && bandwidth >= 0.0) {
            return Err(format!(
                "a gate's `bandwidth` is megabytes per second from 0 (0: unlimited), not {bandwidth}"
            ));
        }
        if !(piece >= 1.0 && piece.fract() == 0.0 && piece <= u32::MAX as f64) {
            return Err(format!("a gate's `piece` is a whole number of bytes from 1, not {piece}"));
        }
        Ok(Setting {
            latency: Duration::from_secs_f64(latency / 1e3),
            bytes_per_second: (bandwidth > 0.0).then_some(bandwidth * 1e6),
            piece: piece as usize,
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
        write!(f, " piece={} bytes", self.piece)
    }
}

/// A gate as the compiler sees it: the system's node standing on its edge.
#[derive(Clone)]
pub(crate) struct Gate {
    pub(crate) node: String,
    port: Port,
    how: Out,
    setting: Setting,
}

/// Made only by the system, from a [`Gate`].
fn made_by_the_system(_: &crate::Knobs) -> Box<dyn DynNode> {
    unreachable!("a gate's node is made by the system")
}

impl Gate {
    /// Its declaration: the edge's type in and out, one function once a frame reading the
    /// whole value and writing it whole, with no code of its own, so run by any native API.
    pub(crate) fn component(&self, lib: &Library) -> Component {
        let port = Port {
            within: vec![],
            ..self.port.clone()
        };
        Component {
            doc: "Carries a value across a gate.",
            inputs: vec![port.clone()],
            outputs: vec![port],
            knobs: vec![],
            functions: vec![FnDecl {
                name: "cross",
                domain: Domain::Once,
                reads: vec![Read::Input {
                    input: 0,
                    how: Access::AtAny,
                }],
                writes: vec![Write::Output {
                    port: 0,
                    how: self.how,
                }],
                pure: false,
                apis: lib
                    .apis
                    .iter()
                    .filter(|(_, a)| a.facts.native)
                    .map(|(n, _)| *n)
                    .collect(),
            }],
            new: made_by_the_system,
            code: vec![],
            role: Role::Technique,
            known: crate::known::none,
        }
    }

    /// Its node: the connections opened, the relay running.
    pub(crate) fn crossing(&self) -> Result<Box<dyn DynNode>, String> {
        let link = Link::open(self.setting)
            .map_err(|e| format!("its connections could not be opened: {e}"))?;
        Ok(Box::new(Crossing {
            stored: self.port.stored.expect("checked: stored"),
            link,
        }))
    }
}

/// A graph with each gate stood on its edge as a node, and how to say what became of it.
pub(crate) struct Expanded {
    pub(crate) graph: Graph,
    pub(crate) gates: Vec<Gate>,
    edges: Vec<Gated>,
}

/// A gated edge: as written, the edges it became, its gates as shown, whether it was forced
/// asynchronous.
struct Gated {
    shown: String,
    pieces: Vec<String>,
    gates: Vec<String>,
    forced: Option<Result<(), String>>,
}

fn invalid(at: impl ToString, reason: impl ToString) -> Invalid {
    Invalid {
        at: at.to_string(),
        reason: reason.to_string(),
    }
}

/// `graph` with every gate a node of its own on its edge: `A.x -> B.y gate gate` becomes
/// `A.x -> g1`, `g1 -> g2` (in this frame) and `g2 -> B.y` (the edge's own timing). With
/// `force`, a gated in-frame edge into an input taking asynchronous edges becomes one.
pub(crate) fn expand(graph: &Graph, lib: &Library, force: bool, inputs: &[crate::input::Input]) -> Result<Expanded, Vec<Invalid>> {
    let mut out = Expanded {
        graph: Graph {
            edges: vec![],
            ..graph.clone()
        },
        gates: vec![],
        edges: vec![],
    };
    let mut errors = vec![];
    let component = |end: &End| {
        let spec = graph.nodes.iter().find(|n| n.id == end.node)?;
        match inputs.iter().find(|i| i.node == spec.id) {
            Some(i) => Some(i.component(lib)),
            None => lib.component(&spec.component),
        }
    };
    for e in &graph.edges {
        // An edge whose ends are not known is refused when the graph compiles.
        let ends = (component(&e.from), component(&e.to));
        let (false, (Some(fc), Some(tc))) = (e.gates.is_empty(), ends) else {
            out.graph.edges.push(e.clone());
            continue;
        };
        let Some(o) = fc.outputs.iter().position(|p| p.name == e.from.port) else {
            out.graph.edges.push(e.clone());
            continue;
        };
        let shown = format!("{} -> {}", e.from, e.to);
        let port = fc.outputs[o].clone();
        let how = fc.functions.iter().find_map(|f| {
            f.writes.iter().find_map(|w| match w {
                Write::Output { port, how } if *port == o => Some(*how),
                _ => None,
            })
        });
        let settings: Result<Vec<Setting>, String> = e.gates.iter().map(Setting::of).collect();
        let refused = if e.fuse == Some(true) {
            Some("a gated edge is never fused: its gates stand on it in the compiled program".into())
        } else if how == Some(Out::Callable) {
            Some(format!(
                "not yet: a gate on an edge carrying an open value ({}; it crosses as its node's state, which a gate does not carry yet)",
                port.ty_name
            ))
        } else if port.stored.is_none() {
            Some(format!(
                "not yet: a gate on an edge carrying {}, which has no stored form (a gate carries a value as the bytes of its stored form)",
                port.ty_name
            ))
        } else {
            settings.as_ref().err().cloned()
        };
        if let Some(reason) = refused {
            errors.push(invalid(&shown, reason));
            continue;
        }
        let settings = settings.expect("checked");
        let mut last = EdgeSpec {
            gates: vec![],
            ..e.clone()
        };
        let in_frame = !(e.iterated || e.late || e.asynchronous);
        let forced = match tc.inputs.iter().find(|p| p.name == e.to.port) {
            Some(inp) if force && in_frame && inp.asynchronous => {
                last.asynchronous = true;
                last.fuse = None;
                Some(Ok(()))
            }
            Some(_) if force && in_frame => {
                Some(Err(format!("{} does not take an asynchronous edge", e.to)))
            }
            _ => None,
        };
        // Each gate a node; the value passes them in turn within the frame, then the edge's
        // own timing takes it to its input.
        let mut from = e.from.clone();
        let mut pieces = vec![];
        for (i, setting) in settings.iter().enumerate() {
            let node = format!("gate {} of {shown}", i + 1);
            out.graph.nodes.push(NodeSpec {
                id: node.clone(),
                component: String::new(),
                knobs: vec![],
                kernel: None,
                api: None,
                on: vec![],
            });
            out.gates.push(Gate {
                node: node.clone(),
                port: port.clone(),
                how: if how == Some(Out::Emit) {
                    Out::Emit
                } else {
                    Out::One
                },
                setting: *setting,
            });
            let to = End {
                node,
                port: port.name.into(),
            };
            pieces.push(format!("{from} -> {to}"));
            out.graph.edges.push(EdgeSpec {
                from: from.clone(),
                to: to.clone(),
                fuse: None,
                iterated: false,
                late: false,
                asynchronous: false,
                knobs: vec![],
                gates: vec![],
            });
            from = to;
        }
        last.from = from;
        pieces.push(format!("{} -> {}", last.from, last.to));
        out.graph.edges.push(last);
        out.edges.push(Gated {
            shown,
            pieces,
            gates: settings.iter().map(Setting::to_string).collect(),
            forced,
        });
    }
    if errors.is_empty() {
        Ok(out)
    } else {
        Err(errors)
    }
}

impl Expanded {
    /// Problems found on the edges a gated edge became, said of that edge.
    pub(crate) fn rename(&self, errors: &mut [Invalid]) {
        for e in errors {
            if let Some(g) = self.edges.iter().find(|g| g.pieces.contains(&e.at)) {
                e.at = g.shown.clone();
            }
        }
    }

    /// The report of the edges a gated edge became, as one of that edge: how its last part
    /// came out (its own timing), with its gates.
    pub(crate) fn show(&self, edges: &mut Vec<EdgeShown>) {
        for g in &self.edges {
            let last = g.pieces.last().expect("at least the edge into its input");
            let how = edges.iter().find(|s| s.edge == *last).map(|s| s.how.clone());
            let pieces: HashSet<&String> = g.pieces.iter().collect();
            edges.retain(|s| !pieces.contains(&s.edge));
            if let Some(how) = how {
                edges.push(EdgeShown {
                    edge: g.shown.clone(),
                    how,
                    gates: g.gates.clone(),
                    forced: g.forced.clone(),
                });
            }
        }
    }
}

/// A gate's node: each value it is given, through its stored form, across the relay and back.
struct Crossing {
    stored: Stored,
    link: Link,
}

impl DynNode for Crossing {
    fn call(&mut self, _: usize, io: &mut Io) {
        let words = io.value(0).map(|v| (self.stored.upload)(v)).unwrap_or_default();
        let arrived = self
            .link
            .cross(&words)
            .unwrap_or_else(|e| panic!("the gate's connection failed: {e}"));
        io.outputs[0] = Some((self.stored.download)(&arrived, io.screen, None));
    }
}

/// A sender and a receiver joined through a relay, each over a loopback connection of its own.
struct Link {
    send: BufWriter<TcpStream>,
    receive: BufReader<TcpStream>,
    piece: usize,
    /// How many values were sent: the number of the next.
    sent: u64,
    relay: Vec<JoinHandle<()>>,
}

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

impl Link {
    fn open(setting: Setting) -> io::Result<Link> {
        let relay_side = TcpListener::bind(("127.0.0.1", 0))?;
        let receiver_side = TcpListener::bind(("127.0.0.1", 0))?;
        let (send, inbound) = connect(&relay_side)?;
        let (outbound, receive) = connect(&receiver_side)?;
        let (tell, held) = mpsc::channel();
        let reader = std::thread::Builder::new()
            .name("gate relay (in)".into())
            .spawn(move || take_in(inbound, tell))?;
        let writer = std::thread::Builder::new()
            .name("gate relay (out)".into())
            .spawn(move || pass_on(outbound, held, setting))?;
        Ok(Link {
            send: BufWriter::new(send),
            receive: BufReader::new(receive),
            piece: setting.piece,
            sent: 0,
            relay: vec![reader, writer],
        })
    }

    /// Sends `words` as pieces and waits until every piece of them arrived; the words rebuilt
    /// from the bytes that did.
    fn cross(&mut self, words: &[u32]) -> io::Result<Vec<u32>> {
        let value = self.sent;
        self.sent += 1;
        let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        let count = bytes.len().div_ceil(self.piece).max(1);
        for (i, at) in (0..count).map(|i| (i, i * self.piece)) {
            let piece = &bytes[at..(at + self.piece).min(bytes.len())];
            wire::Out::new()
                .u64(value)
                .u32(i as u32)
                .u32(count as u32)
                .u64(bytes.len() as u64)
                .u64(at as u64)
                .bytes(piece)
                .put(&mut self.send)?;
        }
        self.send.flush()?;
        // Which pieces of the value arrived: all of them, until the relay can drop some.
        let mut arrived = vec![false; count];
        let mut rebuilt = vec![0u8; bytes.len()];
        while arrived.contains(&false) {
            let mut m = wire::In::receive(&mut self.receive)?;
            let (of, i, n, total, at) = (m.u64()?, m.u32()?, m.u32()?, m.u64()?, m.u64()?);
            let data = m.bytes()?;
            if of < value {
                continue; // a piece of a value given up on
            }
            let fits = of == value && n as usize == count && total as usize == rebuilt.len();
            let into = (at as usize).checked_add(data.len()).filter(|&end| end <= rebuilt.len());
            let (true, Some(end)) = (fits && (i as usize) < count, into) else {
                return Err(io::Error::other("a piece arrived that the sender did not send"));
            };
            rebuilt[at as usize..end].copy_from_slice(&data);
            arrived[i as usize] = true;
        }
        Ok(rebuilt
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&w| u32::from_le_bytes(w))
            .collect())
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        // The relay ends when the sender's connection closes.
        let _ = self.send.flush();
        let _ = self.send.get_ref().shutdown(Shutdown::Both);
        let _ = self.receive.get_ref().shutdown(Shutdown::Both);
        for t in self.relay.drain(..) {
            let _ = t.join();
        }
    }
}

/// The relay's receiving side: each piece as it comes in, with when it came, whole (its
/// length and bytes as sent), until the sender's connection closes.
fn take_in(inbound: TcpStream, tell: mpsc::Sender<(Instant, Vec<u8>)>) {
    let mut inbound = BufReader::new(inbound);
    loop {
        let mut len = [0; 8];
        if inbound.read_exact(&mut len).is_err() {
            return;
        }
        let n = u64::from_le_bytes(len);
        let mut piece = len.to_vec();
        if (&mut inbound).take(n).read_to_end(&mut piece).is_err() || piece.len() as u64 != n + 8 {
            return;
        }
        if tell.send((Instant::now(), piece)).is_err() {
            return;
        }
    }
}

/// The relay's sending side: each piece leaves once the link is free and it has gone through
/// it at the bandwidth, and arrives after the latency more; the order kept.
fn pass_on(outbound: TcpStream, held: mpsc::Receiver<(Instant, Vec<u8>)>, setting: Setting) {
    let mut outbound = BufWriter::new(outbound);
    let mut free = Instant::now();
    let mut next = held.recv().ok();
    while let Some((came, piece)) = next {
        let start = came.max(free);
        free = match setting.bytes_per_second {
            Some(b) => start + Duration::from_secs_f64(piece.len() as f64 / b),
            None => start,
        };
        let due = free + setting.latency;
        let now = Instant::now();
        if due > now {
            if outbound.flush().is_err() {
                return;
            }
            std::thread::sleep(due - now);
        }
        if outbound.write_all(&piece).is_err() {
            return;
        }
        RELAYED.fetch_add(piece.len() as u64, Ordering::SeqCst);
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
