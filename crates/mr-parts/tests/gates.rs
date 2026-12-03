//! Gates on edges. Every edge of the spine, spine-all-gpu and faces graphs gated in turn with
//! no latency gives the plain graph's frames (marked late too: the late graph's frames), or is
//! refused as a type mismatch, saying why. On the first edge of spine.graph that takes a gate
//! (found by trying, none named): latency L makes every frame take at least L with the same
//! frames, two gates add up, bandwidth B makes every frame take at least the bytes the relay
//! passed over B (the relay's sockets are real: it passes bytes every frame). The world's
//! asynchronous edge of spine-async.graph gated: the first frame runs before any value arrives,
//! which takes at least the latency, and each frame shows the plain graph's world after some
//! number of its values, never fewer than before and never more than arrived, each value set
//! once the one before is shown. With the option to make gated edges asynchronous, every in-frame
//! edge gated is either made so (and streams) or reported with why not, the world's edge made
//! so. The iterated edge of discover.graph (on the CPU) and discover-gpu.graph gated: it stays
//! iterated, frames equal the ungated ones (on the CPU the rounds' joined items too), and each
//! frame takes at least each gate's latency once per round, a round's values crossing it, the
//! empty one ending the rounds among them. The graph text names gates and their knobs; a knob a gate lacks is refused.
//! Loss: the edge out of spine.graph's node `prim` led through a planted pass-through whose
//! output is shown in its stored form: at loss 0 the plain frames; at loss 1 without resending
//! the reader gets zeros of the value's length and the frame runs; at loss 0.5 with a seed the
//! same holes every run, each piece's words either the plain run's or zeros, some of each;
//! resending, the plain frames, later (at least three latencies a frame: pieces, notice, pieces
//! again), the relays counting drops. Every edge of spine.graph gated at loss 0.3, in its frame
//! and late, the world's asynchronous edge of spine-async.graph too, runs or fails contained;
//! the iterated edge of discover.graph resending gives its plain frames. Every edge carrying
//! open functions of spine, spine-gpu, spine-all-gpu and spine-mesh-reference gated (latency 0
//! and 5 ms): the state they run over crosses (the relay passes bytes), with the stored value
//! they read where they read one (the triangles of spine-mesh-reference), and the frames are
//! the plain ones; late, the
//! late graph's (or the same mismatch); at loss 1 the frame runs or fails contained. A problem
//! of a gated edge names the edge, quoting names as given. Values set on an input led through a
//! gate to a planted node taking an asynchronous edge each arrive once, in order, however many
//! are set between frames, none again once frames run on; as many as the edge lets wait at the
//! gate (before any frame: the newest replacing the oldest, counted). An asynchronous gated
//! edge from a planted counting node or planted open functions, in the frame or in a producer:
//! the source's part never waits for the gate (decided by the order of events: three frames run
//! while the first value crosses, a producer runs again before it arrives); each value arrives
//! once, in order, what is neither arrived nor replaced at most what may wait on each side of
//! the gate. An edge observed in a producer (in its frame or asynchronous) is an output: the
//! arrivals reported are the edges' as drawn, no name the system gave. A program dropped while
//! a value crosses a gate of any latency is gone at once. Graphs are configured only by node
//! ids; no component is named.
use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use mr_parts::{Fed, image::Image};
use mr_core::graph::GateSpec;
use mr_core::graph::{End, NodeSpec};
use mr_core::{
    Access, Builds, Component, Domain, DynNode, EdgeHow, FnDecl, Graph, Io, Library, MakeComponent, Options, Out, Port, Program, Read,
    Write, gate,
};

const GRAPHS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs");
const SCREEN: [u32; 2] = [80, 50];
const FRAMES: usize = 3;
/// The world's values the asynchronous edge is seen to show.
const VALUES: usize = 4;

/// What this lock guards is process-wide: the gates' counters of bytes taken in, passed on
/// and pieces dropped (`gate::taken`, `gate::relayed`, `gate::dropped`, statics of the core's
/// gate module that every relay of the process adds to) and wall-clock timings, which a test
/// running beside another would disturb. Every test running a gate holds it: one at a time.
static SERIAL: Mutex<()> = Mutex::new(());

fn serial() -> MutexGuard<'static, ()> {
    SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn graph(name: &str) -> Graph {
    Graph::parse(&fs::read_to_string(format!("{GRAPHS}/{name}")).unwrap()).unwrap()
}

/// `p` fed the test world with 24 edits a frame.
fn edited(mut p: Fed) -> Fed {
    p.feeder.set("world", "edits", 24.0).unwrap();
    p
}

fn options() -> Options {
    Options {
        builds: Builds::Wait,
        ..Options::default()
    }
}

/// `g` compiled; `None` where its devices cannot be opened here.
fn compile_with(g: &Graph, lib: &Library, o: Options) -> Option<Result<Fed, Vec<mr_core::Invalid>>> {
    match Program::compile_with(g, lib, o).map(Fed::new).map(edited) {
        Err(e) if e.iter().all(|e| e.reason.contains("cannot be opened")) => None,
        made => Some(made),
    }
}

fn compile(g: &Graph, lib: &Library) -> Option<Result<Fed, Vec<mr_core::Invalid>>> {
    compile_with(g, lib, options())
}

fn shot(p: &mut Fed) -> Vec<Image> {
    frame(p, SCREEN)
        .unwrap_or_else(|f| panic!("{f}"))
        .into_iter()
        .map(|(_, i)| i)
        .collect()
}

fn frames(p: &mut Fed) -> Vec<Vec<Image>> {
    (0..FRAMES).map(|_| shot(p)).collect()
}

fn same(a: &[Vec<Image>], b: &[Vec<Image>]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(x, y)| x.len() == y.len() && x.iter().zip(y).all(|(i, j)| i.rgb == j.rgb))
}

fn gate(knobs: &[(&str, f64)]) -> GateSpec {
    GateSpec {
        knobs: knobs.iter().map(|(n, v)| (n.to_string(), *v)).collect(),
    }
}

fn gated(g: &Graph, k: usize, gates: Vec<GateSpec>) -> Graph {
    let mut with = g.clone();
    with.edges[k].gates = gates;
    with.edges[k].fuse = None;
    with
}

fn shown(e: &mr_core::graph::EdgeSpec) -> String {
    format!("{} -> {}", e.from, e.to)
}

/// A refusal of a gate on a type with nothing to send (no stored form, not open).
fn unsendable(e: &[mr_core::Invalid]) -> bool {
    e.iter().all(|e| e.reason.starts_with("mismatched types: a gate on an edge carrying"))
}

