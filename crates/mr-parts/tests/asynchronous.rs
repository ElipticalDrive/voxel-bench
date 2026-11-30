//! Asynchronous edges (`async`), streaming from a source. Every edge of a graph marked
//! asynchronous in turn: one into an input that does not declare it takes one is refused as a
//! mismatch of types, one the system cannot run yet is refused saying so, and the world
//! source's edge streams: its producer runs on a thread of its own, and each frame shows the
//! world as the plain graph showed it after as many of the source's values as have arrived
//! (each value in one frame), an empty world before the first; on the CPU, the GPU and across.
//! A slow producer never holds the frame up; a producer that crashes fails the program, naming
//! its node; a knob of a producer's node is changed on its thread; a producer joined to the
//! graph's outputs is refused. Graphs are configured only by node ids; no component is named.
use std::fs;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use mr_core::{
    Builds, Component, DynNode, EdgeHow, Graph, Image, Io, Library, Options, Program, Screen,
};

const GRAPHS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs");
const SCREEN: Screen = Screen { w: 80, h: 50 };
/// Values of the source each streaming run waits for.
const VALUES: u64 = 5;
const NAMES: [&str; 7] = [
    "spine.graph",
    "spine-gpu.graph",
    "spine-all-gpu.graph",
    "faces.graph",
    "faces-gpu.graph",
    "heights.graph",
    "heights-gpu.graph",
];

/// The tests share the slowed node's state: one at a time.
static SERIAL: Mutex<()> = Mutex::new(());

fn serial() -> MutexGuard<'static, ()> {
    SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The graph with 24 edits a frame on node `world`.
fn graph(name: &str) -> Graph {
    let mut g = Graph::parse(&fs::read_to_string(format!("{GRAPHS}/{name}")).unwrap()).unwrap();
    let world = g.nodes.iter_mut().find(|n| n.id == "world").unwrap();
    world.knobs.push(("edits".into(), 24.0));
    g
}

fn options() -> Options {
    Options {
        builds: Builds::Wait,
        ..Options::default()
    }
}

/// `g` compiled; `None` where its devices cannot be opened here.
fn compile(g: &Graph, lib: &Library) -> Option<Result<Program, Vec<mr_core::Invalid>>> {
    match Program::compile_with(g, lib, options()) {
        Err(e) if e.iter().all(|e| e.reason.contains("cannot be opened")) => None,
        made => Some(made),
    }
}

fn image(p: &mut Program) -> Image {
    p.frame(SCREEN)
        .unwrap_or_else(|f| panic!("{f}"))
        .remove(0)
        .1
}

/// The values of node `world` that have arrived.
fn arrived(p: &Program) -> u64 {
    p.arrived()
        .iter()
        .find(|(n, _)| n == "world")
        .map_or(0, |a| a.1)
}

#[test]
fn an_asynchronous_edge_streams_from_its_producer() {
    let _serial = serial();
    let lib = mr_parts::library();
    for name in NAMES {
        let g = graph(name);
        let Some(plain) = compile(&g, &lib) else {
            eprintln!("SKIPPED: {name}");
            continue;
        };
        let mut plain = plain.unwrap();
        let plain: Vec<Image> = (0..VALUES).map(|_| image(&mut plain)).collect();
        let mut streamed = 0;
        for k in 0..g.edges.len() {
            let edge = format!("{} -> {}", g.edges[k].from, g.edges[k].to);
            let mut with = g.clone();
            with.edges[k].asynchronous = true;
            with.edges[k].fuse = None;
            let mut p = match compile(&with, &lib).unwrap() {
                Ok(p) => p,
                Err(e) => {
                    assert!(
                        e.iter()
                            .all(|e| e.reason.contains("does not take an asynchronous edge")
                                || e.reason.starts_with("not yet")),
                        "{name}, {edge} async: {e:?}"
                    );
                    continue;
                }
            };
            let shown = p.edges().iter().find(|e| e.edge == edge).unwrap();
            assert_eq!(shown.how, EdgeHow::Asynchronous, "{name}, {edge}");
            // The world before any of the source's values: the same edge from the previous
            // frame, in its first frame.
            let mut late = g.clone();
            late.edges[k].late = true;
            late.edges[k].fuse = None;
            let empty = image(&mut compile(&late, &lib).unwrap().unwrap());
            let (mut frames, mut waited) = (0, 0);
            let start = Instant::now();
            while arrived(&p) < VALUES {
                assert!(
                    start.elapsed() < Duration::from_secs(60),
                    "{name}, {edge}: values stopped arriving"
                );
                let shown = image(&mut p);
                let n = arrived(&p);
                let want = if n == 0 {
                    &empty
                } else {
                    &plain[n as usize - 1]
                };
                assert!(
                    shown.rgb == want.rgb,
                    "{name}, {edge}: frame {frames}, {n} values arrived"
                );
                frames += 1;
                if n == 0 {
                    waited += 1;
                }
            }
            println!(
                "{name}, {edge}: {VALUES} values in {frames} frames ({waited} before the first)"
            );
            streamed += 1;
        }
        assert!(streamed > 0, "{name}: no edge streams");
    }
}