#[test]
fn every_edge_gated_without_latency_gives_the_plain_frames() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let _serial = serial();
    let lib = mr_parts::library();
    for name in ["spine.graph", "spine-all-gpu.graph", "faces.graph"] {
        let g = graph(name);
        let Some(plain) = compile(&g, &lib) else {
            eprintln!("SKIPPED: {name}");
            continue;
        };
        let want = frames(&mut plain.unwrap());
        let mut crossed = 0;
        for k in 0..g.edges.len() {
            let edge = shown(&g.edges[k]);
            let with = gated(&g, k, vec![gate(&[])]);
            let mut p = match compile(&with, &lib).unwrap() {
                Ok(p) => p,
                Err(e) => {
                    assert!(unsendable(&e), "{name}, {edge} gated: {e:?}");
                    continue;
                }
            };
            let report = p.edges().iter().find(|e| e.edge == edge).unwrap().clone();
            assert_eq!(report.gates.len(), 1, "{name}, {edge}: {report}");
            assert!(report.to_string().contains("through gate"), "{report}");
            assert!(same(&frames(&mut p), &want), "{name}, {edge} gated: frames differ");
            // From the previous frame, through the gate: the late graph's frames.
            let mut late = g.clone();
            late.edges[k].late = true;
            late.edges[k].fuse = None;
            let late_want = match compile(&late, &lib).unwrap() {
                Ok(mut p) => frames(&mut p),
                Err(_) => continue,
            };
            let mut late_gated = gated(&late, k, vec![gate(&[])]);
            late_gated.edges[k].late = true;
            let mut p = compile(&late_gated, &lib).unwrap().unwrap();
            let report = p.edges().iter().find(|e| e.edge == edge).unwrap();
            assert_eq!(report.how, EdgeHow::Late, "{name}, {edge}");
            assert!(same(&frames(&mut p), &late_want), "{name}, {edge} late, gated: frames differ");
            println!("{name}, {edge}: crosses a gate, in this frame and late");
            crossed += 1;
        }
        assert!(crossed > 0, "{name}: no edge takes a gate");
    }
}

/// spine.graph and the first of its edges that takes a gate.
fn spine() -> (Graph, usize, Vec<Vec<Image>>) {
    let lib = mr_parts::library();
    let g = graph("spine.graph");
    let want = frames(&mut compile(&g, &lib).unwrap().unwrap());
    let k = (0..g.edges.len())
        .find(|&k| compile(&gated(&g, k, vec![gate(&[])]), &lib).unwrap().is_ok())
        .expect("an edge that takes a gate");
    (g, k, want)
}

/// Each frame's time and the bytes the relays passed in it.
fn timed(p: &mut Fed) -> (Vec<Vec<Image>>, Vec<(Duration, u64)>) {
    let mut out = vec![];
    let mut times = vec![];
    for _ in 0..FRAMES {
        let (start, bytes) = (Instant::now(), gate::relayed());
        out.push(shot(p));
        times.push((start.elapsed(), gate::relayed() - bytes));
    }
    (out, times)
}

#[test]
fn latency_is_added_to_every_frame_and_gates_add_up() {
    let _serial = serial();
    let lib = mr_parts::library();
    let (g, k, want) = spine();
    let edge = shown(&g.edges[k]);
    for latencies in [vec![40.0], vec![25.0, 30.0]] {
        let gates = latencies.iter().map(|&l| gate(&[("latency", l)])).collect();
        let mut p = compile(&gated(&g, k, gates), &lib).unwrap().unwrap();
        let report = p.edges().iter().find(|e| e.edge == edge).unwrap();
        assert_eq!(report.gates.len(), latencies.len(), "{edge}");
        let (out, times) = timed(&mut p);
        assert!(same(&out, &want), "{edge} {latencies:?}: frames differ");
        let least = Duration::from_secs_f64(latencies.iter().sum::<f64>() / 1e3);
        for (t, bytes) in &times {
            assert!(*t >= least, "{edge} {latencies:?}: a frame took {t:?}");
            assert!(*bytes > 0, "{edge}: the relay passed nothing");
        }
        println!("{edge}, latencies {latencies:?} ms: frames took {times:?}");
    }
}

#[test]
fn bandwidth_paces_the_bytes() {
    let _serial = serial();
    let lib = mr_parts::library();
    let (g, k, want) = spine();
    let edge = shown(&g.edges[k]);
    let mb = 1.0;
    let mut p = compile(&gated(&g, k, vec![gate(&[("bandwidth", mb)])]), &lib)
        .unwrap()
        .unwrap();
    let (out, times) = timed(&mut p);
    assert!(same(&out, &want), "{edge}: frames differ");
    for (t, bytes) in &times {
        assert!(*bytes > 0, "{edge}: the relay passed nothing");
        let least = Duration::from_secs_f64(*bytes as f64 / (mb * 1e6));
        assert!(*t >= least, "{edge}: {bytes} bytes in {t:?} at {mb} MB/s");
    }
    println!("{edge} at {mb} MB/s: (frame time, bytes) {times:?}");
}

/// The values that arrived at the reader of the asynchronous edge `e`, reported under the
/// source it was drawn from whatever stands on it; no other node is reported.
fn arrived(p: &Program, e: &mr_core::graph::EdgeSpec) -> u64 {
    let all = p.arrived();
    assert!(all.iter().all(|(n, _)| *n == e.from.node), "{}: arrivals reported as {all:?}", shown(e));
    all.iter().map(|a| a.1).sum()
}

#[test]
fn a_gated_asynchronous_edge_never_holds_the_frame() {
    let _serial = serial();
    let lib = mr_parts::library();
    let g = graph("spine-async.graph");
    let k = g.edges.iter().position(|e| e.asynchronous).expect("an asynchronous edge");
    let edge = shown(&g.edges[k]);
    let mut sync = g.clone();
    sync.edges[k].asynchronous = false;
    sync.edges[k].knobs.clear();
    let mut plain = compile(&sync, &lib).unwrap().unwrap();
    let plain: Vec<Vec<Image>> = (0..VALUES).map(|_| shot(&mut plain)).collect();
    let mut late = sync.clone();
    late.edges[k].late = true;
    let empty = shot(&mut compile(&late, &lib).unwrap().unwrap());
    let latency = 150.0;
    let start = Instant::now();
    let mut p = compile(&gated(&g, k, vec![gate(&[("latency", latency)])]), &lib)
        .unwrap()
        .unwrap();
    let report = p.edges().iter().find(|e| e.edge == edge).unwrap();
    assert!(matches!(report.how, EdgeHow::Asynchronous { .. }), "{report}");
    assert_eq!(report.gates.len(), 1, "{report}");
    // Decided by the order of events, whatever the latency (0 alike): the world's value is
    // given before the first frame, the gates run from that frame on, and it takes what waited
    // at its start: a value in it was waited for. Only the gates may have taken a value (from
    // the edge's source), none the frame.
    let first = shot(&mut p);
    assert!(
        same(&[first], std::slice::from_ref(&empty)) && arrived(&p, &g.edges[k]) == 0,
        "{edge}: the frame waited for the gate: {:?}",
        p.arrived()
    );
    // The world's values a frame shows: never fewer than before, never more than arrived at the
    // frame (from the gates). Each value set crosses once; the next is set once the last is
    // shown, and the frames between are run without setting any.
    let (mut shows, mut set, mut first) = (0, 1, None);
    while shows < VALUES {
        assert!(start.elapsed() < Duration::from_secs(60), "{edge}: values stopped arriving");
        if shows == set {
            p.feeder.feed(&mut p.program).unwrap();
            set += 1;
        }
        let shown: Vec<Image> = match p.program.frame() {
            Ok(o) => mr_parts::images(&o, Some(SCREEN)).into_iter().map(|(_, i)| i).collect(),
            Err(f) => panic!("{f}"),
        };
        let at_frame = arrived(&p, &g.edges[k]);
        let most = (at_frame as usize).min(set);
        shows = (shows..=most)
            .find(|&m| same(std::slice::from_ref(&shown), std::slice::from_ref(if m == 0 { &empty } else { &plain[m - 1] })))
            .unwrap_or_else(|| panic!("{edge}: the frame shows none of {shows}..={most} values"));
        if most > 0 {
            first.get_or_insert(start.elapsed());
        }
    }
    let first = first.unwrap();
    assert!(first >= Duration::from_secs_f64(latency / 1e3), "{edge}: arrived after {first:?}");
    println!("{edge} gated, {latency} ms: the first value after {first:?}");
}

#[test]
fn the_option_makes_gated_edges_asynchronous_where_their_input_takes_it() {
    let _serial = serial();
    let lib = mr_parts::library();
    let g = graph("spine.graph");
    let forcing = Options {
        gates_async: true,
        ..options()
    };
    let (mut made, mut not) = (0, 0);
    for k in 0..g.edges.len() {
        let edge = shown(&g.edges[k]);
        let mut p = match compile_with(&gated(&g, k, vec![gate(&[])]), &lib, forcing).unwrap() {
            Ok(p) => p,
            Err(e) => {
                assert!(unsendable(&e), "{edge}: {e:?}");
                continue;
            }
        };
        let report = p.edges().iter().find(|e| e.edge == edge).unwrap().clone();
        match &report.forced {
            Some(Ok(())) => {
                assert!(matches!(report.how, EdgeHow::Asynchronous { .. }), "{report}");
                let start = Instant::now();
                while arrived(&p, &g.edges[k]) == 0 {
                    assert!(start.elapsed() < Duration::from_secs(60), "{edge}: nothing arrives");
                    shot(&mut p);
                }
                made += 1;
            }
            Some(Err(why)) => {
                assert!(why.contains("does not take an asynchronous edge"), "{report}");
                assert!(!matches!(report.how, EdgeHow::Asynchronous { .. }), "{report}");
                not += 1;
            }
            None => panic!("{edge}: the option not reported: {report}"),
        }
        println!("{report}");
        // Off, the same edge stays in its frame.
        let p = compile(&gated(&g, k, vec![gate(&[])]), &lib).unwrap().unwrap();
        let report = p.edges().iter().find(|e| e.edge == edge).unwrap();
        assert_eq!(report.forced, None, "{report}");
    }
    let world = g.edges.iter().position(|e| e.from.node == "world").unwrap();
    let mut p = compile_with(&gated(&g, world, vec![gate(&[])]), &lib, forcing)
        .unwrap()
        .unwrap();
    let edge = shown(&g.edges[world]);
    let report = p.edges().iter().find(|e| e.edge == edge).unwrap();
    assert_eq!(report.forced, Some(Ok(())), "the world's edge: {report}");
    shot(&mut p);
    assert!(made > 0 && not > 0, "made {made}, not {not}");
}

/// A node counting the calls of its functions (one a round) in its counter.
struct Counted(Box<dyn DynNode>, Arc<AtomicU64>);

impl DynNode for Counted {
    fn call(&mut self, function: usize, io: &mut Io) {
        self.1.fetch_add(1, Ordering::SeqCst);
        self.0.call(function, io);
    }
}

/// Component `make`, its nodes counting their calls in `rounds`.
fn counted(make: MakeComponent, rounds: Arc<AtomicU64>) -> MakeComponent {
    mr_core::component_maker(move || {
        let c = make();
        let (new, rounds) = (c.new.clone(), rounds.clone());
        Component { new: mr_core::node_maker(move |k| Box::new(Counted(new(k), rounds.clone()))), ..c }
    })
}

/// Every output of each frame, in its stored form.
fn stored_frames(p: &mut Fed) -> Vec<Vec<(String, Vec<u32>)>> {
    (0..FRAMES)
        .map(|_| {
            let out = frame_stored(p, SCREEN).unwrap_or_else(|f| panic!("{f}"));
            out.into_iter().map(|(n, w, _)| (n, w)).collect()
        })
        .collect()
}

#[test]
fn a_gate_on_an_iterated_edge_is_crossed_once_a_round() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let _serial = serial();
    let mut lib = mr_parts::library();
    let g = graph("discover.graph");
    let k = g.edges.iter().position(|e| e.iterated).expect("an iterated edge");
    let (edge, node) = (shown(&g.edges[k]), g.edges[k].to.node.clone());
    // The same graph, the calls of the node taking the rounds counted, the items fed back
    // read after the rounds too.
    let mut with_items = g.clone();
    with_items.outputs.push(("fed".into(), g.edges[k].from.clone()));
    let mut count = with_items.clone();
    let n = count.nodes.iter().position(|n| n.id == node).unwrap();
    let make = lib.components.iter().find(|(c, _)| *c == count.nodes[n].component).unwrap().1.clone();
    let calls = Arc::new(AtomicU64::new(0));
    lib.components.push(("counted", counted(make, calls.clone())));
    count.nodes[n].component = "counted".into();
    let mut plain = compile(&count, &lib).unwrap().unwrap();
    let mut rounds = vec![];
    let want: Vec<_> = (0..FRAMES)
        .map(|_| {
            calls.store(0, Ordering::SeqCst);
            let out = frame_stored(&mut plain, SCREEN).unwrap();
            rounds.push(calls.load(Ordering::SeqCst) as u32);
            out.into_iter().map(|(n, w, _)| (n, w)).collect::<Vec<_>>()
        })
        .collect();
    assert!(rounds.iter().all(|&r| r >= 3), "rounds: {rounds:?}");
    assert!(want[0].iter().any(|(n, w)| n == "fed" && !w.is_empty()));
    // Without latency, then with it, once and twice on the edge.
    for latencies in [vec![0.0], vec![30.0], vec![15.0, 20.0]] {
        let gates: Vec<_> = latencies.iter().map(|&l| gate(&[("latency", l)])).collect();
        let forcing = Options { gates_async: true, ..options() };
        let with = gated(&with_items, k, gates.clone());
        let mut p = compile_with(&with, &lib, forcing).unwrap().unwrap();
        let report = p.edges().iter().find(|e| e.edge == edge).unwrap();
        assert_eq!(report.how, EdgeHow::Iterated, "{report}");
        assert_eq!((report.gates.len(), &report.forced), (latencies.len(), &None), "{report}");
        assert_eq!(stored_frames(&mut p), want, "{edge} {latencies:?}: frames differ");
        let latency = Duration::from_secs_f64(latencies.iter().sum::<f64>() / 1e3);
        for name in ["discover.graph", "discover-gpu.graph"] {
            let g = graph(name);
            let Some(plain) = compile(&g, &lib) else {
                eprintln!("SKIPPED: {name}");
                continue;
            };
            let images = frames(&mut plain.unwrap());
            let k = g.edges.iter().position(|e| e.iterated).expect("an iterated edge");
            let mut p = compile(&gated(&g, k, gates.clone()), &lib).unwrap().unwrap();
            let (out, times) = timed(&mut p);
            assert!(same(&out, &images), "{name} {latencies:?}: frames differ");
            for ((t, bytes), &r) in times.iter().zip(&rounds) {
                assert!(*t >= latency * r, "{name} {latencies:?}: {r} rounds in {t:?}");
                assert!(*bytes > 0, "{name}: the relay passed nothing");
            }
            println!("{name}, latencies {latencies:?} ms, rounds {rounds:?}: frames took {times:?}");
        }
    }
}