/// The source's calls sleep this long (ms) first.
static DELAY: AtomicU64 = AtomicU64::new(0);
/// Set: the source's next call crashes.
static ARMED: AtomicBool = AtomicBool::new(false);

/// The wrapped node's component.
static WRAPPED: Mutex<Option<fn() -> Component>> = Mutex::new(None);

struct Slowed(Box<dyn DynNode>);

impl DynNode for Slowed {
    fn call(&mut self, function: usize, io: &mut Io) {
        std::thread::sleep(Duration::from_millis(DELAY.load(Ordering::SeqCst)));
        if ARMED.load(Ordering::SeqCst) {
            panic!("injected crash");
        }
        self.0.call(function, io);
    }
}

fn wrapped() -> Component {
    WRAPPED.lock().unwrap().expect("a component to wrap")()
}

fn slowed() -> Component {
    Component {
        new: |k| Box::new(Slowed((wrapped().new)(k))),
        ..wrapped()
    }
}

/// spine.graph with its world source wrapped and its edge made asynchronous.
fn wrapped_spine() -> (Graph, Library) {
    let mut g = graph("spine.graph");
    let mut lib = mr_parts::library();
    let w = g.nodes.iter().position(|n| n.id == "world").unwrap();
    let make = lib
        .components
        .iter()
        .find(|(n, _)| *n == g.nodes[w].component)
        .unwrap()
        .1;
    *WRAPPED.lock().unwrap() = Some(make);
    lib.components.push(("slowed", slowed));
    g.nodes[w].component = "slowed".into();
    for e in &mut g.edges {
        e.asynchronous = e.from.node == "world";
    }
    (g, lib)
}

#[test]
fn a_slow_producer_never_holds_the_frame_up() {
    let _serial = serial();
    ARMED.store(false, Ordering::SeqCst);
    DELAY.store(400, Ordering::SeqCst);
    let (g, lib) = wrapped_spine();
    let mut p = compile(&g, &lib).unwrap().unwrap();
    let start = Instant::now();
    let mut before = 0;
    while arrived(&p) == 0 {
        p.frame(SCREEN).unwrap();
        before += 1;
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "no value arrived"
        );
    }
    let first = start.elapsed();
    let mut between = 0;
    while arrived(&p) < 2 {
        p.frame(SCREEN).unwrap();
        between += 1;
    }
    println!("{before} frames before the first value ({first:?}), {between} until the second");
    assert!(
        before >= 3 && between >= 3,
        "frames waited for the producer: {before}, {between}"
    );
    DELAY.store(0, Ordering::SeqCst);
}

#[test]
fn a_producer_crashing_fails_the_program_and_its_knobs_change_on_its_thread() {
    let _serial = serial();
    DELAY.store(0, Ordering::SeqCst);
    ARMED.store(false, Ordering::SeqCst);
    let (g, lib) = wrapped_spine();
    let mut p = compile(&g, &lib).unwrap().unwrap();
    while arrived(&p) < 2 {
        p.frame(SCREEN).unwrap();
    }
    p.set_knob("world", "edits", 3.0).unwrap();
    assert!(p.set_knob("world", "nothing", 1.0).is_err());
    p.set_knob("cam", "x", 1.0).unwrap();
    ARMED.store(true, Ordering::SeqCst);
    let start = Instant::now();
    let failure = loop {
        match p.frame(SCREEN) {
            Ok(_) => assert!(
                start.elapsed() < Duration::from_secs(30),
                "the crash was not shown"
            ),
            Err(f) => break f,
        }
    };
    ARMED.store(false, Ordering::SeqCst);
    assert!(failure.at.starts_with("world."), "{failure}");
    assert!(failure.reason.contains("injected crash"), "{failure}");
    assert_eq!(p.frame(SCREEN).unwrap_err(), failure);
    assert!(p.set_knob("cam", "x", 2.0).is_err());
    // Compiled anew, it runs.
    let mut p = compile(&g, &lib).unwrap().unwrap();
    while arrived(&p) < 1 {
        p.frame(SCREEN).unwrap();
    }
}

#[test]
fn a_producer_joined_to_the_outputs_is_refused() {
    let _serial = serial();
    let mut g = graph("spine.graph");
    let k = g.edges.iter().position(|e| e.from.node == "world").unwrap();
    g.edges[k].asynchronous = true;
    g.outputs.push(("world".into(), g.edges[k].from.clone()));
    let e = compile(&g, &mr_parts::library())
        .unwrap()
        .err()
        .expect("refused");
    assert!(
        e.iter()
            .any(|e| e.reason.contains("joined to the graph's outputs")),
        "{e:?}"
    );
}