#[test]
fn gates_are_written_on_edges() {
    let text = fs::read_to_string(format!("{GRAPHS}/spine-async.graph")).unwrap();
    let line = text.lines().find(|l| l.contains(" async")).unwrap();
    let bare = line.split(" waiting=").next().unwrap();
    let with = text.replace(line, &format!("{bare} waiting=2 gate latency=5 gate bandwidth=3 piece=500"));
    let g = Graph::parse(&with).unwrap();
    let e = g.edges.iter().find(|e| e.asynchronous).unwrap();
    assert_eq!(e.knobs, [("waiting".to_string(), 2.0)]);
    assert_eq!(e.gates, [gate(&[("latency", 5.0)]), gate(&[("bandwidth", 3.0), ("piece", 500.0)])]);
    assert_eq!(e.gates[0].knob("bandwidth"), Some(0.0), "the default");
    let lib = mr_parts::library();
    let p = Program::compile_with(&g, &lib, options()).map(Fed::new).unwrap();
    let report = p.edges().iter().find(|r| r.edge == shown(e)).unwrap().to_string();
    assert!(
        report.contains("waiting=2")
            && report.contains("through gate latency=5 ms bandwidth=unlimited")
            && report.contains("through gate latency=0 ms bandwidth=3 MB/s piece=500 bytes loss=0 seed=0 resend=0"),
        "{report}"
    );
    for (bad, why) in [
        ("gate speed=3", "a gate has no knob `speed`"),
        ("gate latency=-1", "`latency` is milliseconds from 0"),
        ("gate piece=0.5", "`piece` is a whole number"),
        ("gate loss=2", "`loss` is a share from 0 to 1"),
        ("gate resend=0.5", "`resend` is 0 or 1"),
        ("gate loss=1 resend=1", "never delivers"),
        ("fuse gate", "a gated edge is never fused"),
    ] {
        let g = Graph::parse(&text.replace(" async waiting=inf", &format!(" {bad}"))).unwrap();
        let e = Program::compile_with(&g, &lib, options()).map(Fed::new).err().unwrap();
        assert!(e.iter().any(|e| e.reason.contains(why)), "{bad}: {e:?}");
    }
}

/// One frame of `p` at the frame size `s` (its size inputs set first): the outputs an observer
/// shows, as images.
#[allow(dead_code)]
fn frame(p: &mut Fed, s: [u32; 2]) -> Result<Vec<(String, Image)>, mr_core::Failure> {
    // A failed program refuses inputs; its frame says why.
    let _ = mr_parts::set_size(p, s);
    p.frame().map(|o| mr_parts::images(&o, Some(s)))
}

/// One frame of `p` at the frame size `s` (its size inputs set first): every output's words.
#[allow(dead_code)]
fn frame_stored(p: &mut Fed, s: [u32; 2]) -> Result<Vec<(String, Vec<u32>, mr_core::Stored)>, mr_core::Failure> {
    // A failed program refuses inputs; its frame says why.
    let _ = mr_parts::set_size(p, s);
    p.frame_stored()
}

/// A planted node reading its input whole and writing it again through the stored form of the
/// element its port (of the type it passes) holds (the bits of the parts held,
/// [`mr_core::Parts`]).
struct Pass(u32, Port);

impl DynNode for Pass {
    fn call(&mut self, _: usize, io: &mut Io) {
        let stored = self.1.holding(self.0).stored.unwrap();
        let words = (stored.upload)(io.value(0).expect("connected"));
        io.put_value(0, (stored.download)(&words, None));
    }
}

/// The planted pass-through of type `ty`: input `in`, output `out` carrying it.
fn pass(ty: Port) -> Component {
    let port = |name| Port { name, within: vec![], carries: vec![], ..ty.clone() };
    Component {
        doc: "Passes its input on.",
        inputs: vec![port("in")],
        outputs: vec![port("out").carries("in")],
        knobs: vec![],
        functions: vec![FnDecl {
            name: "pass",
            domain: Domain::Once,
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: mr_parts::library().apis.iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect(),
        }],
        new: mr_core::node_maker(move |k| {
            let parts = ty.parts.as_ref().map_or(&[][..], |p| p.parts);
            Box::new(Pass((0..parts.len()).filter(|&b| k.output_holds(0, parts[b].name)).fold(0, |m, b| m | 1 << b), ty.clone()))
        }),
        code: vec![],
        meta: &[],
        known: mr_core::known_maker(mr_core::known::none),
        cases: Default::default(),
    }
}

/// spine.graph with the edge out of `prim` led through a planted pass-through (`pass`), its
/// first part gated by `gates` and the pass-through's output shown as `crossed`; the library
/// with the pass-through.
fn through_pass(gates: Vec<GateSpec>) -> (Graph, Library) {
    let mut lib = mr_parts::library();
    let mut g = graph("spine.graph");
    let k = g.edges.iter().position(|e| e.from.node == "prim").expect("an edge out of prim");
    let from = g.edges[k].from.clone();
    let spec = g.nodes.iter().find(|n| n.id == from.node).unwrap();
    let ty = lib.component(&spec.component).unwrap().outputs.into_iter().find(|p| p.name == from.port).unwrap();
    lib.components.push(("planted_pass", mr_core::component_maker(move || pass(ty.clone()))));
    g.nodes.push(NodeSpec {
        id: "pass".into(),
        component: "planted_pass".into(),
        knobs: vec![],
        kernel: None,
        api: None,
        on: vec![],
    });
    let mut out = g.edges[k].clone();
    out.from = End { node: "pass".into(), port: "out".into() };
    g.edges[k].to = End { node: "pass".into(), port: "in".into() };
    g.edges[k].gates = gates;
    g.edges[k].fuse = None;
    g.edges.push(out);
    g.outputs.push(("crossed".into(), End { node: "pass".into(), port: "out".into() }));
    (g, lib)
}

/// Each frame's words of the output `crossed`, the image's words, and the frame's time.
fn crossed(p: &mut Fed) -> Vec<(Vec<u32>, Vec<u32>, Duration)> {
    (0..FRAMES)
        .map(|_| {
            let start = Instant::now();
            let out = frame_stored(p, SCREEN).unwrap_or_else(|f| panic!("{f}"));
            let t = start.elapsed();
            let get = |want: bool| out.iter().find(|(n, ..)| (n == "crossed") == want).unwrap().1.clone();
            (get(true), get(false), t)
        })
        .collect()
}

fn run_through(gates: Vec<GateSpec>) -> Vec<(Vec<u32>, Vec<u32>, Duration)> {
    let (g, lib) = through_pass(gates);
    crossed(&mut compile(&g, &lib).unwrap().unwrap())
}

#[test]
fn a_lossy_gate_leaves_zeros_where_pieces_were_lost() {
    let _serial = serial();
    let plain = run_through(vec![]);
    assert!(plain.iter().all(|(w, ..)| w.iter().any(|&x| x != 0)), "plain values hold something");
    let same_as_plain = |got: &[(Vec<u32>, Vec<u32>, Duration)]| {
        got.iter().zip(&plain).all(|(a, b)| a.0 == b.0 && a.1 == b.1)
    };
    // No loss: today's frames.
    assert!(same_as_plain(&run_through(vec![gate(&[("loss", 0.0)])])), "loss 0");
    // All lost: zeros of the value's length, and the frame runs on them.
    let dropped = gate::dropped();
    let all = run_through(vec![gate(&[("loss", 1.0)])]);
    assert!(gate::dropped() > dropped, "nothing dropped");
    for ((w, image, _), (pw, pimage, _)) in all.iter().zip(&plain) {
        assert_eq!(w.len(), pw.len(), "the length travels");
        assert!(w.iter().all(|&x| x == 0), "loss 1: not all zeros");
        assert_ne!(image, pimage, "loss 1: the image as the plain one");
    }
    // Half lost, seeded: the same holes every run; each piece the plain run's or zeros.
    let piece = 400;
    let half = || run_through(vec![gate(&[("loss", 0.5), ("seed", 7.0), ("piece", piece as f64)])]);
    let (one, two) = (half(), half());
    assert!(one.iter().zip(&two).all(|(a, b)| a.0 == b.0 && a.1 == b.1), "holes differ between runs");
    let (mut kept, mut lost) = (0, 0);
    for ((w, ..), (pw, ..)) in one.iter().zip(&plain) {
        assert_eq!(w.len(), pw.len());
        for (got, want) in w.chunks(piece / 4).zip(pw.chunks(piece / 4)) {
            if got.iter().all(|&x| x == 0) && want.iter().any(|&x| x != 0) {
                lost += 1;
            } else {
                assert_eq!(got, want, "a piece neither arrived nor lost");
                kept += 1;
            }
        }
    }
    assert!(kept > 0 && lost > 0, "pieces kept {kept}, lost {lost}");
    println!("loss 0.5, seed 7: {kept} pieces kept, {lost} lost over {FRAMES} frames");
    // Resending: complete, late.
    let latency = 20.0;
    let base = run_through(vec![gate(&[("latency", latency)])]);
    let dropped = gate::dropped();
    let resent = run_through(vec![gate(&[("latency", latency), ("loss", 0.5), ("resend", 1.0)])]);
    assert!(gate::dropped() > dropped, "resending: nothing dropped");
    assert!(same_as_plain(&resent), "resending: frames differ");
    for (r, b) in resent.iter().zip(&base) {
        assert!(r.2 >= Duration::from_secs_f64(3.0 * latency / 1e3), "resent in {:?}", r.2);
        assert!(b.2 >= Duration::from_secs_f64(latency / 1e3), "without loss in {:?}", b.2);
    }
    let times = |v: &[(Vec<u32>, Vec<u32>, Duration)]| v.iter().map(|x| x.2).collect::<Vec<_>>();
    println!("{latency} ms: without loss {:?}, resending at 0.5 {:?}", times(&base), times(&resent));
}

#[test]
fn every_edge_at_loss_runs_or_fails_contained() {
    let _serial = serial();
    let lib = mr_parts::library();
    let lossy = || vec![gate(&[("loss", 0.3), ("seed", 3.0), ("piece", 64.0)])];
    let g = graph("spine.graph");
    let (mut ran, mut failed) = (0, vec![]);
    for k in 0..g.edges.len() {
        for late in [false, true] {
            let edge = shown(&g.edges[k]);
            let mut with = gated(&g, k, lossy());
            with.edges[k].late |= late;
            let mut p = match compile(&with, &lib).unwrap() {
                Ok(p) => p,
                Err(e) => {
                    assert!(late || unsendable(&e), "{edge}: {e:?}");
                    continue;
                }
            };
            for _ in 0..FRAMES {
                match frame(&mut p, SCREEN) {
                    Ok(_) => ran += 1,
                    Err(f) => {
                        println!("{edge} (late {late}) at loss 0.3 failed, contained: {f}");
                        failed.push(edge.clone());
                        break;
                    }
                }
            }
        }
    }
    println!("spine at loss 0.3: {ran} frames ran; failed contained: {failed:?}");
    assert!(ran > 0);
    // The world's asynchronous edge: frames run while values arrive with holes.
    let g = graph("spine-async.graph");
    let k = g.edges.iter().position(|e| e.asynchronous).expect("an asynchronous edge");
    let mut p = compile(&gated(&g, k, lossy()), &lib).unwrap().unwrap();
    let start = Instant::now();
    while arrived(&p, &g.edges[k]) < 2 {
        assert!(start.elapsed() < Duration::from_secs(60), "values stopped arriving");
        if let Err(f) = frame(&mut p, SCREEN) {
            println!("spine-async's world edge at loss 0.3 failed, contained: {f}");
            break;
        }
    }
    // The iterated edge, resending: its plain frames.
    let g = graph("discover.graph");
    let k = g.edges.iter().position(|e| e.iterated).expect("an iterated edge");
    let want = frames(&mut compile(&g, &lib).unwrap().unwrap());
    let resend = vec![gate(&[("loss", 0.5), ("resend", 1.0), ("piece", 64.0)])];
    let mut p = compile(&gated(&g, k, resend), &lib).unwrap().unwrap();
    assert!(same(&frames(&mut p), &want), "discover's iterated edge resending: frames differ");
}

/// Whether `e` (an output of a node of `g`) carries open functions.
fn open(lib: &Library, g: &Graph, e: &End) -> bool {
    let Some(node) = g.nodes.iter().find(|n| n.id == e.node) else { return false };
    let Some(c) = lib.component(&node.component) else { return false };
    let Some(port) = c.outputs.iter().position(|p| p.name == e.port) else { return false };
    c.functions.iter().any(|f| f.writes.contains(&Write::Output { port, how: Out::Callable }))
}

#[test]
fn every_open_edge_gated_carries_the_state_its_functions_run_over() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let _serial = serial();
    let lib = mr_parts::library();
    let mut crossed = 0;
    for name in ["spine.graph", "spine-gpu.graph", "spine-all-gpu.graph", "spine-mesh-reference.graph"] {
        let g = graph(name);
        let Some(plain) = compile(&g, &lib) else {
            eprintln!("SKIPPED: {name}");
            continue;
        };
        let want = frames(&mut plain.unwrap());
        for k in (0..g.edges.len()).filter(|&k| open(&lib, &g, &g.edges[k].from)) {
            let edge = shown(&g.edges[k]);
            for latency in [0.0, 5.0] {
                // In the frame: the state crosses, the far side's nodes made again over it are
                // called, and the frames are the plain ones.
                let with = gated(&g, k, vec![gate(&[("latency", latency)])]);
                let mut p = compile(&with, &lib).unwrap().unwrap_or_else(|e| panic!("{name}, {edge} gated: {e:?}"));
                let report = p.edges().iter().find(|e| e.edge == edge).unwrap().clone();
                assert_eq!(report.gates.len(), 1, "{name}, {edge}: {report}");
                assert!(matches!(report.how, EdgeHow::Called | EdgeHow::CompiledIn), "{name}, {edge}: {report}");
                let bytes = gate::relayed();
                assert!(same(&frames(&mut p), &want), "{name}, {edge} gated at {latency} ms: frames differ");
                assert!(gate::relayed() > bytes, "{name}, {edge}: the relay passed nothing");
                // From the frame before, through the gate: as the late edge ungated, or refused
                // as it is (a type stating no empty value).
                let mut late = g.clone();
                late.edges[k].late = true;
                let mut late_gated = with.clone();
                late_gated.edges[k].late = true;
                match (compile(&late, &lib).unwrap(), compile(&late_gated, &lib).unwrap()) {
                    (Ok(mut l), Ok(mut lg)) => {
                        assert!(same(&frames(&mut lg), &frames(&mut l)), "{name}, {edge} late, gated at {latency} ms: frames differ");
                    }
                    (Err(a), Err(b)) => {
                        // Said of the edge and its source, gated or not.
                        let said = |e: &[mr_core::Invalid]| {
                            e.iter().map(|e| (e.at.clone(), e.reason.replace(" (through gate 1)", ""))).collect::<Vec<_>>()
                        };
                        assert_eq!(said(&a), said(&b), "{name}, {edge} late");
                        assert!(b[0].reason.contains(&format!("{} (through gate 1) carries", g.edges[k].from)), "{b:?}");
                    }
                    (l, lg) => panic!("{name}, {edge} late: ungated {:?}, gated {:?}", l.err(), lg.err()),
                }
            }
            // Every piece lost: the far side's nodes take all-zero words; the frame runs or
            // fails contained.
            let mut p = compile(&gated(&g, k, vec![gate(&[("loss", 1.0)])]), &lib).unwrap().unwrap();
            for _ in 0..FRAMES {
                if let Err(f) = frame(&mut p, SCREEN) {
                    println!("{name}, {edge} at loss 1 failed, contained: {f}");
                    break;
                }
            }
            println!("{name}, {edge}: its state crosses a gate, in this frame and late");
            crossed += 1;
        }
    }
    assert!(crossed > 0, "no open edge crossed a gate");
}

/// The open edges whose functions those of edge `k`'s source call, at any depth.
fn called_edges(lib: &Library, g: &Graph, k: usize) -> Vec<usize> {
    let (mut found, mut nodes) = (vec![], vec![g.edges[k].from.node.clone()]);
    while let Some(n) = nodes.pop() {
        for (j, e) in g.edges.iter().enumerate() {
            if e.to.node == n && j != k && !found.contains(&j) && open(lib, g, &e.from) {
                found.push(j);
                nodes.push(e.from.node.clone());
            }
        }
    }
    found
}

#[test]
fn open_functions_crossing_a_gate_call_late_ones_as_ungated() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let _serial = serial();
    let lib = mr_parts::library();
    let mut crossed = 0;
    for name in ["spine.graph", "spine-gpu.graph", "spine-all-gpu.graph", "spine-mesh-reference.graph"] {
        let g = graph(name);
        if compile(&g, &lib).is_none() {
            eprintln!("SKIPPED: {name}");
            continue;
        }
        for k in (0..g.edges.len()).filter(|&k| open(&lib, &g, &g.edges[k].from)) {
            for j in called_edges(&lib, &g, k) {
                // The called edge late: the crossing functions call what it held as the frame
                // before ended (its type's empty value in the first frame), as ungated.
                let mut late = g.clone();
                late.edges[j].late = true;
                let want = match compile(&late, &lib).unwrap() {
                    Ok(mut p) => frames(&mut p),
                    Err(e) => {
                        println!("{name}, {} late: refused ungated: {e:?}", shown(&g.edges[j]));
                        continue;
                    }
                };
                let what = format!("{name}, {} gated calling {} late", shown(&g.edges[k]), shown(&g.edges[j]));
                for latency in [0.0, 5.0] {
                    let with = gated(&late, k, vec![gate(&[("latency", latency)])]);
                    let mut p = compile(&with, &lib).unwrap().unwrap_or_else(|e| panic!("{what}: {e:?}"));
                    assert!(same(&frames(&mut p), &want), "{what} at {latency} ms: frames differ");
                }
                println!("{what}: as ungated");
                crossed += 1;
            }
        }
    }
    assert!(crossed > 0, "no gated open edge called a late one");
}

#[test]
fn a_problem_of_a_gated_edge_is_said_of_the_edge_and_quotes_names_as_given() {
    let (mut g, lib) = through_pass(vec![gate(&[])]);
    let k = g.edges.iter().position(|e| !e.gates.is_empty()).expect("gated");
    let edge = shown(&g.edges[k]);
    // Two outputs of one name; the name reads as what the system calls the gate's end.
    let name = format!("gate 1 of {edge}.{}", g.edges[k].from.port);
    g.edges[k].observe = Some(name.clone());
    g.outputs[0].0 = name.clone();
    let e = compile(&g, &lib).expect("a CPU").err().expect("refused");
    assert_eq!(e.len(), 1, "{e:?}");
    assert_eq!((e[0].at.as_str(), e[0].reason.clone()), (edge.as_str(), format!("observed as `{name}`, a name another output has")));
}

/// Numbers, one word each.
fn numbers(name: &'static str) -> Port {
    Port::of::<Vec<u32>>(name).stored(mr_core::Stored {
        words: 1,
        types: &[],
        shared: None,
        upload: |v| v.downcast_ref::<Vec<u32>>().expect("numbers").clone(),
        download: |w, _| Box::new(w.to_vec()),
        measure: None,
        fields: &[],
    })
}

/// A planted node giving on what it read: in a frame where no value arrived, no numbers.
struct Shown;

impl DynNode for Shown {
    fn call(&mut self, _: usize, io: &mut Io) {
        let value = io.input::<Vec<u32>>(0).clone();
        io.put_value(0, Box::new(value));
    }
}

/// Input `in` taking an asynchronous edge, output `out` giving on what it read.
fn shown_node() -> Component {
    Component {
        doc: "Gives on what it read.",
        inputs: vec![numbers("in").asynchronous()],
        outputs: vec![numbers("out")],
        knobs: vec![],
        functions: vec![FnDecl {
            name: "run",
            domain: Domain::Once,
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: false,
            apis: mr_parts::library().apis.iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect(),
        }],
        new: mr_core::node_maker(|_| Box::new(Shown)),
        code: vec![],
        meta: &[],
        known: mr_core::known_maker(mr_core::known::none),
        cases: Default::default(),
    }
}

/// Input `k` led to the planted `f` over an asynchronous edge on which `waiting` may wait,
/// through a gate of 5 ms; `f`'s value the output.
fn set_through_a_gate(waiting: &str) -> Program {
    let mut lib = mr_parts::library();
    lib.components.push(("shown", mr_core::component_maker(shown_node)));
    let text = format!(
        "input k : Vec<u32>\nnode f = shown\nedge k -> f.in async waiting={waiting} gate latency=5\noutput f = f.out\n"
    );
    Program::compile_with(&Graph::parse(&text).unwrap(), &lib, options()).unwrap_or_else(|e| panic!("{e:?}"))
}

fn set(p: &mut Program, value: u32) {
    p.set_input("k", &mr_core::InputElement::of("Vec<u32>", &[]), vec![value]).unwrap();
}

/// Runs frames of `p` until `done` holds of the numbers that arrived so far, adding those of
/// each frame to `got`.
fn arrive(p: &mut Program, got: &mut Vec<u32>, done: impl Fn(&[u32]) -> bool) {
    let start = Instant::now();
    while !done(got) {
        assert!(start.elapsed() < Duration::from_secs(30), "arrived {got:?}");
        got.extend(p.frame_stored().unwrap_or_else(|f| panic!("{f}")).remove(0).1);
    }
}

/// Values the caller sets on an input led through a gate to a node taking an asynchronous edge
/// wait as they would ungated: set before any frame, between frames, several between two, each
/// arrives once, in order, none lost; frames run on after the last, the gate is never passed
/// again with one.
#[test]
fn every_value_set_through_a_gate_arrives_once_in_order() {
    let _serial = serial();
    let mut p = set_through_a_gate("inf");
    let mut got = vec![];
    (1..=5).for_each(|v| set(&mut p, v));
    for v in 6..=20 {
        set(&mut p, v);
        if v % 3 == 0 {
            got.extend(p.frame_stored().unwrap_or_else(|f| panic!("{f}")).remove(0).1);
        }
    }
    arrive(&mut p, &mut got, |got| got.len() >= 20);
    for _ in 0..20 {
        got.extend(p.frame_stored().unwrap_or_else(|f| panic!("{f}")).remove(0).1);
    }
    assert_eq!(got, (1..=20).collect::<Vec<u32>>());
    assert_eq!(p.replaced(), []);
}

/// As many values as `waiting` lets wait for the gate: set before any frame, the newest replace
/// the oldest, counted, and the rest arrive in order. Set while frames run, every value either
/// arrives or is counted replaced, those arriving in order: at most the values waiting at each
/// side of the gate.
#[test]
fn values_set_through_a_gate_wait_as_many_as_the_edge_lets() {
    let _serial = serial();
    let mut p = set_through_a_gate("2");
    let mut got = vec![];
    (1..=10).for_each(|v| set(&mut p, v));
    assert_eq!(p.replaced(), [("k".to_string(), 8)]);
    arrive(&mut p, &mut got, |got| got.len() >= 2);
    for _ in 0..20 {
        got.extend(p.frame_stored().unwrap_or_else(|f| panic!("{f}")).remove(0).1);
    }
    assert_eq!(got, [9, 10]);
    (11..=30).for_each(|v| set(&mut p, v));
    let replaced = |p: &Program| p.replaced().iter().map(|r| r.1).sum::<u64>() as usize;
    let start = Instant::now();
    while got.len() + replaced(&p) < 30 {
        assert!(start.elapsed() < Duration::from_secs(30), "arrived {got:?}, replaced {}", replaced(&p));
        got.extend(p.frame_stored().unwrap_or_else(|f| panic!("{f}")).remove(0).1);
    }
    let late = &got[2..];
    assert!(late.windows(2).all(|w| w[0] < w[1]) && late.last() == Some(&30), "{got:?}");
    assert!((2..=4).contains(&late.len()), "{got:?}");
}

/// Runs of the planted counting sources so far, one count to a test.
type Counts = Arc<AtomicU64>;

/// Gives [1], [2], [3], ... one a run, counting its runs in its [`Counts`].
struct Count(Counts);

impl DynNode for Count {
    fn call(&mut self, _: usize, io: &mut Io) {
        let n = self.0.fetch_add(1, Ordering::SeqCst) as u32 + 1;
        io.put_value(0, Box::new(vec![n]));
    }
}

fn native() -> Vec<&'static str> {
    mr_parts::library().apis.iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect()
}

/// No input; output `out` giving the next number each run.
fn count_node(counts: Counts) -> Component {
    Component {
        doc: "Counts its runs.",
        inputs: vec![],
        outputs: vec![numbers("out")],
        knobs: vec![],
        functions: vec![FnDecl {
            name: "run",
            domain: Domain::Once,
            reads: vec![],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: false,
            apis: native(),
        }],
        new: mr_core::node_maker(move |_| Box::new(Count(counts.clone()))),
        code: vec![],
        meta: &[],
        known: mr_core::known_maker(mr_core::known::none),
        cases: Default::default(),
    }
}

/// A planted type of open functions (a function of a number), its empty value giving 0.
type Opened = std::sync::Arc<dyn Fn(u32) -> u32 + Send + Sync>;

fn opened(name: &'static str) -> Port {
    Port::of::<Opened>(name).empty(mr_core::Empty {
        native: || Box::new(std::sync::Arc::new(|_: u32| 0u32) as Opened),
        code: &[],
        offers: &[],
    })
}

/// A count as its state, raised each run (counted in its [`Counts`]); its open functions add it.
struct Opens(u32, Counts);

impl DynNode for Opens {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            self.0 = self.1.fetch_add(1, Ordering::SeqCst) as u32 + 1;
            return;
        }
        let count = self.0;
        io.put::<Opened>(0, std::sync::Arc::new(move |x: u32| x + count));
    }
    fn words_version(&self) -> u64 {
        self.0 as u64
    }
    fn words(&self) -> Vec<Vec<u32>> {
        vec![vec![self.0]]
    }
    fn takes_words(&self) -> bool {
        true
    }
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        self.0 = words[0][0];
    }
}

/// No input; output `out` of open functions adding the count of its runs.
fn opens_node(counts: Counts) -> Component {
    Component {
        doc: "Counts its runs; its open functions add the count.",
        inputs: vec![],
        outputs: vec![opened("out")],
        knobs: vec![],
        functions: vec![
            FnDecl { name: "tick", domain: Domain::Once, reads: vec![Read::State], writes: vec![Write::State], pure: false, apis: native() },
            FnDecl {
                name: "f",
                domain: Domain::Open,
                reads: vec![Read::State],
                writes: vec![Write::Output { port: 0, how: Out::Callable }],
                pure: true,
                apis: native(),
            },
        ],
        new: mr_core::node_maker(move |_| Box::new(Opens(0, counts.clone()))),
        code: vec![],
        meta: &[],
        known: mr_core::known_maker(mr_core::known::none),
        cases: Default::default(),
    }
}

/// Gives what the open functions it takes give for 0, where nonzero.
struct Asks;

impl DynNode for Asks {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v = io.input::<Opened>(0)(0);
        io.put_value(0, Box::new(if v == 0 { vec![] } else { vec![v] }));
    }
}

/// Input `in` taking open functions asynchronously, output `out` what they give for 0.
fn asks_node() -> Component {
    Component {
        doc: "Asks the open functions it takes.",
        inputs: vec![opened("in").asynchronous()],
        outputs: vec![numbers("out")],
        knobs: vec![],
        functions: vec![FnDecl {
            name: "run",
            domain: Domain::Once,
            reads: vec![Read::Input { input: 0, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: false,
            apis: native(),
        }],
        new: mr_core::node_maker(|_| Box::new(Asks)),
        code: vec![],
        meta: &[],
        known: mr_core::known_maker(mr_core::known::none),
        cases: Default::default(),
    }
}

/// The kinds of source an asynchronous gated edge can leave from (beside an input node): what
/// it is, whether it is in the frame, and the graph's text with the edge `src.out -> f.in`
/// written `EDGE`, the reader's output `f`.
const SOURCES: [(&str, bool, &str); 4] = [
    ("the frame", true, "node src = count\nnode f = shown\nEDGE\noutput src = src.out\noutput f = f.out\n"),
    ("a producer", false, "node src = count\nnode f = shown\nEDGE\noutput f = f.out\n"),
    (
        "open functions of the frame",
        true,
        "node src = opens\nnode f = asks\nnode h = asks\nedge src.out -> h.in\nEDGE\noutput f = f.out\noutput h = h.out\n",
    ),
    ("open functions of a producer", false, "node src = opens\nnode f = asks\nEDGE\noutput f = f.out\n"),
];

/// `text` with its edge asynchronous on which `waiting` may wait, gated at `latency` ms.
fn gated_source(counts: &Counts, text: &str, waiting: &str, latency: u32) -> Program {
    let mut lib = mr_parts::library();
    lib.components.extend([
        ("shown", mr_core::component_maker(shown_node)),
        ("count", { let counts = counts.clone(); mr_core::component_maker(move || count_node(counts.clone())) }),
        ("opens", { let counts = counts.clone(); mr_core::component_maker(move || opens_node(counts.clone())) }),
        ("asks", mr_core::component_maker(asks_node)),
    ]);
    let edge = format!("edge src.out -> f.in async waiting={waiting} gate latency={latency}");
    counts.store(0, Ordering::SeqCst);
    Program::compile_with(&Graph::parse(&text.replace("EDGE", &edge)).unwrap(), &lib, options())
        .unwrap_or_else(|e| panic!("{e:?}"))
}

/// The numbers the reader `f` gave in a frame of `p`.
fn at_f(p: &mut Program) -> Vec<u32> {
    let out = p.frame_stored().unwrap_or_else(|f| panic!("{f}"));
    out.into_iter().find(|o| o.0 == "f").expect("an output f").1
}

/// Whatever the edge leaves from, its source's part never waits for the gate, decided by the
/// order of events: the frame runs three times while the first value crosses (none arrived);
/// a producer runs again before its first value arrived (frames run meanwhile, none showing
/// it). The latency only holds the value: no deadline is raced (30 s bound a hang).
#[test]
fn the_source_of_a_gated_asynchronous_edge_never_waits_for_the_gate() {
    let _serial = serial();
    let counts = Counts::default();
    for (kind, framed, text) in SOURCES {
        let mut p = gated_source(&counts, text, "1", 2000);
        for _ in 0..3 {
            assert!(at_f(&mut p).is_empty(), "{kind}: a value arrived before the source ran on");
        }
        let start = Instant::now();
        while !framed && counts.load(Ordering::SeqCst) < 2 {
            assert!(start.elapsed() < Duration::from_secs(30), "{kind}: the producer never ran again");
            assert!(at_f(&mut p).is_empty(), "{kind}: the producer waited for the gate");
        }
    }
}

/// Whatever the edge leaves from, each value arrives once, in order, as many waiting as the
/// edge's knob lets: what the source gave and neither arrived nor was replaced is at most what
/// waits at each side of the gate (`waiting` each), crosses it and is held by each part; with
/// nothing replaced (a producer waits for room; the frame with `inf`), every value arrives.
#[test]
fn every_value_through_a_gated_asynchronous_edge_arrives_once_in_order() {
    let _serial = serial();
    let counts = Counts::default();
    for (kind, framed, text) in SOURCES {
        for waiting in ["1", "2", "inf"] {
            if !framed && waiting == "inf" {
                // A producer would run without end.
                continue;
            }
            let mut p = gated_source(&counts, text, waiting, 3);
            let (mut got, start) = (vec![], Instant::now());
            while got.len() < 12 {
                assert!(start.elapsed() < Duration::from_secs(30), "{kind}, waiting={waiting}: arrived {got:?}");
                got.extend(at_f(&mut p));
                let replaced = p.replaced().iter().map(|r| r.1).sum::<u64>();
                let given = counts.load(Ordering::SeqCst);
                assert!(got.windows(2).all(|w| w[0] < w[1]), "{kind}, waiting={waiting}: {got:?}");
                if !framed || waiting == "inf" {
                    assert_eq!(replaced, 0, "{kind}, waiting={waiting}");
                    assert!(got.iter().copied().eq(1..=got.len() as u32), "{kind}, waiting={waiting}: {got:?}");
                }
                if waiting != "inf" {
                    let most = 2 * waiting.parse::<u64>().unwrap() + 3;
                    let away = given - got.len() as u64 - replaced;
                    assert!(away <= most, "{kind}, waiting={waiting}: {given} given, {got:?} arrived, {replaced} replaced");
                }
            }
        }
    }
}

/// Arrivals and replaced values are reported by the edge as drawn, whatever the system stood on
/// it: under its source node alone, the arrivals being the values its reader took (an input
/// node's and the other kinds of source).
#[test]
fn arrivals_through_gates_are_reported_by_the_edge_drawn() {
    let _serial = serial();
    let counts = Counts::default();
    let mut p = set_through_a_gate("2");
    (1..=10).for_each(|v| set(&mut p, v));
    let mut got = vec![];
    arrive(&mut p, &mut got, |got| got.len() >= 2);
    for _ in 0..5 {
        got.extend(p.frame_stored().unwrap_or_else(|f| panic!("{f}")).remove(0).1);
    }
    assert_eq!(got, [9, 10]);
    let k = |n: u64| vec![("k".to_string(), n)];
    assert_eq!((p.arrived(), p.replaced()), (k(2), k(8)));
    for (kind, _, text) in SOURCES {
        let mut p = gated_source(&counts, text, "2", 3);
        let (mut got, start) = (vec![], Instant::now());
        while got.len() < 5 {
            assert!(start.elapsed() < Duration::from_secs(30), "{kind}: arrived {got:?}");
            got.extend(at_f(&mut p));
        }
        assert_eq!(p.arrived(), [("src".to_string(), got.len() as u64)], "{kind}");
        assert!(p.replaced().iter().all(|(n, _)| n == "src"), "{kind}: {:?}", p.replaced());
    }
}

/// An observation of an edge a producer runs is an output of the frame, no asynchronous edge:
/// its values reach the frame's caller, and the arrivals are only those of the edges as drawn,
/// under their source nodes (`src`'s edge to `m` observed in the producer, in its frame and
/// asynchronous, read by another producer; `m`'s edge to the frame's `f`).
#[test]
fn an_observation_in_a_producer_is_no_arrival() {
    let _serial = serial();
    let counts = Counts::default();
    let mut lib = mr_parts::library();
    lib.components.extend([("shown", mr_core::component_maker(shown_node)), ("count", { let counts = counts.clone(); mr_core::component_maker(move || count_node(counts.clone())) })]);
    for (timing, sources) in [("", ["m"].as_slice()), (" async", ["m", "src"].as_slice())] {
        let text = format!(
            "node src = count\nnode m = shown\nnode f = shown\nedge src.out -> m.in{timing} observe seen\n\
             edge m.out -> f.in async\noutput f = f.out\n"
        );
        counts.store(0, Ordering::SeqCst);
        let mut p = Program::compile_with(&Graph::parse(&text).unwrap(), &lib, options()).unwrap_or_else(|e| panic!("{e:?}"));
        let (mut seen, mut got, start) = (0, 0, Instant::now());
        while seen < 3 || got < 3 {
            assert!(start.elapsed() < Duration::from_secs(30), "{timing}: seen {seen}, arrived {got}");
            let out = p.frame_stored().unwrap_or_else(|f| panic!("{f}"));
            let of = |name: &str| out.iter().find(|o| o.0 == name).unwrap_or_else(|| panic!("an output {name}")).1.len();
            seen += of("seen").min(1);
            got += of("f").min(1);
        }
        let named: Vec<String> = p.arrived().into_iter().map(|a| a.0).collect();
        assert_eq!(named, sources, "{timing}");
        assert!(p.replaced().iter().all(|(n, _)| sources.contains(&n.as_str())), "{timing}: {:?}", p.replaced());
    }
}

/// Dropping a program while a value crosses a gate ends at once, whatever its latency: the
/// relay's waits wake and end, the crossing under way is owed to no one, and the producer
/// running it ends. Decided by events: the value entered the relay ([`gate::taken`]), then
/// the drop returns, while the latency (49 days) would hold it past any run (30 s bound the
/// drop failing, not a hang).
#[test]
fn a_drop_never_waits_for_what_a_gate_holds() {
    let _serial = serial();
    let counts = Counts::default();
    for (kind, _, text) in SOURCES {
        let mut p = gated_source(&counts, text, "1", u32::MAX);
        let (before, start) = (gate::taken(), Instant::now());
        while gate::taken() == before {
            assert!(start.elapsed() < Duration::from_secs(30), "{kind}: no value entered the gate");
            assert!(at_f(&mut p).is_empty(), "{kind}: a value crossed");
        }
        let (done, dropped) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            drop(p);
            let _ = done.send(());
        });
        assert!(dropped.recv_timeout(Duration::from_secs(30)).is_ok(), "{kind}: the drop waited for the gate");
    }
}
