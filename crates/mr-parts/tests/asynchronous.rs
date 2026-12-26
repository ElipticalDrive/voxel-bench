//! Asynchronous edges (`async`), streaming from a source. Every edge of a structure marked
//! asynchronous in turn: one into an input that does not declare it takes one is refused as a
//! mismatch of types, one the system cannot run yet is refused saying so, one whose source is
//! joined to the structure's outputs gives the frames of the same edge marked late, and the world
//! source's edge streams: its producer runs beside the caller's part, and each frame shows the
//! world as the plain structure showed it after as many of the source's values as have arrived
//! (each value in one frame), an empty world before the first; on the CPU, the GPU and across.
//! A slow producer never holds the frame up (frames end while its run is held); a change asked
//! of a producer whose thread then dies is answered; a producer set faster than it runs
//! delivers; a producer that crashes fails the program, naming
//! its node; a knob of a producer's node is changed between its runs. A source joined to the
//! structure's outputs is produced by the frame: each frame's input is the value the source made
//! in the frame before, the empty value in the first, as over the same edge marked late, a
//! change of the frame's size too. Planted open functions whose type states no empty value are
//! a type mismatch on an asynchronous edge; with one, each value arrives as the open functions
//! over the state of the source and of the node they call as the producer's run ended, made
//! again in the reading program (natively and compiled into a reader on the GPU), the empty
//! value in a frame with none; the same values with the asynchronous edge gated (latency 0
//! and 5 ms), the called edge gated, or both. Planted open functions reading a stored value
//! (also calling others): the value crosses beside the nodes' words and what arrives gives
//! what the producer's run gave, natively and on the GPU, asynchronously, gated, with the
//! value's own edge gated, the value read by two nodes; through a gate in the reader's frame
//! (latency 0 and 2 ms) each frame gives the ungated value; every piece lost, the frame runs or
//! fails contained. No input of the library takes open functions asynchronously.
//!
//! A producer takes asynchronous edges as the frame does: with a planted node `relay` between
//! the world source and its reader (taking what the reader takes, giving what the source gives),
//! every pair of edges marked asynchronous is refused or streams, and the pair through the relay
//! streams, the relay's producer reading the world's: each frame shows the world as the plain
//! structure did after some number of the source's values, never fewer than before and never more
//! than have arrived, an empty world before the first. The world's producer crashing fails the
//! program naming its node, through the relay's; its knob reaches it; the relay reading itself
//! runs. A cycle of two planted producers `tick` and a tick feeding itself run without
//! hanging: each run of a producer takes the oldest value of the other not yet taken, the
//! empty value in its first, each value once, oldest first; with no frame taking, the
//! producer the frame reads finishes as many as may wait and stops, and so does the other.
//! An input node read by a producer: the value the caller sets reaches every later run. The
//! world input of spine-async streams to the storage. Elsewhere each reader of the structures'
//! world input that takes an asynchronous edge reads a planted node `world` in its place (the
//! nodes this test builds itself keep the names it gave them: world, relay, q, k, b; the nodes
//! of a loaded structure are found by the structure's shape) standing in for a loader of the test
//! world (24 edits a value); its other readers read the input.
//! A slow producer reading the frame's value never holds the frame: with one value let wait it
//! sees them in order with gaps, each given value replaced (counted), taken or waiting; with
//! any number every value once in order, none replaced; what it gives reaches the frame.
//!
//! How many finished values may wait on an edge is its knob `waiting`: with no frame taking
//! them, the producer finishes exactly that many (one by default) and waits, and any number
//! with `inf`; every value then arrives once, in order, a frame taking every one waiting (the
//! world's geometry is changes, joined); a producer reading a producer is bounded alike. One output of a planted source read by two inputs of the frame and by a
//! producer, whose output the frame reads: every reading part gets each value once, oldest
//! first, both inputs of the frame the same in the same frame; the source finishes exactly as
//! many as each part lets wait, the smallest bound of a part's edges holding; a slow reading
//! producer never holds the frame. A knob the edge's timing does not declare, and a value that is no such
//! number, are refused with the reason.
//!
//! A planted type stating that its values are changes: a reader slower than its source takes
//! every value waiting in one run, in order, the source finishing as many as may wait again
//! (any other type: the oldest, room for one); an output of changes another part makes gives
//! the empty value in a run in which none arrived (any other: the last again); long work asking
//! whether a newer value waits stops once one does, work not asking finishes. Structures are
//! configured only by node ids; no component is named.
use mr_testing::{compiled, frame, frame_stored};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mr_parts::image::Image;
use mr_parts::planted::within;
use mr_core::structure::{End, NodeSpec};
use mr_core::{Access, Builds, Component, Domain, DynNode, EdgeHow, FnDecl, BuiltStructure, InputElement, Io, KnobDecl, Knobs, Library, Options, Out, Port, Program, Read, Stored, Write};
use mr_core::structure::{Edge, Gate, Node, Structure};
use mr_testing::{built, edge_mut, node_mut, on_gpu, placed};

const SCREEN: [u32; 2] = [80, 50];
/// Values of the source each streaming run waits for.
const VALUES: u64 = 5;
const NAMES: [&str; 7] = [
    "spine",
    "spine walk.place=gpu prim.place=gpu shade.place=gpu",
    "spine cam.place=gpu store.place=gpu walk.place=gpu prim.place=gpu shade.place=gpu",
    "faces.rs",
    "faces raster.place=gpu shade.place=gpu",
    "heights",
    "heights walk.place=gpu prim.place=gpu shade.place=gpu",
];

/// An asynchronous edge as it comes out unless it says otherwise.
const ONE_WAITS: EdgeHow = EdgeHow::Asynchronous { waiting: Some(1) };

/// Whether `node` is joined to the outputs of `g` by edges that are not asynchronous.
fn framed(g: &BuiltStructure, node: &str) -> bool {
    let (mut seen, mut next) = (vec![node.to_string()], vec![node.to_string()]);
    while let Some(n) = next.pop() {
        if g.outputs.iter().any(|(_, e)| e.node == n) {
            return true;
        }
        for e in g.edges.iter().filter(|e| !e.asynchronous) {
            for (a, b) in [(&e.from.node, &e.to.node), (&e.to.node, &e.from.node)] {
                if *a == n && !seen.contains(b) {
                    seen.push(b.clone());
                    next.push(b.clone());
                }
            }
        }
    }
    false
}

/// A planted source standing in for a loader of the world: each run the next value of the
/// world this program feeds an input of its type with ([`mr_parts::Feeder`]), the whole world
/// first, then `edits` cells a value. Of a type of members, it gives each member (to any depth)
/// where it is held, as the feeder feeds an input's members. (An input node streamed gives the
/// value its caller set last, each run: values set between two runs are not each produced; see
/// [`an_input_node_streams_to_its_reader`].)
struct Stream {
    feeder: mr_parts::Feeder,
    /// Per member held: its output, the input of the feeder it is fed at, its stored form.
    held: Vec<(usize, String, Stored)>,
}

impl DynNode for Stream {
    fn call(&mut self, _: usize, io: &mut Io) {
        let mut values = self.feeder.values();
        for (out, input, stored) in &self.held {
            let k = values.iter().position(|v| &v.0 == input).expect("each member fed");
            io.put_value(*out, (stored.download)(&values.remove(k).2, None, stored.held));
        }
    }
}

/// The members of `port` that are no type of members, to any depth, by path (`PART.SUB`), with
/// their ports; `port` itself (path empty) where it has no members.
fn leaves(port: &Port) -> Vec<(String, Port)> {
    let Some(parts) = port.parts.as_ref().filter(|p| p.members) else { return vec![(String::new(), port.clone())] };
    (0..parts.parts.len())
        .flat_map(|k| {
            let name = parts.parts[k].name;
            leaves(&port.member(k)).into_iter().map(move |(sub, m)| (if sub.is_empty() { name.to_string() } else { format!("{name}.{sub}") }, m))
        })
        .collect()
}

/// The planted stream of the type of input port `port`, stored as it says (as its members where
/// it has them).
fn stream(port: Port) -> Component {
    let leaves = leaves(&port);
    let mut out = Port { name: "changes", ..port.clone() };
    for (path, _) in leaves.iter().filter(|l| !l.0.is_empty()) {
        out = out.gives(String::leak(path.clone()));
    }
    Component {
        outputs: vec![out],
        knobs: vec![KnobDecl { name: "edits", doc: "cells changed each value after the first", ..Default::default() }],
        functions: vec![FnDecl {
            reads: vec![Read::State],
            writes: vec![Write::State, Write::Output { port: 0, how: Out::Emit }],
            apis: mr_parts::library().apis().iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect(),
            ..FnDecl::new("changes", Domain::Once)
        }],
        ..Component::new(
            "The test world's values, one a run.",
            mr_core::node_maker(move |k: &Knobs| {
                let input = |path: &str| if path.is_empty() { "world".to_string() } else { format!("world.{path}") };
                let fed: Vec<(String, String)> = leaves.iter().map(|(path, m)| (input(path), m.category_name())).collect();
                let mut feeder = mr_testing::feeder(&fed);
                feeder.set("world", "edits", k.get("edits")).unwrap();
                let held = leaves
                    .iter()
                    .filter_map(|(path, m)| {
                        let out = member_at(path, |o, part| k.member_out(o, part))?;
                        Some((out, input(path), m.stored.expect("a stored form")))
                    })
                    .collect();
                Box::new(Stream { feeder, held })
            }),
        )
    }
}

/// The library with the planted stream, of the type of spine's world input.
fn library() -> Library {
    let g = mr_testing::structure("spine");
    let name = mr_testing::world(&g);
    let ty = g.inputs.iter().find(|i| i.name == name).unwrap().ty.clone();
    let port = mr_core::input::stored_type(&mr_parts::library(), &ty).unwrap();
    let mut lib = mr_parts::library();
    lib.components_mut().push(("stream", mr_core::component_maker(move || stream(port.clone()))));
    lib
}

/// The structure with node `world`, the planted stream giving 24 edits a value, in place of its
/// world input for each reader taking an asynchronous edge; the world input, renamed
/// `world_fed`, stays for the other readers (fed as a program's inputs are).
fn structure(name: &str) -> BuiltStructure {
    let mut g = mr_testing::structure(name);
    let lib = mr_parts::library();
    let name = mr_testing::world(&g).to_string();
    let takes_async = |node: &str, port: &str| {
        let c = &g.nodes.iter().find(|n| n.id == node).unwrap().component;
        (lib.listed(c).unwrap().1)().inputs.iter().any(|p| p.name == port && p.asynchronous)
    };
    let streamed: Vec<bool> = g.edges.iter().map(|e| e.from.node == name && takes_async(&e.to.node, &e.to.port)).collect();
    g.inputs.iter_mut().find(|i| i.name == name).unwrap().name = "world_fed".into();
    for (e, streamed) in g.edges.iter_mut().zip(streamed) {
        if streamed {
            e.from = End { node: "world".into(), port: "changes".into() };
        } else if e.from.node == name {
            e.from.node = "world_fed".into();
        }
    }
    g.nodes.push(NodeSpec { id: "world".into(), component: "stream".into(), knobs: vec![("edits".into(), 24.0)], unit: None, api: None, on: vec![], by: None, of: None, places: Default::default() });
    g
}

fn options() -> Options {
    Options {
        builds: Builds::Wait,
        ..Options::default()
    }
}

/// `g` compiled; `None` where its devices cannot be opened here.
fn compile(g: &BuiltStructure, lib: &Library) -> Option<Result<Program, Vec<mr_core::Invalid>>> {
    compiled(g, lib, options())
}

fn image(p: &mut Program) -> Image {
    frame(p, SCREEN)
        .unwrap_or_else(|f| panic!("{f}"))
        .remove(0)
        .1
}

/// The values of node `world` that have arrived.
fn arrived(p: &Program) -> u64 {
    p.arrived()
        .iter()
        .find(|(n, _)| mr_parts::feed::is(n, "world"))
        .map_or(0, |a| a.1)
}

/// A structure as its file gives it, its world input (no planted stream) fed the test world with 24
/// edits a frame.
fn fed(g: &BuiltStructure, lib: &Library) -> Option<Result<mr_parts::Fed, Vec<mr_core::Invalid>>> {
    Some(compile(g, lib)?.map(|p| {
        let mut p = mr_testing::fed(p);
        p.feeder.set(mr_testing::world(g), "edits", 24.0).unwrap();
        p
    }))
}

/// One frame of `p`, its world fed first: the first image.
fn fed_image(p: &mut mr_parts::Fed) -> Image {
    let _ = mr_parts::set_size(p, SCREEN);
    let out = p.frame().unwrap_or_else(|f| panic!("{f}"));
    mr_parts::images(&out, Some(SCREEN)).remove(0).1
}

/// Every edge of the structures, their world an input the program feeds, marked asynchronous in
/// turn: refused, produced by the frame (as the edge marked late), or streaming. The world's
/// edge streams with any number waiting: each value the caller set reaches the storage in a
/// frame of its own, so each frame shows the world as the plain structure did after as many values
/// as have arrived, an empty world before the first, none replaced.
#[test]
fn an_asynchronous_edge_streams_from_its_producer() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    for name in NAMES {
        let g = mr_testing::structure(name);
        let Some(plain) = fed(&g, &lib) else {
            eprintln!("SKIPPED: {name}");
            continue;
        };
        let mut plain = plain.unwrap();
        let plain: Vec<Image> = (0..VALUES).map(|_| fed_image(&mut plain)).collect();
        let mut streamed = 0;
        for k in 0..g.edges.len() {
            let edge = format!("{} -> {}", g.edges[k].from, g.edges[k].to);
            let mut with = g.clone();
            with.edges[k].asynchronous = true;
            with.edges[k].fuse = None;
            // An input the caller feeds: any number of its values may wait.
            let from_input = g.inputs.iter().any(|i| i.name == g.edges[k].from.node);
            if from_input {
                with.edges[k].knobs.push(("waiting".into(), f64::INFINITY));
            }
            let mut p = match fed(&with, &lib).unwrap() {
                Ok(p) => p,
                Err(e) => {
                    assert!(
                        e.iter().all(|e| e.reason.contains("does not take an asynchronous edge")),
                        "{name}, {edge} async: {e:?}"
                    );
                    continue;
                }
            };
            let shown = p.edge_shown(k).unwrap();
            assert_eq!(shown.how, if from_input { EdgeHow::Asynchronous { waiting: None } } else { ONE_WAITS }, "{name}, {edge}");
            // The world before any value: the same edge from the previous frame, in its first.
            let mut late = g.clone();
            late.edges[k].late = true;
            late.edges[k].fuse = None;
            let mut late = fed(&late, &lib).unwrap().unwrap();
            // An input is set by the caller, never produced by the frame, though other readers
            // read it in the frame (the world's other parts).
            if !from_input && framed(&with, &with.edges[k].from.node) {
                for f in 0..VALUES {
                    assert!(fed_image(&mut p).rgb == fed_image(&mut late).rgb, "{name}, {edge}: frame {f} not the late edge's");
                }
                println!("{name}, {edge}: produced by the frame, as the edge marked late");
                continue;
            }
            let empty = fed_image(&mut late);
            let (mut frames, mut waited) = (0, 0);
            let start = Instant::now();
            while arrived(&p) < VALUES {
                assert!(start.elapsed() < Duration::from_secs(60), "{name}, {edge}: values stopped arriving");
                let shown = fed_image(&mut p);
                let n = arrived(&p);
                let want = if n == 0 { &empty } else { &plain[n as usize - 1] };
                assert!(shown.rgb == want.rgb, "{name}, {edge}: frame {frames}, {n} values arrived");
                frames += 1;
                if n == 0 {
                    waited += 1;
                }
            }
            assert!(p.replaced().is_empty(), "{name}, {edge}: {:?} replaced", p.replaced());
            println!("{name}, {edge}: {VALUES} values in {frames} frames ({waited} before the first)");
            streamed += 1;
        }
        assert!(streamed > 0, "{name}: no edge streams");
    }
}

/// A wait this long is a hang. Not less: how long a value takes depends on the machine's load (a
/// producer faster than the frame lets values pile up before it, each taking a frame).
const HANG: Duration = Duration::from_secs(600);

/// Frames taken until `is`, [`HANG`] at most.
fn frames_until(p: &mut Program, is: impl Fn(&Program) -> bool, what: &str) {
    let start = Instant::now();
    while !is(p) {
        assert!(start.elapsed() < HANG, "{what}");
        frame_stored(p, SCREEN).unwrap_or_else(|f| panic!("{f}"));
    }
}

/// The state the planted nodes share, one per test: tests run side by side.
struct Slow {
    /// The source's calls sleep this long (ms) first.
    delay: AtomicU64,
    /// Set: the source's next call crashes.
    armed: AtomicBool,
    /// A planted run numbered beyond this (from 1) is held until it is raised.
    let_: AtomicU64,
    /// The number of the run held last.
    begun: AtomicU64,
    /// How many runs of the source and of the relay began.
    source_runs: AtomicU64,
    relay_runs: AtomicU64,
    /// Per planted reader (its knob `log`), what its input held in each of its runs.
    logs: Mutex<Vec<Vec<Vec<u32>>>>,
    /// Set: the next run held crashes with what crashes again when dropped ([`Bomb`]).
    bomb: AtomicBool,
}

impl Default for Slow {
    fn default() -> Slow {
        Slow {
            delay: AtomicU64::new(0),
            armed: AtomicBool::new(false),
            let_: AtomicU64::new(u64::MAX),
            begun: AtomicU64::new(0),
            source_runs: AtomicU64::new(0),
            relay_runs: AtomicU64::new(0),
            logs: Mutex::new(Vec::new()),
            bomb: AtomicBool::new(false),
        }
    }
}

impl Slow {
    /// The run numbered `run` begins, and is held until let go on.
    fn hold(&self, run: u64) {
        self.begun.store(run, Ordering::SeqCst);
        let start = Instant::now();
        while self.let_.load(Ordering::SeqCst) < run {
            assert!(start.elapsed() < Duration::from_secs(30), "nothing let run {run} go on");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Nothing held, no run held yet.
    fn let_all(&self) {
        self.let_.store(u64::MAX, Ordering::SeqCst);
        self.begun.store(0, Ordering::SeqCst);
    }

    /// The numbers a reader got, in the order it got them.
    fn got(&self, log: usize) -> Vec<u32> {
        self.logs.lock().unwrap()[log].concat()
    }

    fn logged(&self, log: usize) -> usize {
        self.logs.lock().unwrap()[log].len()
    }
}

/// `make` as a maker of a planted component sharing `slow`.
fn maker(slow: &Arc<Slow>, make: fn(Arc<Slow>) -> Component) -> mr_core::MakeComponent {
    let slow = slow.clone();
    mr_core::component_maker(move || make(slow.clone()))
}

struct Slowed(Box<dyn DynNode>, Arc<Slow>);

impl DynNode for Slowed {
    fn call(&mut self, function: usize, io: &mut Io) {
        if function == 0 {
            self.1.hold(self.1.source_runs.fetch_add(1, Ordering::SeqCst) + 1);
        }
        std::thread::sleep(Duration::from_millis(self.1.delay.load(Ordering::SeqCst)));
        if self.1.armed.load(Ordering::SeqCst) {
            panic!("injected crash");
        }
        self.0.call(function, io);
    }
}

/// Component `make`, its nodes slowed.
fn slowed(make: mr_core::MakeComponent, slow: &Arc<Slow>) -> mr_core::MakeComponent {
    let slow = slow.clone();
    mr_core::component_maker(move || {
        let c = make();
        let (new, slow) = (c.new.clone(), slow.clone());
        Component { new: mr_core::node_maker(move |k| Box::new(Slowed(new(k), slow.clone()))), ..c }
    })
}

/// spine with its world source wrapped and its edge made asynchronous.
fn wrapped_spine(slow: &Arc<Slow>) -> (BuiltStructure, Library) {
    let mut g = structure("spine");
    let mut lib = library();
    let w = g.nodes.iter().position(|n| n.id == "world").unwrap();
    let make = lib
        .components()
        .iter()
        .find(|(n, _)| *n == g.nodes[w].component)
        .unwrap()
        .1
        .clone();
    lib.components_mut().push(("slowed", slowed(make, slow)));
    g.nodes[w].component = "slowed".into();
    for e in &mut g.edges {
        e.asynchronous = e.from.node == "world";
    }
    (g, lib)
}

/// Frames go on while a run of the producer is under way, which ends only after them.
#[test]
fn a_slow_producer_never_holds_the_frame_up() {
    let slow = Arc::new(Slow::default());
    let free = slow.clone();
    within(Duration::from_secs(60), move || free.let_all(), move || {
        slow.armed.store(false, Ordering::SeqCst);
        slow.delay.store(0, Ordering::SeqCst);
        let (g, lib) = wrapped_spine(&slow);
        slow.let_all();
        slow.let_.store(0, Ordering::SeqCst);
        slow.source_runs.store(0, Ordering::SeqCst);
        let mut p = compile(&g, &lib).unwrap().unwrap();
        for k in 0..3 {
            frames_until(&mut p, |_| slow.begun.load(Ordering::SeqCst) == k + 1, "the next run never began");
            frame(&mut p, SCREEN).unwrap_or_else(|f| panic!("{f}"));
            assert_eq!(arrived(&p), k, "a run under way gave its value");
            slow.let_.store(k + 1, Ordering::SeqCst);
            frames_until(&mut p, |p| arrived(p) == k + 1, "no value arrived");
        }
        slow.let_all();
    });
}

#[test]
fn a_producer_crashing_fails_the_program_and_its_knobs_change_on_its_thread() {
    let slow = Arc::new(Slow::default());
    let free = slow.clone();
    within(Duration::from_secs(60), move || free.let_all(), move || {
        slow.delay.store(0, Ordering::SeqCst);
        slow.armed.store(false, Ordering::SeqCst);
        let (mut g, lib) = wrapped_spine(&slow);
        let prim = mr_testing::rays(&g).id.clone();
        // Rays with a knob.
        mr_testing::node_mut(&mut g, &prim).component = "last_distance_rays".into();
        let mut p = compile(&g, &lib).unwrap().unwrap();
        while arrived(&p) < 2 {
            frame(&mut p, SCREEN).unwrap();
        }
        p.set_knob("world", "edits", 3.0).unwrap();
        assert!(p.set_knob("world", "nothing", 1.0).is_err());
        p.set_knob(&prim, "back", 2.0).unwrap();
        slow.armed.store(true, Ordering::SeqCst);
        let start = Instant::now();
        let failure = loop {
            match frame(&mut p, SCREEN) {
                Ok(_) => assert!(
                    start.elapsed() < Duration::from_secs(30),
                    "the crash was not shown"
                ),
                Err(f) => break f,
            }
        };
        slow.armed.store(false, Ordering::SeqCst);
        assert!(failure.at.starts_with("world."), "{failure}");
        assert!(failure.reason.contains("injected crash"), "{failure}");
        assert_eq!(frame(&mut p, SCREEN).unwrap_err(), failure);
        assert!(p.set_knob(&prim, "back", 3.0).is_err());
        // Compiled anew, it runs.
        let mut p = compile(&g, &lib).unwrap().unwrap();
        while arrived(&p) < 1 {
            frame(&mut p, SCREEN).unwrap();
        }
    });
}

#[test]
fn a_source_joined_to_the_outputs_is_produced_by_the_frame() {
    let slow = Arc::new(Slow::default());
    // The world, shown too, and read asynchronously: the frames of the edge marked late.
    // The image and the world arrive together: one part, the frame.
    let mut g = structure("spine");
    let k = g.edges.iter().position(|e| e.from.node == "world").unwrap();
    g.outputs.push(("world".into(), g.edges[k].from.clone()));
    let (mut with, mut late) = (g.clone(), g);
    with.edges[k].asynchronous = true;
    late.edges[k].late = true;
    let (mut lib, mut late_lib) = (library(), library());
    mr_testing::together(&mut with, &mut lib);
    mr_testing::together(&mut late, &mut late_lib);
    let mut p = compile(&with, &lib).unwrap().unwrap_or_else(|e| panic!("{e:?}"));
    let mut late = compile(&late, &late_lib).unwrap().unwrap();
    for f in 0..VALUES {
        assert!(image(&mut p).rgb == image(&mut late).rgb, "frame {f}");
    }
    // A planted source: each frame's input is the value of the frame before, kept across a
    // change of the frame's size, as over the late edge.
    let sourced = |mark: Mark| {
        built(|s| {
            let src = s.node("number").named("src");
            let f = logging(s, "note", "f", 0);
            s.output(src.out("out")).named("s");
            s.output(f.out("out")).named("f");
            mark(f.read("in", src.out("out")));
        })
    };
    let other = [40, 30];
    let sizes = [SCREEN, SCREEN, SCREEN, other, other, SCREEN];
    let mut logs = vec![];
    for (timing, mark) in [("async", ASYNC), ("late", LATE)] {
        *slow.logs.lock().unwrap() = vec![vec![]];
        let mut lib = library();
        lib.components_mut().extend([("number", maker(&slow, number)), ("note", maker(&slow, note))]);
        // The source and its reader shown together: one part, the frame.
        let mut g = sourced(mark);
        mr_testing::together(&mut g, &mut lib);
        let mut p = compile(&g, &lib).unwrap().unwrap();
        if timing == "async" {
            assert_eq!(p.edges()[0].how, ONE_WAITS);
        }
        for s in sizes {
            frame_stored(&mut p, s).unwrap_or_else(|f| panic!("{f}"));
        }
        logs.push(slow.logs.lock().unwrap()[0].clone());
    }
    let none: Vec<u32> = vec![];
    assert_eq!(logs[0], [none, vec![1], vec![2], vec![3], vec![4], vec![5]], "async");
    assert_eq!(logs[0], logs[1], "as over the late edge");
}

/// The planted relay's ports: what it takes, what it gives and how it writes it; the native
/// APIs running it.
type RelayPorts = (Port, Port, Out, Vec<&'static str>);

/// Hands on what it takes, through the value's stored form: per member held (to any depth; the
/// value itself where its type has none), its input, its output and its stored form.
struct Relay(Vec<(usize, usize, Stored)>, Arc<Slow>);

impl DynNode for Relay {
    fn call(&mut self, _: usize, io: &mut Io) {
        self.1.relay_runs.fetch_add(1, Ordering::SeqCst);
        for (input, output, stored) in &self.0 {
            let words = (stored.upload)(io.value(*input).expect("the relay's input is connected"));
            io.put_value(*output, (stored.download)(&words, None, stored.held));
        }
    }
}

/// The member at `path` (`PART.SUB`, empty: the port itself) of port 0, by `member` (input or
/// output); none where it is not held.
fn member_at(path: &str, member: impl Fn(usize, &str) -> Option<usize>) -> Option<usize> {
    path.split('.').filter(|p| !p.is_empty()).try_fold(0, member)
}

/// The planted relay of these ports.
fn relay((input, output, how, apis): RelayPorts, slow: Arc<Slow>) -> Component {
    // It reads what its reader reads (its input is the reader's) and gives every member.
    let leaves = leaves(&output);
    let mut output = output;
    for (path, _) in leaves.iter().filter(|l| !l.0.is_empty()) {
        output = output.gives(String::leak(path.clone()));
    }
    Component {
        inputs: vec![input],
        outputs: vec![output],
        functions: vec![FnDecl {
            reads: vec![Read::Input {
                input: 0,
                how: Access::AtAny,
            }],
            writes: vec![Write::Output { port: 0, how }],
            apis,
            ..FnDecl::new("relay", Domain::Once)
        }],
        ..Component::new(
            "Hands on what it takes.",
            mr_core::node_maker(move |k: &Knobs| {
                let held = leaves
                    .iter()
                    .filter_map(|(path, m)| {
                        let given = member_at(path, |o, part| k.member_out(o, part))?;
                        let taken = member_at(path, |i, part| k.member_in(i, part))?;
                        Some((taken, given, m.stored.expect("a stored form")))
                    })
                    .collect();
                Box::new(Relay(held, slow.clone()))
            }),
        )
    }
}

/// `g` with a node `relay` between node `world` and the input it feeds, `lib` with the relay;
/// the world's edge and the relay's two edges are given back.
fn relayed(g: &BuiltStructure, lib: &mut Library, slow: &Arc<Slow>) -> (BuiltStructure, usize, [usize; 2]) {
    let k = g.edges.iter().position(|e| e.from.node == "world").unwrap();
    let e = &g.edges[k];
    let component = |id: &str| {
        let c = &g.nodes.iter().find(|n| n.id == id).unwrap().component;
        (lib.listed(c).unwrap().1)()
    };
    let (source, reader) = (component(&e.from.node), component(&e.to.node));
    let out = source.outputs.iter().position(|p| p.name == e.from.port).unwrap();
    let how = source
        .functions
        .iter()
        .find_map(|f| {
            f.writes.iter().find_map(|w| match w {
                Write::Output { port, how } if *port == out => Some(*how),
                _ => None,
            })
        })
        .unwrap();
    let input = reader.inputs.iter().find(|p| p.name == e.to.port).unwrap().clone();
    let (taken, given) = (input.name, source.outputs[out].name);
    let native = lib
        .apis()
        .iter()
        .filter(|(_, a)| a.facts.native)
        .map(|(n, _)| *n)
        .collect();
    let ports: RelayPorts = (input, source.outputs[out].clone(), how, native);
    lib.components_mut().retain(|(n, _)| *n != "relay");
    lib.components_mut().push(("relay", { let slow = slow.clone(); mr_core::component_maker(move || relay(ports.clone(), slow.clone())) }));
    let mut r = g.clone();
    r.nodes.push(NodeSpec {
        id: "relay".into(),
        component: "relay".into(),
        knobs: vec![],
        unit: None,
        api: None,
        on: vec![],
        by: None,
        of: None,
        places: Default::default(),
    });
    let mut to_relay = e.clone();
    to_relay.to = End {
        node: "relay".into(),
        port: taken.into(),
    };
    r.edges[k].from = End {
        node: "relay".into(),
        port: given.into(),
    };
    r.edges.push(to_relay);
    let last = r.edges.len() - 1;
    (r, k, [last, k])
}

#[test]
fn a_producer_takes_asynchronous_edges_as_the_frame_does() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let slow = Arc::new(Slow::default());
    for name in NAMES {
        let g = structure(name);
        let mut lib = library();
        let Some(plain) = compile(&g, &lib) else {
            eprintln!("SKIPPED: {name}");
            continue;
        };
        let mut plain = plain.unwrap();
        // Values shown by the same image (edits out of sight) leave which ones arrived open: as
        // many as may have arrived are kept.
        let plain: Vec<Image> = (0..2 * VALUES).map(|_| image(&mut plain)).collect();
        let (r, world, _) = relayed(&g, &mut lib, &slow);
        let mut late = g.clone();
        late.edges[world].late = true;
        late.edges[world].fuse = None;
        let empty = image(&mut compile(&late, &lib).unwrap().unwrap());
        let mut streamed = 0;
        for a in 0..r.edges.len() {
            for b in a + 1..r.edges.len() {
                let shown = |k: usize| format!("{} -> {}", r.edges[k].from, r.edges[k].to);
                let pair = format!("{} and {}", shown(a), shown(b));
                let mut with = r.clone();
                for k in [a, b] {
                    with.edges[k].asynchronous = true;
                    with.edges[k].fuse = None;
                }
                let mut p = match compile(&with, &lib).unwrap() {
                    Ok(p) => p,
                    Err(e) => {
                        assert!(
                            e.iter().all(|e| e.reason.contains("does not take an asynchronous edge")),
                            "{name}, {pair} async: {e:?}"
                        );
                        continue;
                    }
                };
                for k in [a, b] {
                    let edge = shown(k);
                    let e = p.edge_shown(k).unwrap();
                    assert_eq!(e.how, ONE_WAITS, "{name}, {edge}");
                }
                if [a, b].iter().any(|&k| framed(&with, &with.edges[k].from.node)) {
                    // Produced by the frame (late): shown in the test of single edges.
                    for _ in 0..VALUES {
                        image(&mut p);
                    }
                    continue;
                }
                // The source's values the frame shows: never fewer than before, never more
                // than the relay took.
                let (mut shows, mut frames) = (0, 0);
                let start = Instant::now();
                while shows < VALUES as usize {
                    assert!(
                        start.elapsed() < Duration::from_secs(60),
                        "{name}, {pair}: values stopped arriving"
                    );
                    let got = image(&mut p);
                    let most = (arrived(&p) as usize).min(plain.len());
                    shows = (shows..=most)
                        .find(|&m| got.rgb == if m == 0 { &empty } else { &plain[m - 1] }.rgb)
                        .unwrap_or_else(|| {
                            panic!("{name}, {pair}: frame {frames} shows none of {shows}..={most} values")
                        });
                    frames += 1;
                }
                println!("{name}, {pair}: {VALUES} values in {frames} frames");
                streamed += 1;
            }
        }
        assert!(streamed > 0, "{name}: no pair streams");
    }
}

/// wrapped_spine with the relay between its world source and the reader, both edges
/// asynchronous: the world's producer read by the relay's.
fn wrapped_relayed_spine(slow: &Arc<Slow>) -> (BuiltStructure, Library) {
    let (g, mut lib) = wrapped_spine(slow);
    let mut plain = g.clone();
    for e in &mut plain.edges {
        e.asynchronous = false;
    }
    let (mut r, _, pair) = relayed(&plain, &mut lib, slow);
    for k in pair {
        r.edges[k].asynchronous = true;
        r.edges[k].fuse = None;
    }
    (r, lib)
}

#[test]
fn an_inner_producer_crashing_fails_the_program_and_its_knob_reaches_it() {
    let slow = Arc::new(Slow::default());
    let free = slow.clone();
    within(Duration::from_secs(60), move || free.let_all(), move || {
        slow.delay.store(0, Ordering::SeqCst);
        slow.armed.store(false, Ordering::SeqCst);
        let (g, lib) = wrapped_relayed_spine(&slow);
        let mut p = compile(&g, &lib).unwrap().unwrap();
        let until = |p: &mut Program, n: u64| {
            let start = Instant::now();
            while arrived(p) < n {
                frame(p, SCREEN).unwrap();
                assert!(start.elapsed() < Duration::from_secs(30), "values stopped arriving");
            }
            image(p)
        };
        until(&mut p, 2);
        assert!(p.set_knob("world", "nothing", 1.0).is_err());
        // No edits from the next value on: once those reached the frame, it stays the same.
        p.set_knob("world", "edits", 0.0).unwrap();
        let n = arrived(&p);
        let settled = until(&mut p, n + 3);
        assert!(until(&mut p, n + 6).rgb == settled.rgb, "the knob did not reach the world");
        slow.armed.store(true, Ordering::SeqCst);
        let start = Instant::now();
        let failure = loop {
            match frame(&mut p, SCREEN) {
                Ok(_) => assert!(
                    start.elapsed() < Duration::from_secs(30),
                    "the crash was not shown"
                ),
                Err(f) => break f,
            }
        };
        slow.armed.store(false, Ordering::SeqCst);
        assert!(failure.at.starts_with("world."), "{failure}");
        assert!(failure.reason.contains("injected crash"), "{failure}");
        assert_eq!(frame(&mut p, SCREEN).unwrap_err(), failure);
    });
}

#[test]
fn a_producer_reading_itself_runs() {
    let slow = Arc::new(Slow::default());
    let mut lib = library();
    let (mut g, world, [to_relay, _]) = relayed(&structure("spine"), &mut lib, &slow);
    // The relay reads what it gives, and the frame reads it too.
    g.edges[to_relay].from = g.edges[world].from.clone();
    for e in &mut g.edges {
        e.asynchronous = e.from.node == "relay";
    }
    let mut p = compile(&g, &lib).unwrap().unwrap_or_else(|e| panic!("{e:?}"));
    for _ in 0..VALUES {
        image(&mut p);
    }
}

/// Sees that `runs` stops at `want` with no frame run, by the order of events: once at least
/// `want` and every producer of `p` waits with nothing to wake it ([`Program::settled`]), they
/// run nothing more until a frame runs, so `runs` is then all there is (30 s bound a hang).
fn runs_stop_at(p: &Program, runs: &AtomicU64, want: impl Fn() -> u64, what: &str) {
    runs_stop_at_with(p, || runs.load(Ordering::SeqCst), want, what);
}

fn runs_stop_at_with(p: &Program, runs: impl Fn() -> u64, want: impl Fn() -> u64, what: &str) {
    let start = Instant::now();
    while runs() < want() || !p.settled() {
        assert!(start.elapsed() < Duration::from_secs(30), "{what}: {} runs of {}, settled: {}", runs(), want(), p.settled());
        std::thread::yield_now();
    }
    assert_eq!(runs(), want(), "{what}: runs went on");
}

/// The empty world's image and the plain structure's first `n` frames.
fn plain_frames(n: usize) -> (Image, Vec<Image>) {
    let lib = library();
    let g = structure("spine");
    let mut late = g.clone();
    let world = late.edges.iter().position(|e| e.from.node == "world").unwrap();
    late.edges[world].late = true;
    let empty = image(&mut compile(&late, &lib).unwrap().unwrap());
    let mut plain = compile(&g, &lib).unwrap().unwrap();
    (empty, (0..n).map(|_| image(&mut plain)).collect())
}

#[test]
fn as_many_values_wait_on_an_edge_as_it_says() {
    let slow = Arc::new(Slow::default());
    slow.armed.store(false, Ordering::SeqCst);
    slow.delay.store(0, Ordering::SeqCst);
    let (empty, plain) = plain_frames(16);
    let changes: Vec<bool> = plain.windows(2).map(|w| w[0] != w[1]).collect();
    // A value whose edits are out of sight shows as the one before it; most change the image.
    assert!(changes.iter().filter(|&&c| c).count() >= 10, "the values do not show: {changes:?}");
    // Said nothing (one waits), one, four.
    for (said, most) in [(None, 1), (Some(1.0), 1), (Some(4.0), 4)] {
        let (mut g, lib) = wrapped_spine(&slow);
        let k = g.edges.iter().position(|e| e.asynchronous).unwrap();
        g.edges[k].knobs.extend(said.map(|v| ("waiting".to_string(), v)));
        slow.source_runs.store(0, Ordering::SeqCst);
        let mut p = compile(&g, &lib).unwrap().unwrap();
        assert_eq!(p.edges()[k].how, EdgeHow::Asynchronous { waiting: Some(most) });
        // The first frame gives the producer its size.
        let first = image(&mut p);
        assert!(first == if arrived(&p) == 0 { &empty } else { &plain[0] }.clone());
        while arrived(&p) < 10 {
            // No frame taken: exactly as many finished as may wait, then none.
            runs_stop_at(&p, &slow.source_runs, || arrived(&p) + most, "frames not taken");
            let before = arrived(&p);
            let shown = image(&mut p);
            // As many waited, and this frame takes them all: the world's geometry is changes.
            let now = before + most;
            assert_eq!(arrived(&p), now, "{most} waiting");
            assert!(shown == plain[now as usize - 1], "{most} waiting: the world after {now} values");
        }
        println!("{most} waiting: {} values, each once, in order", arrived(&p));
    }
    // Any number.
    let (mut g, lib) = wrapped_spine(&slow);
    let k = g.edges.iter().position(|e| e.asynchronous).unwrap();
    g.edges[k].knobs.push(("waiting".into(), f64::INFINITY));
    slow.delay.store(1, Ordering::SeqCst);
    slow.source_runs.store(0, Ordering::SeqCst);
    let mut p = compile(&g, &lib).unwrap().unwrap();
    assert_eq!(p.edges()[k].how, EdgeHow::Asynchronous { waiting: None });
    image(&mut p);
    let start = Instant::now();
    while slow.source_runs.load(Ordering::SeqCst) < 40 {
        assert!(start.elapsed() < Duration::from_secs(30), "the producer waited");
        std::thread::sleep(Duration::from_millis(1));
    }
    // The frame takes every one waiting, joined: the world after as many values.
    let shown = image(&mut p);
    let n = arrived(&p) as usize;
    assert!(n >= 40, "{n}: not every value waiting was taken");
    assert!(shown == plain_frames(n).1[n - 1], "any number waiting: not the world after {n} values");
    slow.delay.store(0, Ordering::SeqCst);
}

#[test]
fn a_producer_reading_a_producer_is_bounded_alike() {
    let slow = Arc::new(Slow::default());
    slow.armed.store(false, Ordering::SeqCst);
    slow.delay.store(0, Ordering::SeqCst);
    let (empty, plain) = plain_frames(40);
    let (mut g, lib) = wrapped_relayed_spine(&slow);
    // The world's values wait for the relay, the relay's for the frame.
    let (world_most, relay_most) = (3, 2);
    for e in g.edges.iter_mut().filter(|e| e.asynchronous) {
        let most = if e.from.node == "world" { world_most } else { relay_most };
        e.knobs.push(("waiting".into(), most as f64));
    }
    slow.source_runs.store(0, Ordering::SeqCst);
    slow.relay_runs.store(0, Ordering::SeqCst);
    let mut p = compile(&g, &lib).unwrap().unwrap();
    for (k, e) in g.edges.iter().enumerate() {
        let shown = p.edge_shown(k).unwrap();
        if e.asynchronous {
            let most = if e.from.node == "world" { world_most } else { relay_most };
            assert_eq!(shown.how, EdgeHow::Asynchronous { waiting: Some(most) });
        }
    }
    let of = |p: &Program, node: &str| {
        p.arrived().iter().find(|(n, _)| n == node).map_or(0, |a| a.1)
    };
    // The counts of world values the frame may show: edits out of sight leave several.
    let mut may_show = vec![0usize];
    let first = image(&mut p);
    assert!(first == empty);
    let start = Instant::now();
    while may_show.iter().all(|&m| m < 10) {
        assert!(start.elapsed() < Duration::from_secs(60), "values stopped arriving");
        runs_stop_at(&p, &slow.relay_runs, || of(&p, "relay") + relay_most, "the relay");
        runs_stop_at(&p, &slow.source_runs, || of(&p, "world") + world_most, "the world");
        let got = image(&mut p);
        // Each frame takes the relay's values waiting, each holding the world's that waited for
        // it, joined (the world's geometry is changes): never fewer than before, nor more than
        // as many as may wait on both.
        let mut next: Vec<usize> = may_show.iter().flat_map(|&m| m..=m + (world_most * relay_most) as usize).collect();
        next.sort_unstable();
        next.dedup();
        next.retain(|&m| got == *if m == 0 { &empty } else { &plain[m - 1] });
        assert!(!next.is_empty(), "a value of the world was lost or out of order: {may_show:?}");
        may_show = next;
    }
}

fn numbers(name: &'static str) -> Port {
    Port::of::<Vec<u32>>(name).stored(Stored {
        ..Stored::new(
            1,
            |v| v.downcast_ref::<Vec<u32>>().expect("numbers").clone(),
            |w, _, _| Box::new(w.to_vec()),
        )
    })
}

/// Gives 1, 2, 3, ... one a run.
struct Number(u32, Arc<Slow>);

impl DynNode for Number {
    fn call(&mut self, _: usize, io: &mut Io) {
        self.1.source_runs.fetch_add(1, Ordering::SeqCst);
        self.0 += 1;
        io.put(0, vec![self.0]);
    }
}

/// Hands on what it takes, logging it, after sleeping `delay` ms, where told held until let go
/// on ([`hold`]), then crashing where [`BOMB`] says so.
struct Note {
    slow: Arc<Slow>,
    log: usize,
    delay: u64,
    held: bool,
}

/// A crash's payload whose drop crashes: past what contains a crash in a run.
struct Bomb;

impl Drop for Bomb {
    fn drop(&mut self) {
        panic!("crashed dropping");
    }
}

impl DynNode for Note {
    fn call(&mut self, _: usize, io: &mut Io) {
        let value = io.input::<Vec<u32>>(0).clone();
        std::thread::sleep(Duration::from_millis(self.delay));
        if self.held {
            self.slow.hold(self.slow.logged(self.log) as u64 + 1);
            if self.slow.bomb.swap(false, Ordering::SeqCst) {
                std::panic::panic_any(Bomb);
            }
        }
        self.slow.logs.lock().unwrap()[self.log].push(value.clone());
        io.put(0, value);
    }
}

fn once(
    inputs: Vec<Port>,
    output: Port,
    knobs: Vec<KnobDecl>,
    new: impl Fn(&Knobs) -> Box<dyn DynNode> + Send + Sync + 'static,
) -> Component {
    let reads = (0..inputs.len())
        .map(|input| Read::Input { input, how: Access::AtAny })
        .collect();
    let native = library().apis().iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect();
    Component {
        inputs,
        outputs: vec![output],
        knobs,
        functions: vec![FnDecl {
            reads,
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: native,
            pure: false,
            ..FnDecl::new("run", Domain::Once)
        }],
        ..Component::new("A planted node.", mr_core::node_maker(new))
    }
}

fn number(slow: Arc<Slow>) -> Component {
    once(vec![], numbers("out"), vec![], move |_| Box::new(Number(0, slow.clone())))
}

fn note(slow: Arc<Slow>) -> Component {
    let knob = |name| KnobDecl { name, ..Default::default() };
    once(
        vec![numbers("in").asynchronous()],
        numbers("out"),
        vec![knob("log"), knob("delay"), knob("held")],
        move |k| Box::new(Note { slow: slow.clone(), log: k.get("log") as usize, delay: k.get("delay") as u64, held: k.get("held") != 0.0 }),
    )
}

/// The source's output into `f` and `h` of the frame and into the producer `q`, which the
/// frame reads through `g`; each edge saying how many may wait, in that order; `q`'s runs held
/// where `held` ([`hold`]).
fn fanned(slow: &Arc<Slow>, waiting: [Option<f64>; 4], held: bool) -> Program {
    let mut structure = built(|s| {
        let src = s.node("number").named("src");
        let (f, h) = (logging(s, "note", "f", 0), logging(s, "note", "h", 1));
        let q = logging(s, "note", "q", 2).knob("held", i32::from(held));
        let g = logging(s, "note", "g", 3);
        for (name, n) in [("f", f), ("h", h), ("g", g)] {
            s.output(n.out("out")).named(name);
        }
        for ((from, to), w) in [(src, f), (src, h), (src, q), (q, g)].into_iter().zip(waiting) {
            let e = to.read("in", from.out("out")).asynchronous();
            if let Some(w) = w {
                e.knob("waiting", w);
            }
        }
    });
    let mut lib = library();
    lib.components_mut().extend([("number", maker(slow, number)), ("note", maker(slow, note))]);
    // The frame's three outputs arrive together: one part, the caller's.
    mr_testing::together(&mut structure, &mut lib);
    *slow.logs.lock().unwrap() = vec![vec![]; 4];
    slow.source_runs.store(0, Ordering::SeqCst);
    compile(&structure, &lib).unwrap().unwrap()
}

/// One frame's values of `f`, `h` and `g`.
fn taken(p: &mut Program) -> [Vec<u32>; 3] {
    let out = frame_stored(p, SCREEN).unwrap_or_else(|f| panic!("{f}"));
    ["o.f", "o.h", "o.g"].map(|n| out.iter().find(|o| o.0 == n).expect("an output").1.to_vec())
}

fn in_order(values: &[u32], what: &str) {
    assert!(values.iter().copied().eq(1..=values.len() as u32), "{what}: {values:?}");
}

#[test]
fn every_part_reading_a_source_gets_each_value_once_oldest_first() {
    let slow = Arc::new(Slow::default());
    let free = slow.clone();
    within(Duration::from_secs(120), move || free.let_all(), move || {
        const INF: Option<f64> = Some(f64::INFINITY);
        let cases = [
            [None; 4],
            [Some(4.0), Some(2.0), Some(3.0), Some(2.0)],
            [Some(2.0), Some(4.0), Some(5.0), None],
            [INF, Some(3.0), Some(1.0), None],
            [INF, INF, Some(2.0), Some(3.0)],
        ];
        for waiting in cases {
            let most = |w: Option<f64>| w.unwrap_or(1.0);
            let [f, h, q, g] = waiting.map(most);
            let frame_most = f.min(h);
            let mut p = fanned(&slow, waiting, false);
            let of = |p: &Program, node: &str| {
                p.arrived().iter().find(|(n, _)| n == node).map_or(0, |a| a.1)
            };
            // The first frame gives the producers their size.
            taken(&mut p);
            let start = Instant::now();
            while slow.got(0).len() < 8 || slow.got(2).len() < 8 || slow.got(3).len() < 8 {
                assert!(start.elapsed() < Duration::from_secs(60), "{waiting:?}: values stopped arriving");
                // No frame taken: q finishes as many as may wait for the frame, then the source
                // as many as the part furthest behind lets wait.
                runs_stop_at_with(&p, || slow.logged(2) as u64, || of(&p, "q") + g as u64, "the producer");
                let (by_frame, by_q) = (slow.got(0).len(), slow.got(2).len());
                let want = (by_frame as f64 + frame_most).min(by_q as f64 + q) as u64;
                runs_stop_at(&p, &slow.source_runs, || want, "the source");
                assert_eq!(of(&p, "src"), by_frame.min(by_q) as u64);
                let q_taken = of(&p, "q") as usize;
                let [in_f, in_h, in_g] = taken(&mut p);
                assert_eq!(in_f, in_h, "{waiting:?}: one value per reading part");
                // One waited for the frame: it takes the oldest. None did: nothing, unless one
                // finished meanwhile.
                let next = vec![by_frame as u32 + 1];
                if want > by_frame as u64 {
                    assert_eq!(in_f, next, "{waiting:?}");
                } else {
                    assert!(in_f.is_empty() || in_f == next, "{waiting:?}: {in_f:?}");
                }
                // The frame takes the producer's next value, whatever it held.
                assert_eq!(of(&p, "q"), q_taken as u64 + 1, "{waiting:?}");
                assert_eq!(in_g, slow.logs.lock().unwrap()[2][q_taken], "{waiting:?}: q's value {q_taken}");
            }
            for (log, what) in ["f", "h", "q", "g"].into_iter().enumerate() {
                in_order(&slow.got(log), what);
            }
            println!(
                "{waiting:?}: f got {}, q got {}, g got {} values, each once, oldest first",
                slow.got(0).len(),
                slow.got(2).len(),
                slow.got(3).len()
            );
        }
    });
}

#[test]
fn a_slow_producer_reading_a_source_never_holds_the_frame_up() {
    let slow = Arc::new(Slow::default());
    let free = slow.clone();
    within(Duration::from_secs(60), move || free.let_all(), move || {
        slow.let_all();
        slow.let_.store(0, Ordering::SeqCst);
        let mut p = fanned(&slow, [None; 4], true);
        let mut k = 0;
        // Its first runs may have begun before the source's first value.
        while slow.got(2).len() < 3 {
            frames_until(&mut p, |_| slow.begun.load(Ordering::SeqCst) == k + 1, "the producer's next run never began");
            taken(&mut p);
            assert_eq!(slow.logged(2) as u64, k, "a run held went on");
            k += 1;
            slow.let_.store(k, Ordering::SeqCst);
            frames_until(&mut p, |_| slow.logged(2) as u64 == k, "the producer's run never ended");
        }
        slow.let_all();
        for (log, what) in ["f", "h", "q", "g"].into_iter().enumerate() {
            in_order(&slow.got(log), what);
        }
    });
}

/// A change asked of a producer during its run, whose thread then dies (the crash of the run
/// crashing again past what contains it), is answered; the program has failed.
#[test]
fn a_change_asked_of_a_producer_whose_thread_dies_is_answered() {
    let slow = Arc::new(Slow::default());
    slow.let_all();
    slow.let_.store(0, Ordering::SeqCst);
    let (tell, told) = std::sync::mpsc::channel();
    let thread_slow = slow.clone();
    std::thread::spawn(move || {
        let slow = thread_slow;
        let held = |s: &Structure| {
            through_q(s).0.knob("held", 1);
        };
        let mut p = planted(&slow, held, 2);
        frames_until(&mut p, |_| slow.begun.load(Ordering::SeqCst) == 1, "the run never began");
        slow.bomb.store(true, Ordering::SeqCst);
        let asked = p.asked_in_runs();
        let before = asked.count();
        std::thread::spawn(move || {
            // Once the change waits for the run to end (30 s bound a hang).
            let start = Instant::now();
            while asked.count() == before && start.elapsed() < Duration::from_secs(30) {
                std::thread::yield_now();
            }
            slow.let_.store(u64::MAX, Ordering::SeqCst);
        });
        let answer = p.set_knob("q", "delay", 1.0);
        let start = Instant::now();
        let failure = loop {
            match frame_stored(&mut p, SCREEN) {
                Ok(_) => assert!(start.elapsed() < Duration::from_secs(30), "the failure was not shown"),
                Err(f) => break f,
            }
        };
        tell.send((answer, failure, p.set_knob("q", "delay", 2.0))).unwrap();
    });
    let (answer, failure, after) = told.recv_timeout(Duration::from_secs(60)).expect("the change is answered");
    let why = answer.unwrap_err();
    assert!(why.contains("producer's thread"), "{why}");
    assert!(failure.at.contains("producer's thread") && failure.reason.contains("crashed dropping"), "{failure}");
    assert!(after.is_err());
    slow.let_all();
}

#[test]
fn a_knob_an_edge_does_not_have_is_refused() {
    let lib = library();
    let marked = |timing: &str, knob: &str, value: f64| {
        let mut g = mr_testing::structure("spine");
        let e = edge_mut(&mut g, "world", "store.changes");
        match timing {
            "late" => e.late = true,
            "async" => e.asynchronous = true,
            "apart" => e.fuse = Some(false),
            "fuse" => e.fuse = Some(true),
            _ => assert!(timing.is_empty()),
        }
        e.knobs.push((knob.into(), value));
        g
    };
    let refused = |timing: &str, knob: &str, value: f64, says: &str| {
        let with = format!("{timing} {knob}={value}");
        let g = marked(timing, knob, value);
        let e = compile(&g, &lib).unwrap().err().unwrap_or_else(|| panic!("`{with}` compiled"));
        println!("{with}: {}", e[0]);
        assert!(
            // Said at the edge, or at each member's edge it is made of.
            e.iter().any(|e| e.at.contains("-> store.changes") && e.reason.contains(says)),
            "{with}: {e:?}"
        );
    };
    refused("async", "depth", 2.0, "no knob `depth`");
    for timing in ["", "late", "apart", "fuse"] {
        refused(timing, "waiting", 2.0, "no knob `waiting`");
    }
    for value in [0.0, 0.4, -1.0, f64::NAN, f64::NEG_INFINITY] {
        refused("async", "waiting", value, "a whole number from 1, or inf");
    }
    // Set, it is taken, and the program runs.
    image(&mut compile(&marked("async", "waiting", 2.0), &lib).unwrap().unwrap());
}

/// spine-async: its world input streamed to the storage, any number of values waiting.
/// The caller never waits: values set with no frame between all wait, none replaced. The
/// world's geometry is changes: a frame takes every value waiting, joined, so the frames are
/// the plain structure's (24 edits a frame, the reader kept in step) after as many values as
/// arrived. With one value let wait, those set join the one waiting, none replaced: the
/// slower reader sees the same world as the plain structure after as many values.
#[test]
fn an_input_node_streams_to_its_reader() {
    let lib = mr_parts::library();
    let parse = mr_testing::structure;
    let mut plain = fed(&parse("spine"), &lib).unwrap().unwrap();
    let plain: Vec<Image> = (0..2 * VALUES).map(|_| fed_image(&mut plain)).collect();
    let g = parse("spine-async");
    let mut p = fed(&g, &lib).unwrap().unwrap_or_else(|e| panic!("{e:?}"));
    let k = g.edges.iter().position(|e| e.asynchronous).unwrap();
    assert_eq!(p.edge_shown(k).map(|e| &e.how), Some(&EdgeHow::Asynchronous { waiting: None }), "{:?}", p.edges());
    // Values set with no frame between: all wait.
    for _ in 0..VALUES {
        p.feeder.feed(&mut p.program).unwrap();
    }
    assert!(p.replaced().is_empty());
    // The first frame takes those and the one it sets; then one a frame.
    let n = VALUES as usize;
    for f in 0..n {
        let got = fed_image(&mut p);
        assert_eq!(arrived(&p), (n + f + 1) as u64, "frame {f}");
        assert!(got.rgb == plain[n + f].rgb, "frame {f}: not the plain structure's after {} values", n + f + 1);
    }
    assert!(p.replaced().is_empty());
    // One may wait: three set join the one waiting, none replaced; the frame takes them and the
    // one it sets. Then five more set, and a frame.
    let mut one = g.clone();
    one.edges.iter_mut().filter(|e| e.asynchronous).for_each(|e| e.knobs = vec![("waiting".into(), 1.0)]);
    let mut p = fed(&one, &lib).unwrap().unwrap();
    for (set, seen) in [(3, 4), (5, 10)] {
        for _ in 0..set {
            p.feeder.feed(&mut p.program).unwrap();
        }
        assert!(p.replaced().is_empty(), "{:?}", p.replaced());
        let got = fed_image(&mut p);
        assert_eq!(arrived(&p), seen as u64);
        assert!(got.rgb == plain[seen - 1].rgb, "not the plain structure's after {seen} values");
    }
}

/// Logs what it takes; gives `base` plus the number of its runs.
struct Tick {
    slow: Arc<Slow>,
    log: usize,
    base: u32,
    runs: u32,
}

impl DynNode for Tick {
    fn call(&mut self, _: usize, io: &mut Io) {
        self.slow.logs.lock().unwrap()[self.log].push(io.input::<Vec<u32>>(0).clone());
        self.runs += 1;
        io.put(0, vec![self.base + self.runs]);
    }
}

fn tick(slow: Arc<Slow>) -> Component {
    let knob = |name| KnobDecl { name, ..Default::default() };
    once(
        vec![numbers("in").asynchronous()],
        numbers("out"),
        vec![knob("log"), knob("base")],
        move |k| Box::new(Tick { slow: slow.clone(), log: k.get("log") as usize, base: k.get("base") as u32, runs: 0 }),
    )
}

/// The node `id` of `component` writing into log `log`.
fn logging<'s>(s: &'s Structure, component: &str, id: &str, log: i32) -> Node<'s> {
    s.node(component).named(id).knob("log", log)
}

/// The input `k` read by the producer `q` (log 0), whose value `f` (log 1) reads
/// asynchronously and is shown as `f`: `q`, and the edge from it.
fn through_q(s: &Structure) -> (Node<'_>, Edge<'_>) {
    let k = s.input("Vec<u32>").named("k");
    let q = logging(s, "note", "q", 0);
    let f = logging(s, "note", "f", 1);
    q.read("in", k);
    let e = f.read("in", q.out("out")).asynchronous();
    s.output(f.out("out")).named("f");
    (q, e)
}

/// How an edge is marked and gated.
type Mark = fn(Edge<'_>) -> Edge<'_>;
const PLAIN: Mark = |e| e;
const LATE: Mark = |e| e.late();
const ASYNC: Mark = |e| e.asynchronous();
const GATE: Mark = |e| e.gate(Gate::default());
const GATE_0: Mark = |e| e.gate(Gate::default().knob("latency", 0));
const GATE_2: Mark = |e| e.gate(Gate::default().knob("latency", 2));
const GATE_GATE: Mark = |e| e.gate(Gate::default()).gate(Gate::default());
const LATE_GATE: Mark = |e| e.late().gate(Gate::default());
const ASYNC_GATE: Mark = |e| e.asynchronous().gate(Gate::default());
const ASYNC_GATE_2: Mark = |e| e.asynchronous().gate(Gate::default().knob("latency", 2));
const ASYNC_GATE_GATE: Mark = |e| GATE_GATE(e.asynchronous());

/// A node of each `(id, component)` of `nodes`, the value of the last one the output `shown`;
/// `wire` gives the edges between them.
fn wired_as<const N: usize>(
    shown: &str,
    nodes: [(&str, &str); N],
    wire: impl for<'s> FnOnce(&'s Structure, [Node<'s>; N]),
) -> BuiltStructure {
    built(|s| {
        let made = nodes.map(|(id, component)| s.node(component).named(id));
        s.output(made[N - 1].out("out")).named(shown);
        wire(s, made);
    })
}

/// As [`wired_as`], the output under the last node's id.
fn wired<const N: usize>(
    nodes: [(&str, &str); N],
    wire: impl for<'s> FnOnce(&'s Structure, [Node<'s>; N]),
) -> BuiltStructure {
    wired_as(nodes[N - 1].0, nodes, wire)
}

/// `g`, its node `t` put on the GPU where `gpu`.
fn t_on_gpu(g: &BuiltStructure, gpu: bool) -> BuiltStructure {
    let mut g = g.clone();
    if gpu {
        on_gpu(&mut g, |n| n.id == "t");
    }
    g
}

/// `g` as it runs natively and with its node `t` on the GPU, each with where it runs.
fn on_both(g: &BuiltStructure) -> [(BuiltStructure, &'static str); 2] {
    [(g.clone(), "natively"), (t_on_gpu(g, true), "on the GPU")]
}

const GIVEN: [(&str, &str); 3] = [("b", "base"), ("g", "give"), ("t", "take")];
const TWICE: [(&str, &str); 4] = [("b", "base"), ("g", "give"), ("h", "give"), ("t", "take")];
const READ: [(&str, &str); 4] = [("b", "base"), ("c", "count"), ("a", "reads"), ("t", "take")];

/// `b`'s open function given by `g` to `t`: the edge into `g` marked `first`, that into `t`
/// `second`.
fn given(first: Mark, second: Mark) -> BuiltStructure {
    wired(GIVEN, |_, [b, g, t]| {
        first(g.read("b", b.out("f")));
        second(t.read("f", g.out("f")));
    })
}

/// `b`'s open function given by `g` and then `h` to `t`, each edge marked in turn.
fn given_twice(first: Mark, second: Mark, third: Mark) -> BuiltStructure {
    wired(TWICE, |_, [b, g, h, t]| {
        first(g.read("b", b.out("f")));
        second(h.read("b", g.out("f")));
        third(t.read("f", h.out("f")));
    })
}

/// `t` reading what `a` makes of `b`'s open function and `c`'s count: the edge of the count
/// marked `count`, that into `t` as `taken` says.
fn read_by_a(count: Mark, taken: impl for<'s> FnOnce(Edge<'s>) -> Edge<'s>) -> BuiltStructure {
    wired(READ, |_, [b, c, a, t]| {
        a.read("b", b.out("f"));
        count(a.read("n", c.out("out")));
        taken(t.read("f", a.out("f")));
    })
}

/// `added`, `b`, read by `t`, whose value is the output `o`, over an edge marked `mark`.
fn adds(mark: Mark) -> BuiltStructure {
    wired_as("o", [("b", "added"), ("t", "take")], |_, [b, t]| {
        mark(t.read("f", b.out("f")));
    })
}

/// As [`adds`], with `give`, `g`, between them: the edge into `g` marked `first`, that into
/// `t` `second`.
fn adds_over(first: Mark, second: Mark) -> BuiltStructure {
    wired_as("o", [("b", "added"), ("g", "give"), ("t", "take")], |_, [b, g, t]| {
        first(g.read("b", b.out("f")));
        second(t.read("f", g.out("f")));
    })
}

fn planted(slow: &Arc<Slow>, program: impl FnOnce(&Structure), logs: usize) -> Program {
    let mut lib = library();
    lib.components_mut().extend([("number", maker(slow, number)), ("note", maker(slow, note)), ("tick", maker(slow, tick))]);
    *slow.logs.lock().unwrap() = vec![vec![]; logs];
    compile(&built(program), &lib).unwrap().unwrap_or_else(|e| panic!("{e:?}"))
}

/// What log `log` got in each run that got something: each one number, `base` + 1, + 2, ...
fn each_once_in_order(slow: &Slow, log: usize, base: u32, what: &str) -> usize {
    let got = slow.logs.lock().unwrap()[log].clone();
    let values: Vec<u32> = got.iter().filter(|v| !v.is_empty()).map(|v| {
        assert_eq!(v.len(), 1, "{what}: {got:?}");
        v[0]
    }).collect();
    assert!(values.iter().copied().eq(base + 1..=base + values.len() as u32), "{what}: {got:?}");
    values.len()
}

#[test]
fn a_cycle_of_producers_runs_each_taking_the_others_values_once() {
    let slow = Arc::new(Slow::default());
    let free = slow.clone();
    within(Duration::from_secs(60), move || free.let_all(), move || {
        for waiting in [1, 3] {
            let cycle = |s: &Structure| {
                let a = logging(s, "tick", "a", 0).knob("base", 100);
                let b = logging(s, "tick", "b", 1).knob("base", 200);
                let f = logging(s, "note", "f", 2);
                for (from, to) in [(a, b), (b, a), (a, f)] {
                    to.read("in", from.out("out")).asynchronous().knob("waiting", waiting as f64);
                }
                s.output(f.out("out")).named("f");
            };
            let mut p = planted(&slow, cycle, 3);
            let start = Instant::now();
            while each_once_in_order(&slow, 0, 200, "a") < 10 || each_once_in_order(&slow, 1, 100, "b") < 10 {
                assert!(start.elapsed() < Duration::from_secs(60), "{waiting}: the cycle stopped");
                frame_stored(&mut p, SCREEN).unwrap_or_else(|f| panic!("{f}"));
            }
            for log in [0, 1] {
                assert_eq!(slow.logs.lock().unwrap()[log][0], Vec::<u32>::new(), "the first run reads empty");
            }
            // No frame taking: a finishes as many as may wait for the frame, and both stop.
            let taken = each_once_in_order(&slow, 2, 100, "f");
            runs_stop_at_with(&p, || slow.logged(0) as u64, || (taken + waiting) as u64, "a");
            // Both settled: b ran all it runs until the frame takes again.
            let b = slow.logged(1);
            assert!(b <= slow.logged(0) + waiting + 1, "{waiting}: b ran {b} times, a {}", slow.logged(0));
            // Taken again, they go on.
            let before = each_once_in_order(&slow, 1, 100, "b");
            while each_once_in_order(&slow, 1, 100, "b") < before + 5 {
                assert!(start.elapsed() < Duration::from_secs(60), "{waiting}: the cycle stopped");
                frame_stored(&mut p, SCREEN).unwrap_or_else(|f| panic!("{f}"));
            }
            each_once_in_order(&slow, 0, 200, "a");
            println!("waiting={waiting}: a took {}, b {}, the frame {} values, each once in order",
                each_once_in_order(&slow, 0, 200, "a"), each_once_in_order(&slow, 1, 100, "b"), each_once_in_order(&slow, 2, 100, "f"));
        }
    });
}

#[test]
fn a_producer_feeding_itself_takes_each_of_its_values_in_its_next_run() {
    let slow = Arc::new(Slow::default());
    let itself = |s: &Structure| {
        let own = logging(s, "tick", "s", 0).knob("base", 300);
        let f = logging(s, "note", "f", 1);
        own.read("in", own.out("out")).asynchronous();
        f.read("in", own.out("out")).asynchronous();
        s.output(f.out("out")).named("f");
    };
    let mut p = planted(&slow, itself, 2);
    let start = Instant::now();
    while slow.logged(0) < 10 {
        assert!(start.elapsed() < Duration::from_secs(60), "the producer stopped");
        frame_stored(&mut p, SCREEN).unwrap_or_else(|f| panic!("{f}"));
    }
    let got = slow.logs.lock().unwrap()[0].clone();
    assert!(got[0].is_empty(), "{got:?}");
    assert!(got[1..].iter().enumerate().all(|(k, v)| *v == [301 + k as u32]), "{got:?}");
    each_once_in_order(&slow, 1, 300, "f");
    // No frame taking: it stops as many runs ahead as may wait.
    let taken = each_once_in_order(&slow, 1, 300, "f");
    runs_stop_at_with(&p, || slow.logged(0) as u64, || taken as u64 + 1, "s");
}

#[test]
fn an_input_read_by_a_producer_reaches_its_later_runs() {
    let slow = Arc::new(Slow::default());
    let fed = |s: &Structure| {
        through_q(s);
    };
    let mut p = planted(&slow, fed, 2);
    assert_eq!(p.inputs(), [("k".to_string(), "Vec<u32>".to_string())]);
    let frames = |p: &mut Program, n: usize| {
        for _ in 0..n {
            frame_stored(p, SCREEN).unwrap_or_else(|f| panic!("{f}"));
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    frames(&mut p, 5);
    assert!(slow.logs.lock().unwrap()[0].iter().all(Vec::is_empty), "unset: empty");
    p.set_input("k", &InputElement::of("Vec<u32>", &[]), vec![7, 8]).unwrap();
    let from = slow.logged(0);
    let start = Instant::now();
    while !slow.logs.lock().unwrap()[1].contains(&vec![7, 8]) {
        assert!(start.elapsed() < Duration::from_secs(30), "the value never reached the frame");
        frames(&mut p, 1);
    }
    frames(&mut p, 5);
    let got = slow.logs.lock().unwrap()[0].clone();
    // The run going on when the value was set may have read before it.
    assert!(got.len() > from + 1 && got[from + 1..].iter().all(|v| *v == [7, 8]), "after run {from}: {got:?}");
    assert!(p.set_input("nobody", &InputElement::of("Vec<u32>", &[]), vec![]).is_err());
}

/// A producer whose input the caller sets at every frame, more often than it runs, still runs:
/// the values set arrive, in order. Through a gate each value set waits its turn (as many as
/// the edge lets, the newest replacing the oldest): each arrives at most once. Without, as many
/// as there are wait: what arrived is every value the producer gave so far, none lost.
#[test]
fn a_producer_set_faster_than_it_runs_delivers() {
    let slow = Arc::new(Slow::default());
    // Whether each value arrives at most once: an input node held by a producer's node holds
    // its value from run to run, one led through a gate is a value of an asynchronous edge.
    let held: fn(&Structure) = |s| {
        let (q, e) = through_q(s);
        q.knob("delay", 20);
        e.knob("waiting", f64::INFINITY);
    };
    let gated: fn(&Structure) = |s| {
        let k = s.input("Vec<u32>").named("k");
        let f = logging(s, "note", "f", 1);
        let e = f.read("in", k).asynchronous().knob("waiting", 2);
        e.gate(Gate::default().knob("latency", 20));
        s.output(f.out("out")).named("f");
    };
    for (program, once) in [(held, false), (gated, true)] {
        let text = built(program);
        let mut p = planted(&slow, program, 2);
        let start = Instant::now();
        let mut set = 0;
        let arrived = || numbers_got(&slow, 1);
        while arrived().iter().collect::<std::collections::HashSet<_>>().len() < 5 {
            assert!(start.elapsed() < HANG, "{text}: set {set} times, arrived {:?}", arrived());
            set += 1;
            p.set_input("k", &InputElement::of("Vec<u32>", &[]), vec![set]).unwrap();
            frame_stored(&mut p, SCREEN).unwrap_or_else(|f| panic!("{f}"));
        }
        // Set no more: the last one set arrives.
        frames_until(&mut p, |_| arrived().contains(&set), "the last value never arrived");
        let got = arrived();
        assert!(got.windows(2).all(|w| w[0] <= w[1]) && got.iter().all(|&v| v >= 1 && v <= set), "{text}: {got:?}");
        assert!(!once || got.windows(2).all(|w| w[0] < w[1]), "{text}: {got:?}");
        let gave = numbers_got(&slow, 0);
        assert!(once || gave.starts_with(&got), "{text}: gave {gave:?}, arrived {got:?}");
    }
}

/// A source counting its runs read in its producer, observed on and off on the running program:
/// what a run gave is shown at most once, in order.
#[test]
fn an_edge_within_a_producer_observed_shows_each_of_its_runs_once() {
    let slow = Arc::new(Slow::default());
    let within_q = |s: &Structure| {
        let n = s.node("number").named("n");
        let q = logging(s, "note", "q", 0);
        let f = logging(s, "note", "f", 1);
        q.read("in", n.out("out"));
        f.read("in", q.out("out")).asynchronous();
        s.output(f.out("out")).named("f");
    };
    let mut p = planted(&slow, within_q, 2);
    let mut last = 0;
    for round in 0..3 {
        p.observe(0, Some("seen")).unwrap_or_else(|e| panic!("{e}"));
        let start = Instant::now();
        let mut shown = 0;
        while shown < 5 {
            assert!(start.elapsed() < Duration::from_secs(30), "round {round}: {shown} shown");
            let out = frame_stored(&mut p, SCREEN).unwrap_or_else(|f| panic!("{f}"));
            for &v in out.iter().find(|o| o.0 == "seen").expect("observed").1.iter() {
                assert!(v > last, "round {round}: {v} after {last}");
                last = v;
                shown += 1;
            }
        }
        p.observe(0, None).unwrap_or_else(|e| panic!("{e}"));
        frame_stored(&mut p, SCREEN).unwrap_or_else(|f| panic!("{f}"));
    }
}

/// What `counts` says of node `node` (0 when it says nothing).
fn of(counts: &[(String, u64)], node: &str) -> u64 {
    counts.iter().find(|(n, _)| n == node).map_or(0, |c| c.1)
}

/// The numbers a reader got in the runs that got any, each run one number.
fn numbers_got(slow: &Slow, log: usize) -> Vec<u32> {
    slow.logs.lock().unwrap()[log].iter().filter(|v| !v.is_empty()).map(|v| {
        assert_eq!(v.len(), 1, "{v:?}");
        v[0]
    }).collect()
}

/// The frame's source `src` (1, 2, 3, ... a frame) read by a slow producer `q` (`delay` ms a
/// run) over an edge on which `waiting` may wait; `q`'s value read back by the frame's `g`.
fn from_the_frame(slow: &Arc<Slow>, waiting: f64, delay: u64) -> Program {
    let read_back = |s: &Structure| {
        let src = s.node("number").named("src");
        let q = logging(s, "note", "q", 0).knob("delay", delay as f64);
        let g = logging(s, "note", "g", 1);
        q.read("in", src.out("out")).asynchronous().knob("waiting", waiting);
        g.read("in", q.out("out")).asynchronous().knob("waiting", waiting);
        s.output(src.out("out")).named("s");
        s.output(g.out("out")).named("g");
    };
    // The frame's source and what it reads back arrive together: one part, the frame.
    let mut lib = library();
    lib.components_mut().extend([("number", maker(slow, number)), ("note", maker(slow, note))]);
    let mut g = built(read_back);
    mr_testing::together(&mut g, &mut lib);
    *slow.logs.lock().unwrap() = vec![vec![]; 2];
    let mut p = compile(&g, &lib).unwrap().unwrap_or_else(|e| panic!("{e:?}"));
    let shown = p.edges().iter().find(|e| e.edge == "src.out -> q.in").unwrap().clone();
    assert!(shown.replaces && shown.to_string().contains(mr_core::REPLACES), "{shown}");
    assert!(!p.edges().iter().find(|e| e.edge == "q.out -> g.in").unwrap().replaces);
    assert_eq!(p.outputs().iter().map(|o| o.0.as_str()).collect::<Vec<_>>(), ["o.s", "o.g"]);
    frame_stored(&mut p, SCREEN).unwrap_or_else(|f| panic!("{f}"));
    p
}

#[test]
fn a_producer_reading_the_frame_never_holds_it_and_replaced_values_are_counted() {
    let slow = Arc::new(Slow::default());
    let free = slow.clone();
    within(Duration::from_secs(60), move || free.let_all(), move || {
        // One may wait: the producer, ten times slower than needed, sees values in order with
        // gaps, the frame never held; every value given was replaced, taken or waits.
        let mut p = from_the_frame(&slow, 1.0, 100);
        let start = Instant::now();
        let mut given = 1;
        // Held at each of its frames, it would give no value replacing another.
        while of(&p.replaced(), "src") == 0 || of(&p.arrived(), "src") < 2 {
            assert!(start.elapsed() < Duration::from_secs(30), "replaced {:?}, taken {:?}", p.replaced(), p.arrived());
            frame_stored(&mut p, SCREEN).unwrap_or_else(|f| panic!("{f}"));
            given += 1;
            std::thread::sleep(Duration::from_millis(10));
        }
        let (replaced, taken) = (of(&p.replaced(), "src"), of(&p.arrived(), "src"));
        assert!(replaced + taken <= given && given - replaced - taken <= 1, "replaced {replaced} + taken {taken} vs given {given}");
        let got = numbers_got(&slow, 0);
        assert!(got.windows(2).all(|w| w[0] < w[1]) && got.len() < given as usize, "{got:?}");
        // What the producer gave reaches the frame.
        while numbers_got(&slow, 1).is_empty() {
            assert!(start.elapsed() < Duration::from_secs(30), "nothing came back");
            frame_stored(&mut p, SCREEN).unwrap_or_else(|f| panic!("{f}"));
            std::thread::sleep(Duration::from_millis(10));
        }
        let back = numbers_got(&slow, 1);
        assert!(back.windows(2).all(|w| w[0] < w[1]) && back.iter().all(|v| numbers_got(&slow, 0).contains(v)), "{back:?}");
        println!("waiting=1: {} of {given} given taken, {replaced} replaced; came back {back:?}", got.len());
        drop(p);

        // Any number may wait: every value once in order, none replaced.
        let mut p = from_the_frame(&slow, f64::INFINITY, 5);
        for _ in 0..29 {
            frame_stored(&mut p, SCREEN).unwrap_or_else(|f| panic!("{f}"));
        }
        let start = Instant::now();
        while numbers_got(&slow, 0).len() < 30 {
            assert!(start.elapsed() < Duration::from_secs(30), "stopped at {:?}", numbers_got(&slow, 0));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(numbers_got(&slow, 0), (1..=30).collect::<Vec<u32>>());
        assert_eq!((of(&p.replaced(), "src"), of(&p.arrived(), "src")), (0, 30));
        while numbers_got(&slow, 1).len() < 30 {
            assert!(start.elapsed() < Duration::from_secs(30), "came back {:?}", numbers_got(&slow, 1));
            frame_stored(&mut p, SCREEN).unwrap_or_else(|f| panic!("{f}"));
        }
        assert_eq!(numbers_got(&slow, 1)[..30], (1..=30).collect::<Vec<u32>>());
    });
}

/// A planted type of open functions (natively a function of a number).
type Opened = std::sync::Arc<dyn Fn(u32) -> u32 + Send + Sync>;

/// A planted node with a count as its state, raised by `step` each run; its open functions
/// add the count (and, given one, what the open functions it calls give for 0).
struct Counter {
    count: u32,
    step: u32,
}

impl DynNode for Counter {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            self.count += self.step;
            return;
        }
        let count = self.count;
        // The counting by 1 calls another (see `opened_parts`).
        let called: Option<Opened> = (self.step == 1).then(|| io.input::<Opened>(0).clone());
        io.put::<Opened>(0, std::sync::Arc::new(move |x: u32| x + count + called.as_ref().map_or(0, |c| c(0))));
    }
    fn words_version(&self) -> u64 {
        self.count as u64
    }
    fn words(&self) -> Vec<Vec<u32>> {
        vec![vec![self.count]]
    }
    fn takes_words(&self) -> bool {
        true
    }
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        self.count = words[0][0];
    }
}

/// Hands on what the open functions it takes give for a number.
struct Asks(u32);

impl DynNode for Asks {
    fn call(&mut self, _: usize, io: &mut Io) {
        let f = io.input::<Opened>(0).clone();
        io.put(0, vec![f(self.0)]);
    }
}

/// The first API of the library holding words.
fn words_api() -> &'static str {
    mr_parts::library().apis().iter().find(|(_, a)| !a.facts.native).map(|(n, _)| *n).expect("an API holding words")
}

/// Numbers with a stored form in the API holding words too (one `u32` each).
fn words_numbers(name: &'static str) -> Port {
    static TYPES: std::sync::OnceLock<[mr_core::ApiType; 1]> = std::sync::OnceLock::new();
    let types = TYPES.get_or_init(|| [mr_core::ApiType { api: words_api(), name: "u32", decls: "" }]);
    let mut port = numbers(name);
    port.stored.as_mut().expect("stored").types = types;
    port
}

/// The code of the planted counting nodes and reader in the API holding words.
const COUNTER_CODE: &str = "@group(0) @binding($bind.0) var<storage, read_write> $self.count: array<u32>;\n\
     fn $self.f.f(x: u32) -> u32 { return x + $self.count[0]; }\n";
const CALLING_CODE: &str = "@group(0) @binding($bind.0) var<storage, read_write> $self.count: array<u32>;\n\
     fn $self.f.f(x: u32) -> u32 { return x + $self.count[0] + $b.f(0u); }\n";
const ASKING_CODE: &str = "fn $self.run() -> u32 { return $f.f(0u); }\n";

/// A planted counting source of open functions (`base`: by 100, calling nothing; `give`: by 1,
/// calling one, which it may take asynchronously), and a reader taking them asynchronously, the type stating an empty value
/// (every number 0) or not; their open functions and the reader also in the API holding words.
fn opened_parts(empty: bool) -> [Component; 3] {
    let mut port = Port::of::<Opened>("f");
    if empty {
        static EMPTY: std::sync::OnceLock<[(&'static str, &'static str); 1]> = std::sync::OnceLock::new();
        let code = EMPTY.get_or_init(|| [(words_api(), "fn $self.value.f(x: u32) -> u32 { return 0u; }\n")]);
        port = port.empty(mr_core::Empty { native: || Box::new(std::sync::Arc::new(|_: u32| 0u32) as Opened), code, offers: &[] });
    }
    let native: Vec<&'static str> = mr_parts::library().apis().iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect();
    let both: Vec<&'static str> = native.iter().copied().chain([words_api()]).collect();
    let counter = |calls: bool, new: fn(&Knobs) -> Box<dyn DynNode>| {
        let mut reads = vec![Read::State];
        if calls {
            reads.push(Read::Input { input: 0, how: Access::Calls });
        }
        Component {
            inputs: if calls { vec![Port { name: "b", ..port.clone() }.asynchronous()] } else { vec![] },
            outputs: vec![port.clone()],
            functions: vec![
                FnDecl { reads: vec![Read::State], writes: vec![Write::State], apis: native.clone(), pure: false, ..FnDecl::new("tick", Domain::Once) },
                FnDecl {
                    reads,
                    writes: vec![Write::Output { port: 0, how: Out::Callable }],
                    apis: both.clone(),
                    ..FnDecl::new("f", Domain::Open)
                },
            ],
            code: vec![(words_api(), if calls { CALLING_CODE } else { COUNTER_CODE })],
            ..Component::new("A planted node.", mr_core::node_maker(new))
        }
    };
    let base = counter(false, |_| Box::new(Counter { count: 0, step: 100 }));
    let give = counter(true, |_| Box::new(Counter { count: 0, step: 1 }));
    let mut take = once(vec![port.asynchronous()], words_numbers("out"), vec![], |_| Box::new(Asks(0)));
    take.functions[0].reads = vec![Read::Input { input: 0, how: Access::Calls }];
    take.functions[0].apis = both;
    take.code = vec![(words_api(), ASKING_CODE)];
    [base, give, take]
}

fn opened(empty: bool) -> Library {
    let mut lib = mr_parts::library();
    let parts: [fn() -> Component; 3] = if empty {
        [|| opened_parts(true)[0].clone(), || opened_parts(true)[1].clone(), || opened_parts(true)[2].clone()]
    } else {
        [|| opened_parts(false)[0].clone(), || opened_parts(false)[1].clone(), || opened_parts(false)[2].clone()]
    };
    lib.components_mut().extend([("base", mr_core::component_maker(parts[0])), ("give", mr_core::component_maker(parts[1])), ("take", mr_core::component_maker(parts[2]))]);
    lib
}

#[test]
fn open_functions_cross_as_the_state_of_the_nodes_they_are_made_over() {
    let structure = given(PLAIN, ASYNC);
    // Without an empty value: a mismatch of types.
    let e = compile(&structure, &opened(false)).unwrap().err().expect("refused");
    assert!(e.len() == 1 && e[0].reason.starts_with("mismatched types: g.f carries") && e[0].reason.contains("states no empty value"), "{e:?}");
    // With one: each value the producer finished, the open functions over the state of the
    // source and of the node they call as the run ended (k runs: k + 100 k), arrives in one
    // frame, oldest first; a frame with none holds the empty value (0). The reading program
    // made its own nodes: what they give comes from the words alone.
    // The reader natively, then on the GPU (the open functions compiled into it, their nodes'
    // state uploaded there).
    arrive_counted(&structure, "", 101);
}

/// `text` (the planted counting sources read asynchronously by `t`) run with the reader
/// natively, then on the GPU: the first five values arrived are `per` k for the k-th.
fn arrive_counted(g: &BuiltStructure, how: &str, per: u32) {
    for (structure, on) in on_both(g) {
        let Some(p) = compile(&structure, &opened(true)) else {
            eprintln!("SKIPPED: {on}");
            continue;
        };
        let mut p = p.unwrap_or_else(|e| panic!("{how}{on}: {e:?}"));
        let start = Instant::now();
        let (mut got, mut empty) = (vec![], 0);
        while got.len() < 5 {
            assert!(start.elapsed() < Duration::from_secs(30), "{how}{on}: arrived {got:?}");
            let out = frame_stored(&mut p, SCREEN).unwrap_or_else(|f| panic!("{how}{on}: {f}"));
            match out.iter().find(|o| o.0 == "t").expect("an output").1[0] {
                0 => empty += 1,
                v => got.push(v),
            }
        }
        assert_eq!(got, (1..=5).map(|k| per * k).collect::<Vec<u32>>(), "{how}{on}");
        println!("{how}{on}: arrived {got:?}, {empty} frames empty");
    }
}

#[test]
fn open_functions_crossing_gates_arrive_as_ungated() {
    // The state of the nodes they are made over crosses each gate in the producer, which makes
    // them again past it; the reading program makes those again from what arrived.
    let at_5: Mark = |e| e.asynchronous().gate(Gate::default().knob("latency", 5));
    for (first, second, how) in [
        (PLAIN, ASYNC_GATE, "the asynchronous edge gated, "),
        (PLAIN, at_5, "the asynchronous edge gated at 5 ms, "),
        (GATE_2, ASYNC_GATE, "both edges gated, "),
        (GATE, ASYNC, "the called edge gated, "),
    ] {
        arrive_counted(&given(first, second), how, 101);
    }
}

/// Gives [1], [2], [3], ... one a run.
struct Count(u32);

impl DynNode for Count {
    fn call(&mut self, _: usize, io: &mut Io) {
        self.0 += 1;
        io.put(0, vec![self.0]);
    }
}

/// A planted node whose open functions read a stored value: they add the first number of
/// `n` and what the open functions of `b` give for 0.
struct Reads;

impl DynNode for Reads {
    fn call(&mut self, _: usize, io: &mut Io) {
        let (called, n) = (io.input::<Opened>(0).clone(), io.input::<Vec<u32>>(1).first().copied().unwrap_or(0));
        io.put::<Opened>(0, std::sync::Arc::new(move |x: u32| x + n + called(0)));
    }
}

const READS_CODE: &str = "fn $self.f.f(x: u32) -> u32 { return x + $any.n(0u) + $b.f(0u); }\n";

/// The planted counting parts ([`opened`], with an empty value) and `count` (numbers counting
/// runs) and `reads` (open functions reading a stored value, [`Reads`]), also in the API
/// holding words.
fn reading() -> Library {
    let mut lib = opened(true);
    let count = || once(vec![], words_numbers("out"), vec![], |_| Box::new(Count(0)));
    lib.components_mut().push(("count", mr_core::component_maker(count)));
    let reads = || {
        let port = opened_parts(true)[0].outputs[0].clone();
        let both: Vec<&'static str> =
            library().apis().iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).chain([words_api()]).collect();
        Component {
            inputs: vec![Port { name: "b", ..port.clone() }, words_numbers("n")],
            outputs: vec![port],
            functions: vec![FnDecl {
                reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::AtAny }],
                writes: vec![Write::Output { port: 0, how: Out::Callable }],
                apis: both,
                ..FnDecl::new("f", Domain::Open)
            }],
            code: vec![(words_api(), READS_CODE)],
            ..Component::new("A planted node.", mr_core::node_maker(|_| Box::new(Reads)))
        }
    };
    lib.components_mut().push(("reads", mr_core::component_maker(reads)));
    // `take`, asking for 7.
    lib.components_mut().push(("take7", mr_core::component_maker(|| Component {
        new: mr_core::node_maker(|_| Box::new(Asks(7))),
        code: vec![(words_api(), "fn $self.run() -> u32 { return $f.f(7u); }\n")],
        ..opened_parts(true)[2].clone()
    })));
    lib
}

/// `text` run as [`arrive_counted`] does, over the library with the reading parts.
fn arrive_reading(g: &BuiltStructure, how: &str, per: u32) {
    for (structure, on) in on_both(g) {
        let Some(p) = compile(&structure, &reading()) else {
            eprintln!("SKIPPED: {on}");
            continue;
        };
        let mut p = p.unwrap_or_else(|e| panic!("{how}{on}: {e:?}"));
        let start = Instant::now();
        let (mut got, mut empty) = (vec![], 0);
        while got.len() < 5 {
            assert!(start.elapsed() < Duration::from_secs(30), "{how}{on}: arrived {got:?}");
            let out = frame_stored(&mut p, SCREEN).unwrap_or_else(|f| panic!("{how}{on}: {f}"));
            match out.iter().find(|o| o.0 == "t").expect("an output").1[0] {
                0 => empty += 1,
                v => got.push(v),
            }
        }
        assert_eq!(got, (1..=5).map(|k| per * k).collect::<Vec<u32>>(), "{how}{on}");
        println!("{how}{on}: arrived {got:?}, {empty} frames empty");
    }
}

#[test]
fn open_functions_reading_a_stored_value_carry_it_across() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    // The producer's run k: `c` gives [k], `b` counts 100 k; the open functions of `a` read
    // both, so what arrives gives k + 100 k: the stored value crossed beside the nodes' words.
    for (count, taken, how) in [
        (PLAIN, ASYNC, "asynchronous, "),
        (PLAIN, ASYNC_GATE_2, "asynchronous and gated at 2 ms, "),
        (GATE, ASYNC, "the value's edge gated, "),
    ] {
        arrive_reading(&read_by_a(count, taken), how, 101);
    }
    // Read by two nodes of the closure (crossing once): k + (k + 100 k).
    let twice = [("b", "base"), ("c", "count"), ("a", "reads"), ("d", "reads"), ("t", "take")];
    let two = wired(twice, |_, [b, c, a, d, t]| {
        a.read("b", b.out("f"));
        d.read("b", a.out("f"));
        a.read("n", c.out("out"));
        d.read("n", c.out("out"));
        t.read("f", d.out("f")).asynchronous();
    });
    arrive_reading(&two, "read twice, ", 102);
    // Through a gate in the reader's own frame (latency 0 and 2 ms): frame k gives k + 100 k.
    for (latency, gated) in [(0, GATE_0), (2, GATE_2)] {
        for (structure, on) in on_both(&read_by_a(PLAIN, gated)) {
            let Some(p) = compile(&structure, &reading()) else {
                eprintln!("SKIPPED: {on}");
                continue;
            };
            let mut p = p.unwrap_or_else(|e| panic!("gated at {latency} ms {on}: {e:?}"));
            let got: Vec<u32> = (0..5)
                .map(|_| frame_stored(&mut p, SCREEN).unwrap_or_else(|f| panic!("{f}")).iter().find(|o| o.0 == "t").unwrap().1[0])
                .collect();
            assert_eq!(got, (1..=5).map(|k| 101 * k).collect::<Vec<u32>>(), "gated at {latency} ms {on}");
        }
    }
    // Every piece lost: a hole of zeros in the place of each word (`b`'s count, the value
    // read), so the run goes on over them: 0 + [0] + 0, asked for 7 to be told from the empty
    // value's 0. One piece a word and a seed losing some: each word as sent or zero.
    let whole = Gate::default().knob("loss", 1);
    let pieces = Gate::default().knob("loss", 0.5).knob("piece", 4).knob("seed", 3);
    for (gate, lost) in [(whole, true), (pieces, false)] {
        for gpu in [false, true] {
            for timing in [PLAIN, ASYNC] {
                let mut g = read_by_a(PLAIN, |e| timing(e).gate(gate.clone()));
                node_mut(&mut g, "t").component = "take7".into();
                let text = t_on_gpu(&g, gpu);
                let Some(p) = compile(&text, &reading()) else { continue };
                let mut p = p.unwrap_or_else(|e| panic!("{text}: {e:?}"));
                let (start, mut got) = (Instant::now(), vec![]);
                while got.len() < 12 {
                    assert!(start.elapsed() < Duration::from_secs(30), "{text}: gave {got:?}");
                    let out = frame_stored(&mut p, SCREEN).unwrap_or_else(|f| panic!("{text}: {f}"));
                    got.extend(Some(out.iter().find(|o| o.0 == "t").unwrap().1[0]).filter(|&v| v != 0));
                }
                for (k, &v) in (1..).zip(&got) {
                    let v = v - 7;
                    let whole: &[u32] = if lost { &[0] } else { &[0, k, 100 * k, 101 * k] };
                    assert!(whole.contains(&v), "{text}: value {k} of {got:?}");
                }
                assert!(lost || (got.iter().any(|&v| v != 7) && (1..).zip(&got).any(|(k, &v)| v != 7 + 101 * k)), "{text}: {got:?}");
            }
        }
    }
}

#[test]
fn late_open_functions_read_what_they_read_as_it_stood_the_frame_before() {
    // Frame k: `c` gives [k], `b` counts 100 k. `a` reads `c` late (k - 1) and is read late
    // itself: frame k calls `a` as it stood at the end of frame k - 1, over `b` then (100 (k -
    // 1)) and `n` then (k - 2, the value of two frames before); the first frame calls the
    // empty value, the second reads `n` empty.
    let want = vec![0, 100, 201, 302, 403];
    for (structure, on) in on_both(&read_by_a(LATE, LATE)) {
        let Some(p) = compile(&structure, &reading()) else {
            eprintln!("SKIPPED: {on}");
            continue;
        };
        let mut p = p.unwrap_or_else(|e| panic!("{on}: {e:?}"));
        let got: Vec<u32> = (0..5)
            .map(|_| frame_stored(&mut p, SCREEN).unwrap_or_else(|f| panic!("{on}: {f}")).iter().find(|o| o.0 == "t").unwrap().1[0])
            .collect();
        assert_eq!(got, want, "{on}");
    }
}

#[test]
fn late_open_functions_call_late_ones_as_they_stood_the_frame_before() {
    // Frame k: `b` counts 100 k, `g` and `h` count k. `t` calls `g` late, which calls `b`
    // late: `g` as it stood at the end of frame k - 1 (k - 1), over `b` as `g` then called it,
    // at the end of frame k - 2 (100 (k - 2)); the first frame calls the empty value (0), the
    // second `g` calling `b` empty.
    let two = &given(LATE, LATE);
    // A chain of three: `h` (k - 1) calls `g` (k - 2) calls `b` (100 (k - 3)).
    let three = &given_twice(LATE, LATE, LATE);
    let five = |v: &[u32]| v.len() == 5;
    for gpu in [false, true] {
        let Some(got) = given_by_t(two, gpu, five) else {
            eprintln!("SKIPPED: on the GPU");
            continue;
        };
        assert_eq!(got, vec![0, 1, 102, 203, 304], "two, gpu {gpu}");
        assert_eq!(given_by_t(three, gpu, five).unwrap(), vec![0, 1, 3, 105, 207], "three, gpu {gpu}");
    }
    // `b` raised on the GPU, its state written there in place: the words of two frames before
    // are a copy of their own.
    let mut ticking = two.clone();
    node_mut(&mut ticking, "b").component = "ticking".into();
    on_gpu(&mut ticking, |n| n.id != "g");
    if let Some(p) = compile(&ticking, &wordless()) {
        let mut p = p.unwrap_or_else(|e| panic!("{e:?}"));
        let got: Vec<u32> = (0..5).map(|_| frame_stored(&mut p, SCREEN).unwrap().iter().find(|o| o.0 == "t").unwrap().1[0]).collect();
        assert_eq!(got, vec![0, 1, 102, 203, 304], "b ticking on the GPU");
    }
    // `b` raised from what `t` gives, so after every function calling open functions late has
    // run: `b` as the run before ended needs no copy for those calling it in the frame, but for
    // `g` late over it, which takes its words at the next frame's start.
    let looped = [("b", "ticking_fed"), ("g", "give"), ("t", "take")];
    let mut fed = wired(looped, |_, [b, g, t]| {
        b.read("n", t.out("out"));
        g.read("b", b.out("f")).late();
        t.read("f", g.out("f")).late();
    });
    on_gpu(&mut fed, |n| n.id != "g");
    if let Some(p) = compile(&fed, &wordless()) {
        let mut p = p.unwrap_or_else(|e| panic!("{e:?}"));
        let got: Vec<u32> = (0..6).map(|_| frame_stored(&mut p, SCREEN).unwrap().iter().find(|o| o.0 == "t").unwrap().1[0]).collect();
        assert_eq!(got, vec![0, 1, 102, 203, 304, 405], "b raised last");
    }
    // Late edges calling each other in a cycle would need as many frames as have run.
    let cycle = wired([("g", "give"), ("h", "give"), ("t", "take")], |_, [g, h, t]| {
        h.read("b", g.out("f")).late();
        g.read("b", h.out("f")).late();
        t.read("f", h.out("f")).late();
    });
    let e = compile(&cycle, &opened(true)).unwrap().err().expect("refused");
    assert!(!e.is_empty() && e.iter().all(|e| e.reason.starts_with("a self-reference")), "{e:?}");
}

/// A planted node as `Counter`, except that it cannot take its words back.
struct NoWords(Counter);

impl DynNode for NoWords {
    fn call(&mut self, f: usize, io: &mut Io) {
        self.0.call(f, io);
    }
    fn words_version(&self) -> u64 {
        self.0.words_version()
    }
    fn words(&self) -> Vec<Vec<u32>> {
        self.0.words()
    }
}

/// The counting by 100 raised in the API holding words too.
const TICKING_CODE: &str = "@group(0) @binding($bind.0) var<storage, read_write> $self.count: array<u32>;\n\
     fn $self.f.f(x: u32) -> u32 { return x + $self.count[0]; }\n\
     fn $self.tick() { $self.count[0] = $self.count[0] + 100u; }\n";

/// The same, raised by 100 whatever the numbers it reads.
const TICKING_FED_CODE: &str = "@group(0) @binding($bind.0) var<storage, read_write> $self.count: array<u32>;\n\
     fn $self.f.f(x: u32) -> u32 { return x + $self.count[0]; }\n\
     fn $self.tick() { $self.count[0] = $self.count[0] + max(100u, min($any.n(0u), 1u)); }\n";

/// The planted counting parts ([`opened`], with an empty value) and the counting by 100 as
/// `base_nw` (cannot take its words), `ticking` (raised in the API holding words too),
/// `ticking_fed` (so too, after what it reads) and `ticking_nw` (both the first).
fn wordless() -> Library {
    let mut lib = opened(true);
    lib.components_mut().push(("base_nw", mr_core::component_maker(|| Component { new: mr_core::node_maker(|_| Box::new(NoWords(Counter { count: 0, step: 100 }))), ..opened_parts(true)[0].clone() })));
    fn ticking(new: fn(&Knobs) -> Box<dyn DynNode>) -> Component {
        let mut c = opened_parts(true)[0].clone();
        c.functions[0].apis = c.functions[1].apis.clone();
        c.code = vec![(words_api(), TICKING_CODE)];
        Component { new: mr_core::node_maker(new), ..c }
    }
    lib.components_mut().push(("ticking", mr_core::component_maker(|| ticking(|_| Box::new(Counter { count: 0, step: 100 })))));
    lib.components_mut().push(("ticking_fed", mr_core::component_maker(|| {
        let mut c = ticking(|_| Box::new(Counter { count: 0, step: 100 }));
        c.inputs = vec![words_numbers("n")];
        c.functions[0].reads.push(Read::Input { input: 0, how: Access::AtAny });
        c.code = vec![(words_api(), TICKING_FED_CODE)];
        c
    })));
    lib.components_mut().push(("ticking_nw", mr_core::component_maker(|| ticking(|_| Box::new(NoWords(Counter { count: 0, step: 100 }))))));
    lib
}

#[test]
fn open_functions_called_natively_over_words_need_their_component_to_take_them() {
    // An open function runs where its caller runs, over its state in a form its component
    // gives: called natively over words (arrived from another program, or living on the GPU),
    // a component that cannot take its words lacks the implementation that placement needs.
    let called = |component: &str, mark: Mark| {
        wired([("b", component), ("t", "take")], |_, [b, t]| {
            mark(t.read("f", b.out("f")));
        })
    };
    let arrive = called("base_nw", ASYNC);
    let e = compile(&arrive, &wordless()).unwrap().err().expect("refused");
    assert!(e.len() == 1 && e[0].reason.starts_with("invalid in ") && e[0].reason.contains("no code to rebuild that state here"), "{e:?}");
    arrive_counted(&called("base", ASYNC), "taking its words, ", 100);
    let ticking = |component: &str| {
        let mut g = called(component, PLAIN);
        on_gpu(&mut g, |n| n.id == "b");
        g
    };
    let Some(p) = compile(&ticking("ticking"), &wordless()) else {
        eprintln!("SKIPPED: on the GPU");
        return;
    };
    // Taking its words: frame k gives the count raised on the GPU, 100 k.
    let mut p = p.unwrap_or_else(|e| panic!("{e:?}"));
    let got: Vec<u32> = (0..3).map(|_| frame_stored(&mut p, SCREEN).unwrap().iter().find(|o| o.0 == "t").unwrap().1[0]).collect();
    assert_eq!(got, vec![100, 200, 300]);
    let e = compile(&ticking("ticking_nw"), &wordless()).unwrap().err().expect("refused");
    assert!(e.len() == 1 && e[0].reason.starts_with("invalid in ") && e[0].reason.contains("no code to rebuild that state here"), "{e:?}");
}

/// Open functions observed whose state arrived, called by their reader in the API holding words:
/// a handle has a value where their component takes its words; where it takes none it says why,
/// in the structure's text and observed while running, the reader going on as it did.
#[test]
fn a_handle_over_a_state_whose_component_takes_no_words_says_why() {
    for (component, takes) in [("base", true), ("base_nw", false)] {
        let taken = wired([("b", component), ("t", "take")], |_, [b, t]| {
            t.read("f", b.out("f")).asynchronous();
        });
        for written in [true, false] {
            let mut g = t_on_gpu(&taken, true);
            if written {
                g.edges[0].observe = Some("seen".into());
            }
            let Some(p) = compile(&g, &wordless()) else { return eprintln!("SKIPPED: no GPU") };
            let mut p = p.unwrap_or_else(|e| panic!("{e:?}"));
            if !written {
                frames_until(&mut p, |p| of(&p.arrived(), "b") > 0, "nothing arrived");
                p.observe(0, Some("seen")).unwrap_or_else(|e| panic!("{e}"));
            }
            let handles = p.handles();
            assert!(handles.len() == 1 && handles[0].0 == "seen" && handles[0].1.is_ok() == takes, "{component}: {handles:?}");
            let start = Instant::now();
            let mut came = 0;
            while came < 3 {
                assert!(start.elapsed() < Duration::from_secs(30), "{component}: {came} came");
                let v = frame_stored(&mut p, SCREEN).unwrap_or_else(|f| panic!("{f}")).iter().find(|o| o.0 == "t").unwrap().1[0];
                assert!(v.is_multiple_of(100), "{component}: {v}");
                came += u32::from(v > 0);
                match p.handle("seen") {
                    Ok(f) if takes => assert_eq!(f.downcast_ref::<Opened>().expect("open functions")(0), v),
                    Err(why) if !takes => assert!(why.contains("`b as it arrived.f`") && why.contains("no code to rebuild its state there"), "{why}"),
                    other => panic!("{component}: {:?}", other.map(|_| "a value")),
                }
            }
        }
    }
}

/// What `t` gives frame by frame over `text` (the planted counting parts, [`opened`] with an
/// empty value), `t` natively or on the GPU, until `enough` holds of what it gave (30 s at
/// most); `None` where there is no GPU.
fn given_by_t(g: &BuiltStructure, gpu: bool, enough: impl Fn(&[u32]) -> bool) -> Option<Vec<u32>> {
    given_by_t_of(&opened(true), g, gpu, enough)
}

/// As [`given_by_t`], over the parts of `lib`.
fn given_by_t_of(
    lib: &Library,
    g: &BuiltStructure,
    gpu: bool,
    enough: impl Fn(&[u32]) -> bool,
) -> Option<Vec<u32>> {
    let structure = t_on_gpu(g, gpu);
    let mut p = compile(&structure, lib)?.unwrap_or_else(|e| panic!("{structure}: {e:?}"));
    let (start, mut got) = (Instant::now(), vec![]);
    while !enough(&got) {
        assert!(start.elapsed() < Duration::from_secs(30), "{structure}: gave {got:?}");
        let out = frame_stored(&mut p, SCREEN).unwrap_or_else(|f| panic!("{structure}: {f}"));
        got.push(out.iter().find(|o| o.0 == "t").expect("an output").1[0]);
    }
    Some(got)
}

/// Checks that `got`, values of open functions of `g` (counting by 1) calling those of `b`
/// (counting by 100) as they arrived, the k-th of them made over `g`'s count k - `shift` (0
/// for the first `shift`, the empty value), called each value of `b` once in order, those
/// made when none had arrived calling the empty value: k - shift + 100 j, j counting those
/// arrived. Returns how many arrived, and how many were called empty.
fn arrived_once_in_order(got: &[u32], shift: u32, what: &str) -> (u32, u32) {
    let (mut j, mut empty) = (0, 0);
    for (k, &v) in (1..).zip(got) {
        if k <= shift {
            assert_eq!(v, 0, "{what}: {got:?}");
            continue;
        }
        let d = v.checked_sub(k - shift).unwrap_or_else(|| panic!("{what}: {got:?}"));
        assert_eq!(d % 100, 0, "{what}: {got:?}");
        match d / 100 {
            0 => empty += 1,
            next => {
                assert_eq!(next, j + 1, "{what}: {got:?}");
                j = next;
            }
        }
    }
    (j, empty)
}

#[test]
fn open_functions_crossing_call_late_and_arrived_ones_as_their_sender_held_them() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let five = |v: &[u32]| v.len() == 5;
    // Calling a late one: the frame's k-th value is k + 100 (k - 1), the first calling the
    // empty value; through a gate in the frame (at 0 and 2 ms) as without it.
    let late_want: Vec<u32> = (1..=5).map(|k| k + 100 * (k - 1)).collect();
    for gpu in [false, true] {
        let Some(plain) = given_by_t(&given(LATE, PLAIN), gpu, five) else {
            eprintln!("SKIPPED: on the GPU");
            continue;
        };
        assert_eq!(plain, late_want, "ungated, gpu {gpu}");
        for (gate, mark) in [("gate", GATE), ("gate latency=2", GATE_2)] {
            let got = given_by_t(&given(LATE, mark), gpu, five).unwrap();
            assert_eq!(got, plain, "{gate}, gpu {gpu}");
        }
        // Handed to the frame by a producer, gated or not: each arrives once in order, the
        // values of the frames above (the frame's own delay aside).
        let arriving =
            [("async", ASYNC), ("async gate", ASYNC_GATE), ("async gate latency=2", ASYNC_GATE_2)];
        for (edge, mark) in arriving {
            let text = given(LATE, mark);
            let got = given_by_t(&text, gpu, |v| v.iter().filter(|&&x| x != 0).count() == 5).unwrap();
            let arrived: Vec<u32> = got.into_iter().filter(|&x| x != 0).collect();
            assert_eq!(arrived, plain, "{edge}, gpu {gpu}");
        }
        // Calling one that arrived: each value of `b` called once in order, by the frame
        // through a gate in it (at 0 and 2 ms, and late: the first frame empty), or by a
        // producer handing them on (gated or not).
        for (edge, mark, shift, arrives) in [
            ("", PLAIN, 0, false),
            ("gate", GATE, 0, false),
            ("gate latency=2", GATE_2, 0, false),
            ("late gate", LATE_GATE, 1, false),
            ("async", ASYNC, 0, true),
            ("async gate latency=2", ASYNC_GATE_2, 0, true),
        ] {
            let what = format!("`async` into g, `{edge}` into t, gpu {gpu}");
            let text = given(ASYNC, mark);
            let take = |v: &[u32]| -> Vec<u32> { if arrives { v.iter().copied().filter(|&x| x != 0).collect() } else { v.to_vec() } };
            let got = given_by_t(&text, gpu, |v| {
                let v = take(v);
                v.len() >= 5 && arrived_once_in_order(&v, shift, "").0 >= 2
            })
            .unwrap();
            let (j, empty) = arrived_once_in_order(&take(&got), shift, &what);
            println!("{what}: {j} of b arrived in order, {empty} called empty");
        }
    }
}

/// The planted counting parts ([`opened_parts`]), their type's empty value giving 7 for every
/// number: another than a node not yet run gives.
fn sevens() -> Library {
    fn part(k: usize) -> Component {
        static CODE: std::sync::OnceLock<[(&'static str, &'static str); 1]> = std::sync::OnceLock::new();
        let code = CODE.get_or_init(|| [(words_api(), "fn $self.value.f(x: u32) -> u32 { return 7u; }\n")]);
        let mut c = opened_parts(true)[k].clone();
        for p in c.inputs.iter_mut().chain(&mut c.outputs).filter(|p| p.empty.is_some()) {
            p.empty = Some(mr_core::Empty { native: || Box::new(std::sync::Arc::new(|_: u32| 7u32) as Opened), code, offers: &[] });
        }
        c
    }
    let mut lib = mr_parts::library();
    let parts: [fn() -> Component; 3] = [|| part(0), || part(1), || part(2)];
    lib.components_mut().extend([("base", mr_core::component_maker(parts[0])), ("give", mr_core::component_maker(parts[1])), ("take", mr_core::component_maker(parts[2]))]);
    lib
}

#[test]
fn open_functions_crossing_call_the_empty_value_of_a_late_one_not_its_first_state() {
    // The first of them calls the empty value, the k-th what `b` gave at k - 1.
    let want: Vec<u32> = (1..=4).map(|k| k + if k == 1 { 7 } else { 100 * (k - 1) }).collect();
    let lib = sevens();
    for gpu in [false, true] {
        for (edge, mark) in [
            ("", PLAIN),
            ("gate", GATE),
            ("gate latency=2", GATE_2),
            ("async", ASYNC),
            ("async gate", ASYNC_GATE),
            ("async gate latency=2", ASYNC_GATE_2),
        ] {
            let text = given(LATE, mark);
            // A frame in which none has arrived gives the empty value itself.
            let arrived = |v: &[u32]| -> Vec<u32> { v.iter().copied().filter(|&x| x != 7).collect() };
            let Some(got) = given_by_t_of(&lib, &text, gpu, |v| arrived(v).len() == want.len()) else {
                eprintln!("SKIPPED: on the GPU");
                continue;
            };
            assert_eq!(arrived(&got), want, "`{edge}`, gpu {gpu}");
            assert!(edge.starts_with("async") || got.len() == want.len(), "`{edge}`, gpu {gpu}: {got:?}");
        }
    }
}

/// Open functions crossing a gate, or handed on by a producer, that call late ones calling late
/// ones: each as its sender held it, the late ones of two frames before among them, whether only
/// those cross or the late ones they call too.
#[test]
fn open_functions_crossing_call_late_ones_over_late_ones_as_their_sender_held_them() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    // Frame k: `h` (k) calls `g` late (k - 1), which calls `b` late (100 (k - 2)).
    // With `beside`, `u` takes `g` through a gate of its own: `b` late crosses there.
    let over = |taken: Mark, beside: bool| {
        wired(TWICE, |s, [b, g, h, t]| {
            g.read("b", b.out("f")).late();
            h.read("b", g.out("f")).late();
            if beside {
                let u = s.node("take").named("u");
                s.output(u.out("out")).named("u");
                u.read("f", g.out("f")).gate(Gate::default());
            }
            taken(t.read("f", h.out("f")));
        })
    };
    let five = |v: &[u32]| v.len() == 5;
    let arrived = |v: &[u32]| -> Vec<u32> { v.iter().copied().filter(|&x| x != 0).collect() };
    for gpu in [false, true] {
        let Some(plain) = given_by_t(&over(PLAIN, false), gpu, five) else {
            eprintln!("SKIPPED: on the GPU");
            continue;
        };
        assert_eq!(plain, vec![1, 3, 105, 207, 309], "ungated, gpu {gpu}");
        for beside in [false, true] {
            for (edge, mark) in [("gate", GATE), ("gate gate", GATE_GATE), ("gate latency=2", GATE_2)] {
                let got = given_by_t(&over(mark, beside), gpu, five).unwrap();
                assert_eq!(got, plain, "{edge}, {beside:?}, gpu {gpu}");
            }
        }
        for (edge, mark) in [("async", ASYNC), ("async gate", ASYNC_GATE)] {
            let got = given_by_t(&over(mark, false), gpu, |v| arrived(v).len() == 5).unwrap();
            assert_eq!(arrived(&got), plain, "{edge}, gpu {gpu}");
        }
    }
}

/// What `t` gives frame by frame, natively or on the GPU, over the library with the reading
/// parts, until a third value arrived: the k-th of them (of those that arrived themselves where
/// `arrives`) is `own` k, and, beyond the `shift`-th, at most the next arrived value more, the
/// j-th being `value` j.
fn late_open_over_arrived(
    g: &BuiltStructure,
    gpu: bool,
    arrives: bool,
    own: fn(u32) -> u32,
    value: fn(u32) -> u32,
    shift: u32,
) -> Option<()> {
    let text = t_on_gpu(g, gpu);
    let mut p = compile(&text, &reading())?.unwrap_or_else(|e| panic!("{text}: {e:?}"));
    let (start, mut got, mut j, mut empty) = (Instant::now(), vec![], 0, 0);
    while j < 3 {
        assert!(start.elapsed() < Duration::from_secs(30), "{text}: gave {got:?}");
        let out = frame_stored(&mut p, SCREEN).unwrap_or_else(|f| panic!("{text}: {f}"));
        let v = out.iter().find(|o| o.0 == "t").expect("an output").1[0];
        if arrives && v == 0 {
            continue;
        }
        got.push(v);
        let k = got.len() as u32;
        let d = v.checked_sub(own(k)).unwrap_or_else(|| panic!("{text}: {got:?}"));
        if d == 0 || k <= shift {
            assert_eq!(d, 0, "{text}: {got:?}");
            empty += 1;
        } else {
            j += 1;
            assert_eq!(d, value(j), "{text}: {got:?}");
        }
    }
    println!("{text}gpu {gpu}: {j} arrived in order, {empty} frames empty");
    Some(())
}

/// A late edge whose open functions call, with no gate, ones that arrived: frame k calls them
/// over the state that arrived in frame k - 1 (the empty value where none did), each arrived
/// value called once in order; through two late edges that of frame k - 2; what arrived reading
/// a stored value, or calling late functions of its producer; and in a producer itself.
#[test]
fn late_open_functions_call_arrived_ones_as_they_stood_the_frame_before() {
    // Counts of frame k of one late node, of two in a chain, of one read late and one not.
    let one = |k: u32| k - 1;
    let two = |k: u32| if k < 2 { 0 } else { (k - 1) + (k - 2) };
    let both = |k: u32| k + (k - 1);
    let hundreds = |j: u32| 100 * j;
    for gpu in [false, true] {
        let plain = given(ASYNC, LATE);
        let Some(()) = late_open_over_arrived(&plain, gpu, false, one, hundreds, 1) else {
            eprintln!("SKIPPED: on the GPU");
            continue;
        };
        let chain = given_twice(ASYNC, LATE, LATE);
        late_open_over_arrived(&chain, gpu, false, two, hundreds, 2).unwrap();
        let counted = [("b", "base"), ("c", "count"), ("a", "reads"), ("g", "give"), ("t", "take")];
        let value = wired(counted, |_, [b, c, a, g, t]| {
            a.read("b", b.out("f"));
            a.read("n", c.out("out"));
            g.read("b", a.out("f")).asynchronous();
            t.read("f", g.out("f")).late();
        });
        late_open_over_arrived(&value, gpu, false, one, |j| 101 * j, 1).unwrap();
        let late = given_twice(LATE, ASYNC, LATE);
        late_open_over_arrived(&late, gpu, false, one, |j| j + 100 * (j - 1), 1).unwrap();
        let producer = given_twice(ASYNC, LATE, ASYNC);
        late_open_over_arrived(&producer, gpu, true, both, hundreds, 1).unwrap();
    }
}

/// What `added` counts by: more than the ones of `g` and `h` come to in any run here.
const STEP: u32 = 100_000;

/// The counting by [`STEP`] whose open functions also add its knob `add`, as a value of its
/// node's and (the code holding it) of its code.
struct Added {
    counter: Counter,
    add: u32,
}

impl DynNode for Added {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            return self.counter.call(f, io);
        }
        let sum = self.counter.count + self.add;
        io.put::<Opened>(0, std::sync::Arc::new(move |x: u32| x + sum));
    }
    fn words_version(&self) -> u64 {
        self.counter.words_version()
    }
    fn words(&self) -> Vec<Vec<u32>> {
        self.counter.words()
    }
    fn takes_words(&self) -> bool {
        true
    }
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        self.counter.take_words(words);
    }
}

/// The planted counting parts ([`opened`], with an empty value), `note` and `added` ([`Added`]).
fn adding(slow: &Arc<Slow>) -> Library {
    let mut lib = opened(true);
    lib.components_mut().push(("note", maker(slow, note)));
    lib.components_mut().push(("added", mr_core::component_maker(|| Component {
        knobs: vec![KnobDecl { name: "add", ..Default::default() }],
        new: mr_core::node_maker(|k| Box::new(Added { counter: Counter { count: 0, step: STEP }, add: k.get("add") as u32 })),
        code: vec![(words_api(), "@group(0) @binding($bind.0) var<storage, read_write> $self.count: array<u32>;\n\
            fn $self.f.f(x: u32) -> u32 { return x + $self.count[0] + u32($knob.add); }\n\
            const_assert u32($knob.add) < 2500000000u;\n")],
        ..opened_parts(true)[0].clone()
    })));
    lib
}

#[test]
fn a_knob_reaches_the_open_functions_over_its_node_wherever_they_are_made_again() {
    let slow = Arc::new(Slow::default());
    let free = slow.clone();
    // Two programs of each of 15 structures: each has 30 s of its own below.
    within(Duration::from_secs(240), move || free.let_all(), move || {
        // Its many programs find the devices open (a keep counts on the thread taking it).
        let _keep = mr_core::Keep::new();
        const ADD: u32 = 2_000_000_000;
        let waiting: Mark = |e| e.asynchronous().knob("waiting", 3);
        let chain = [("b", "added"), ("g", "give"), ("h", "give"), ("t", "take")];
        let chain = wired_as("o", chain, |_, [b, g, h, t]| {
            g.read("b", b.out("f")).late();
            h.read("b", g.out("f")).late();
            t.read("f", h.out("f")).late();
        });
        // `b` read by the frame's `t` and, asynchronously, by `q`, whose value `n` reads.
        let fed = built(|s| {
            let b = s.node("added").named("b");
            let (t, q) = (s.node("take").named("t"), s.node("take").named("q"));
            let n = s.node("note").named("n");
            s.output(t.out("out")).named("at");
            s.output(n.out("out")).named("o");
            t.read("f", b.out("f"));
            q.read("f", b.out("f")).asynchronous();
            n.read("in", q.out("out")).asynchronous();
        });
        for text in [
            adds(PLAIN),
            adds(LATE),
            adds(GATE),
            adds(GATE_GATE),
            adds(LATE_GATE),
            adds(ASYNC),
            adds(ASYNC_GATE),
            adds_over(LATE, LATE),
            adds_over(LATE, GATE),
            adds_over(ASYNC, LATE),
            adds_over(ASYNC, GATE),
            adds_over(LATE, ASYNC),
            adds_over(waiting, waiting),
            chain,
            fed,
        ] {
            for gpu in [false, true] {
                let mut structure = text.clone();
                if gpu {
                    on_gpu(&mut structure, |n| n.component == "take");
                }
                *slow.logs.lock().unwrap() = vec![vec![]; 1];
                let Some(p) = compile(&structure, &adding(&slow)) else {
                    eprintln!("SKIPPED: on the GPU");
                    continue;
                };
                let mut p = p.unwrap_or_else(|e| panic!("{structure}: {e:?}"));
                let start = Instant::now();
                // What was counted, where something was.
                let mut got: Vec<u32> = vec![];
                let run = |p: &mut Program, got: &mut Vec<u32>, till: &dyn Fn(&[u32]) -> bool| {
                    while !till(got) {
                        assert!(start.elapsed() < Duration::from_secs(30), "{structure}: gave {got:?}");
                        let out = frame_stored(p, SCREEN).unwrap_or_else(|f| panic!("{structure}: {f}"));
                        let o = &out.iter().find(|o| o.0 == "o").expect("an output").1;
                        got.extend(o.first().filter(|&&v| v >= STEP));
                        // However late a producer runs: within the time limit no count comes to
                        // what tells it from the knob, or the ones from the steps.
                        std::thread::sleep(Duration::from_millis(2));
                    }
                };
                run(&mut p, &mut got, &|v| v.len() >= 8);
                p.set_knob("b", "add", ADD as f64).unwrap_or_else(|e| panic!("{structure}: {e}"));
                let before = got.len();
                run(&mut p, &mut got, &|v| v.iter().filter(|&&v| v >= ADD).count() >= 8);
                // First those of before the change, then those of after it, which count anew: never
                // the one's state with the other's knob.
                let new = got.iter().position(|&v| v >= ADD).expect("the knob arrived");
                let counted: Vec<u32> = got.iter().map(|v| v % ADD / STEP).collect();
                assert!(got[new..].iter().all(|&v| v >= ADD), "{structure}: {got:?}");
                // How soon is bounded by the run's time limit alone: how many frames pass while code
                // is built anew depends on the machine.
                assert!(new >= before, "{structure}: {got:?}");
                assert!(counted[..new].is_sorted() && counted[new..].is_sorted(), "{structure}: {got:?}");
                assert!(counted[new] < counted[new - 1], "{structure}: {got:?}");
                // A value its code does not build with, wherever that code is, is refused: the
                // program runs on with the one before.
                if gpu {
                    let e = p.set_knob("b", "add", 3e9).expect_err("refused");
                    assert!(e.starts_with("knob `add` of `b` refused: "), "{structure}: {e}");
                    let before = got.len();
                    run(&mut p, &mut got, &|v| v.len() >= before + 8);
                    assert!(got[before..].iter().all(|v| *v >= ADD), "{structure}: {got:?}");
                }
            }
        }
    });
}

/// The nodes made again are the system's, over the state of a node of the structure: they take its
/// knobs with it, and setting one of theirs is refused, naming the node of the structure.
#[test]
fn a_knob_of_a_node_made_again_is_refused_naming_the_node_as_written() {
    let slow = Arc::new(Slow::default());
    let late = "as the run before ended";
    let across = "across gate 1 of b.f -> t.f";
    for (text, ids) in [
        (adds(LATE), vec![format!("b {late}")]),
        (adds(GATE), vec![format!("b {across}")]),
        (adds(LATE_GATE), vec![format!("b {across}"), format!("b {across} {late}")]),
        (adds(ASYNC), vec!["b as it arrived".to_string()]),
        (adds_over(ASYNC, LATE), vec!["b as it arrived".to_string(), format!("b as it arrived {late}")]),
    ] {
        let compiled = compile(&text, &adding(&slow)).expect("on the CPU");
        let mut p = compiled.unwrap_or_else(|e| panic!("{text}: {e:?}"));
        for id in ids {
            for refused in [p.set_knob(&id, "add", 5.0).err(), p.knob_value(&id, "add", "5").err()] {
                let e = refused.unwrap_or_else(|| panic!("{text}: `{id}` took a knob"));
                assert!(e.contains(&format!("`{id}`")) && e.contains("of `b`"), "{text}: {e}");
            }
        }
        assert!(p.knobs_set().is_empty(), "{text}");
        p.set_knob("b", "add", 5.0).unwrap_or_else(|e| panic!("{text}: {e}"));
        // What was set stands when an edge is observed.
        let edge = p.knobs_set().to_vec();
        p.observe(0, Some("seen")).unwrap_or_else(|e| panic!("{text}: {e}"));
        assert_eq!(p.knobs_set(), edge, "{text}");
    }
}

/// Open functions at two outputs: `f` adds 1, `g` adds 2.
struct Two;

impl DynNode for Two {
    fn call(&mut self, k: usize, io: &mut Io) {
        io.put::<Opened>(k, std::sync::Arc::new(move |x: u32| x + 1 + k as u32));
    }
    fn takes_words(&self) -> bool {
        true
    }
    fn take_words(&mut self, _: Vec<Vec<u32>>) {}
}

fn two() -> Component {
    let base = opened_parts(true)[0].clone();
    let open = |name, port| FnDecl { name, writes: vec![Write::Output { port, how: Out::Callable }], reads: vec![], ..base.functions[1].clone() };
    Component {
        outputs: vec![base.outputs[0].clone(), Port { name: "g", ..base.outputs[0].clone() }],
        functions: vec![open("f", 0), open("g", 1)],
        new: mr_core::node_maker(|_| Box::new(Two)),
        code: vec![(words_api(), "fn $self.f.f(x: u32) -> u32 { return x + 1u; }\nfn $self.g.f(x: u32) -> u32 { return x + 2u; }\n")],
        ..base
    }
}

#[test]
fn open_functions_arrive_at_the_output_they_left() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let mut lib = opened(true);
    lib.components_mut().push(("two", mr_core::component_maker(two)));
    for timing in [ASYNC, ASYNC_GATE, ASYNC_GATE_GATE] {
        for outputs in [&["g"][..], &["f"], &["g", "f"], &["f", "g"]] {
            for gpu in [false, true] {
                let text = built(|s| {
                    let at = gpu.then(|| s.unit(&["gpu"]));
                    let two = s.node("two").named("s");
                    for &o in outputs {
                        let t = placed(s.node("take").named(&format!("t{o}")), at);
                        timing(t.read("f", two.out(o)));
                        s.output(t.out("out")).named(o);
                    }
                });
                let Some(p) = compile(&text, &lib) else {
                    eprintln!("SKIPPED: on the GPU");
                    continue;
                };
                let mut p = p.unwrap_or_else(|e| panic!("{text}: {e:?}"));
                let start = Instant::now();
                let mut seen = std::collections::HashSet::new();
                while seen.len() < outputs.len() {
                    assert!(start.elapsed() < Duration::from_secs(30), "{text}: seen {seen:?}");
                    for (name, words, _) in frame_stored(&mut p, SCREEN).unwrap_or_else(|f| panic!("{text}: {f}")) {
                        // The empty value until one arrived.
                        // (An output made apart holds no words before its first value.)
                        if words.first().is_some_and(|&w| w != 0) {
                            assert_eq!(words[0], if name == "f" { 1 } else { 2 }, "{text}: {name}");
                            seen.insert(name);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn open_functions_arriving_call_the_output_they_called_past_any_gates() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let mut lib = opened(true);
    lib.components_mut().push(("two", mr_core::component_maker(two)));
    for gates in [PLAIN, GATE, GATE_GATE] {
        for (output, want) in [("f", 1), ("g", 2)] {
            for gpu in [false, true] {
                // `give` (k-th run) adds k to what it calls gives for 0.
                let nodes = [("s", "two"), ("x", "give"), ("t", "take")];
                let through = wired_as("o", nodes, |_, [two, x, t]| {
                    gates(x.read("b", two.out(output)));
                    t.read("f", x.out("f")).asynchronous();
                });
                let text = t_on_gpu(&through, gpu);
                let Some(p) = compile(&text, &lib) else {
                    eprintln!("SKIPPED: on the GPU");
                    continue;
                };
                let mut p = p.unwrap_or_else(|e| panic!("{text}: {e:?}"));
                let (start, mut got) = (Instant::now(), vec![]);
                while got.len() < 3 {
                    assert!(start.elapsed() < Duration::from_secs(30), "{text}: gave {got:?}");
                    let out = frame_stored(&mut p, SCREEN).unwrap_or_else(|f| panic!("{text}: {f}"));
                    got.extend(out[0].1.iter().copied().filter(|&v| v != 0));
                }
                assert_eq!(got, (1..=3).map(|k| k + want).collect::<Vec<u32>>(), "{text}");
            }
        }
    }
}

// ---- A type whose values are changes, read by a part slower than its writer.

/// A planted list of steps.
struct Steps(Vec<u32>);

/// A port of [`Steps`], stating that its values are changes joined by `join` where one is given.
fn steps(name: &'static str, join: Option<mr_core::ChangesJoin>) -> Port {
    let upload = |v: &mr_core::Value| v.downcast_ref::<Steps>().expect("steps").0.clone();
    let download = |w: &[u32], _: Option<mr_core::Value>, _: u32| -> mr_core::Value { Box::new(Steps(w.to_vec())) };
    let port = Port::of::<Steps>(name).stored(Stored::new(1, upload, download));
    match join {
        Some(join) => port.changes(join),
        None => port,
    }
}

/// How many times [`counted_join`] was called, and the words it was given.
static JOINS: AtomicU64 = AtomicU64::new(0);
static JOINED_WORDS: AtomicU64 = AtomicU64::new(0);

/// Steps end to end, counting its calls and the words given.
fn counted_join(values: &[&[u32]], into: &mut Vec<u32>) {
    JOINS.fetch_add(1, Ordering::SeqCst);
    JOINED_WORDS.fetch_add(values.iter().map(|v| v.len() as u64).sum(), Ordering::SeqCst);
    mr_core::end_to_end(values, into);
}

/// What the planted parts of one test of changes share.
#[derive(Default)]
struct Stepped {
    /// The source's runs numbered beyond this (from 1) wait until it is raised.
    let_: AtomicU64,
    /// How many runs of the source began.
    made: AtomicU64,
    /// What the reader took, a list per run.
    took: Mutex<Vec<Vec<u32>>>,
    /// Per run of the reader that worked: how many steps of its work it did.
    worked: Mutex<Vec<u32>>,
}

impl Stepped {
    fn new() -> Arc<Stepped> {
        Arc::new(Stepped { let_: AtomicU64::new(u64::MAX), ..Stepped::default() })
    }
}

/// Gives `[n]` in its nth run, once let (where it grows, `n` times `n`).
struct Step(Arc<Stepped>, bool);

/// A run numbered in [`Stepped::made`] begins, waiting until it is let on: its number.
fn turn(s: &Stepped) -> u64 {
    let n = s.made.fetch_add(1, Ordering::SeqCst) + 1;
    let start = Instant::now();
    while s.let_.load(Ordering::SeqCst) < n {
        assert!(start.elapsed() < Duration::from_secs(30), "nothing let run {n} go on");
        std::thread::sleep(Duration::from_millis(1));
    }
    n
}

impl DynNode for Step {
    fn call(&mut self, _: usize, io: &mut Io) {
        let n = turn(&self.0);
        io.put(0, Steps(vec![n as u32; if self.1 { n as usize } else { 1 }]));
    }
}

/// Logs what it takes and gives how many steps it took so far; with something taken, works
/// `long` ms first, a millisecond at a time, stopping where `ask` and a newer value waits.
/// Where `held`, its runs are numbered in [`Stepped::made`] and let on as the source's are.
struct Take {
    s: Arc<Stepped>,
    long: u32,
    ask: bool,
    held: bool,
}

impl DynNode for Take {
    fn call(&mut self, _: usize, io: &mut Io) {
        if self.held {
            turn(&self.s);
        }
        let took = io.input::<Steps>(0).0.clone();
        if !took.is_empty() && self.long > 0 {
            let mut worked = 0;
            while worked < self.long && !(self.ask && io.newer_waits()) {
                std::thread::sleep(Duration::from_millis(1));
                worked += 1;
            }
            self.s.worked.lock().unwrap().push(worked);
        }
        let mut all = self.s.took.lock().unwrap();
        all.push(took);
        io.put(0, vec![all.concat().len() as u32]);
    }
}

/// The library with the planted `step` (sharing `s`), `free` (a step never held), `take` and
/// `show` (handing on its numbers), of [`Steps`] stating changes where `changes`.
fn stepping(s: &Arc<Stepped>, changes: bool) -> Library {
    stepping_by(s, changes.then_some(mr_core::end_to_end as mr_core::ChangesJoin))
}

/// [`stepping`], the changes joined by `join`.
fn stepping_by(s: &Arc<Stepped>, changes: Option<mr_core::ChangesJoin>) -> Library {
    let mut lib = library();
    let (s, free) = (s.clone(), Stepped::new());
    let step = move |s: Arc<Stepped>| {
        mr_core::component_maker(move || {
            let s = s.clone();
            let knob = KnobDecl { name: "grow", ..Default::default() };
            once(vec![], steps("out", changes), vec![knob], move |k| Box::new(Step(s.clone(), k.get("grow") != 0.0)))
        })
    };
    let show = mr_core::component_maker(|| {
        once(vec![numbers("in").asynchronous()], numbers("out"), vec![], |_| Box::new(Show))
    });
    let take = mr_core::component_maker({
        let s = s.clone();
        move || {
            let s = s.clone();
            let knob = |name| KnobDecl { name, ..Default::default() };
            let knobs = vec![knob("long"), knob("ask"), knob("held")];
            once(vec![steps("in", changes).asynchronous()], numbers("out"), knobs, move |k| {
                let (long, ask, held) = (k.get("long") as u32, k.get("ask") != 0.0, k.get("held") != 0.0);
                Box::new(Take { s: s.clone(), long, ask, held })
            })
        }
    });
    lib.components_mut().extend([("step", step(s)), ("free", step(free)), ("take", take), ("show", show)]);
    lib
}

/// Hands on its numbers.
struct Show;

impl DynNode for Show {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v = io.input::<Vec<u32>>(0).clone();
        io.put(0, v);
    }
}

/// `step` read by `take` over an asynchronous edge letting `waiting` wait, `take` working
/// `long` and asking where `ask`.
fn stepped(waiting: f64, long: i32, ask: bool) -> BuiltStructure {
    built(|s| {
        let t = s.node("take").named("t").knob("long", long).knob("ask", i32::from(ask));
        t.read("in", s.node("step").named("src").out("out")).asynchronous().knob("waiting", waiting);
        s.output(t.out("out")).named("out");
    })
}

#[test]
fn a_slower_reader_of_changes_takes_every_one_in_order_and_of_any_other_type_one() {
    for changes in [true, false] {
        let s = Stepped::new();
        let mut p = compile(&stepped(3.0, 0, false), &stepping(&s, changes)).unwrap().unwrap();
        // The first run takes nothing; the source then finishes as many as may wait, and stops.
        p.next_values().unwrap();
        runs_stop_at(&p, &s.made, || 3, "the source, three letting wait");
        p.next_values().unwrap();
        // Changes: all three in one run, which makes room for three more; else the oldest, room
        // for one.
        let more = if changes { 6 } else { 4 };
        runs_stop_at(&p, &s.made, || more, "the source, after a run");
        p.next_values().unwrap();
        let took = s.took.lock().unwrap().clone();
        let want: Vec<Vec<u32>> = match changes {
            true => vec![vec![], vec![1, 2, 3], vec![4, 5, 6]],
            false => vec![vec![], vec![1], vec![2]],
        };
        // Changes: every value made before the last run, in order, as a reader taking each as
        // the source makes it sums them.
        assert_eq!(took, want, "changes: {changes}");
        // A reader taking each as the source makes it sums alike: every value made, in order.
        if changes {
            in_order(&took.concat(), "a slower reader of changes");
        }
    }
}

#[test]
fn an_output_of_changes_another_part_makes_holds_no_change_twice() {
    for changes in [true, false] {
        let s = Stepped::new();
        s.let_.store(1, Ordering::SeqCst);
        // Two parts make the outputs: each a producer.
        let g = built(|b| {
            b.output(b.node("step").named("a").out("out")).named("a");
            b.output(b.node("free").named("b").out("out")).named("b");
        });
        let mut p = compile(&g, &stepping(&s, changes)).unwrap().unwrap();
        let mut a = || -> Vec<u32> {
            let out = p.next_values().unwrap();
            out.iter().find(|o| o.name == "a").expect("output a").words.to_vec()
        };
        let start = Instant::now();
        while a() != [1] {
            assert!(start.elapsed() < Duration::from_secs(30), "the first value never arrived");
        }
        // Nothing new (the second run waits): of changes none, else the last again.
        let again = a();
        s.let_.store(u64::MAX, Ordering::SeqCst);
        assert_eq!(again, if changes { vec![] } else { vec![1] }, "changes: {changes}");
    }
}

#[test]
fn long_work_asking_whether_a_newer_value_waits_stops_early_and_work_not_asking_finishes() {
    for ask in [true, false] {
        let s = Stepped::new();
        s.let_.store(1, Ordering::SeqCst);
        let mut p = compile(&stepped(1.0, 1000, ask), &stepping(&s, true)).unwrap().unwrap();
        p.next_values().unwrap();
        runs_stop_at(&p, &s.made, || 1, "the source");
        // The run taking the first value makes room for the second, which arrives as it works.
        s.let_.store(u64::MAX, Ordering::SeqCst);
        p.next_values().unwrap();
        let worked = s.worked.lock().unwrap().clone();
        assert_eq!(worked.len(), 1, "{worked:?}");
        match ask {
            true => assert!(worked[0] < 1000, "asking, it worked on to the end: {worked:?}"),
            false => assert_eq!(worked, [1000], "not asking, it finished"),
        }
    }
}

#[test]
fn a_run_joining_k_values_of_changes_joins_them_at_once_at_the_cost_of_their_sizes() {
    let s = Stepped::new();
    let mut g = stepped(4.0, 0, false);
    node_mut(&mut g, "src").knobs.push(("grow".into(), 1.0));
    let mut p = compile(&g, &stepping_by(&s, Some(counted_join))).unwrap().unwrap();
    p.next_values().unwrap();
    runs_stop_at(&p, &s.made, || 4, "the source");
    let before = (JOINS.load(Ordering::SeqCst), JOINED_WORDS.load(Ordering::SeqCst));
    p.next_values().unwrap();
    let after = (JOINS.load(Ordering::SeqCst), JOINED_WORDS.load(Ordering::SeqCst));
    // Values of 1, 2, 3 and 4 steps: one join of their 10 words (not 4 times the largest, 16).
    assert_eq!((after.0 - before.0, after.1 - before.1), (1, 10));
    assert_eq!(s.took.lock().unwrap()[1], [1, 2, 2, 3, 3, 3, 4, 4, 4, 4]);
}

#[test]
fn an_input_node_of_changes_set_several_times_between_a_producers_runs_gives_them_all_once() {
    for changes in [true, false] {
        let s = Stepped::new();
        s.let_.store(1, Ordering::SeqCst);
        let g = built(|b| {
            let t = b.node("take").named("t").knob("held", 1);
            t.read("in", b.input("Steps").named("k"));
            let f = b.node("show").named("f");
            f.read("in", t.out("out")).asynchronous();
            b.output(f.out("out")).named("f");
        });
        let mut p = compile(&g, &stepping(&s, changes)).unwrap().unwrap();
        // The producer's second run waits, what was set taken: three set meanwhile.
        frames_until(&mut p, |_| s.made.load(Ordering::SeqCst) >= 2, "the second run never began");
        let element = InputElement::of("Steps", &[]);
        for v in 1..=3 {
            p.set_input("k", &element, vec![v]).unwrap();
        }
        s.let_.store(u64::MAX, Ordering::SeqCst);
        frames_until(&mut p, |_| s.took.lock().unwrap().len() >= 4, "the fourth run never ended");
        let took = s.took.lock().unwrap().clone();
        // Changes: the third run takes all three, the fourth none; else the last, and again.
        let want: [Vec<u32>; 2] = if changes { [vec![1, 2, 3], vec![]] } else { [vec![3], vec![3]] };
        assert_eq!(took[2..4], want, "changes: {changes}");
    }
}

/// The same of a producer's part whose state begins again: the value given whole once the input
/// was named replaces those set that no run took, and those set after it join it.
#[test]
fn a_value_given_whole_replaces_the_changes_a_producer_has_not_taken() {
    let s = Stepped::new();
    s.let_.store(1, Ordering::SeqCst);
    let g = built(|b| {
        let t = b.node("take").named("t").knob("held", 1);
        t.read("in", b.input("Steps").named("k"));
        let f = b.node("show").named("f");
        f.read("in", t.out("out")).asynchronous();
        b.output(f.out("out")).named("f");
    });
    // Its node holding state, which a knob set begins again.
    let mut lib = stepping(&s, true);
    let mut take = lib.component("take").unwrap();
    take.functions[0].reads.push(Read::State);
    take.functions[0].writes.push(Write::State);
    lib.components_mut().iter_mut().find(|(n, _)| *n == "take").unwrap().1 = mr_core::component_maker(move || take.clone());
    let mut p = compile(&g, &lib).unwrap().unwrap();
    frames_until(&mut p, |_| s.took.lock().unwrap().len() == 1 && s.made.load(Ordering::SeqCst) >= 2, "the second run never began");
    let element = InputElement::of("Steps", &[]);
    let set = |p: &mut Program, v: &[u32]| p.set_input("k", &element, v.to_vec()).unwrap();
    set(&mut p, &[1]);
    // Between two runs: the second ends, a third may not begin.
    s.let_.store(2, Ordering::SeqCst);
    p.set_knob("t", "long", 1.0).unwrap();
    assert_eq!(p.restarted(), ["k"]);
    let taken = s.took.lock().unwrap().concat();
    set(&mut p, &[1, 2]);
    set(&mut p, &[3]);
    s.let_.store(u64::MAX, Ordering::SeqCst);
    frames_until(&mut p, |_| s.took.lock().unwrap().concat().ends_with(&[3]), "the last never arrived");
    let took = s.took.lock().unwrap().concat();
    // A run begun before the state did may have taken the first.
    assert!(took == [&taken[..], &[1, 2, 3]].concat() || took == [1, 1, 2, 3], "{took:?}");
}

/// A planted list of keys, each set to a number: two words an element.
struct Keyed(Vec<u32>);

/// How many times [`last_of_each`] was called, and the most words one call was given.
static KEY_JOINS: AtomicU64 = AtomicU64::new(0);
static KEY_JOIN_MOST: AtomicU64 = AtomicU64::new(0);

/// Each key's last number, where the key first appeared (as the world's geometry joins cells).
fn last_of_each(values: &[&[u32]], into: &mut Vec<u32>) {
    KEY_JOINS.fetch_add(1, Ordering::SeqCst);
    KEY_JOIN_MOST.fetch_max(values.iter().map(|v| v.len() as u64).sum(), Ordering::SeqCst);
    let mut at = std::collections::HashMap::new();
    for w in values.iter().flat_map(|v| v.as_chunks::<2>().0) {
        match at.get(&w[0]) {
            Some(&i) => into[i + 1] = w[1],
            None => {
                at.insert(w[0], into.len());
                into.extend_from_slice(w);
            }
        }
    }
}

#[test]
fn values_of_changes_piling_up_for_a_stalled_reader_stay_within_twice_their_join() {
    let keyed = |name| {
        let upload = |v: &mr_core::Value| v.downcast_ref::<Keyed>().expect("keyed").0.clone();
        let download = |w: &[u32], _: Option<mr_core::Value>, _: u32| -> mr_core::Value { Box::new(Keyed(w.to_vec())) };
        Port::of::<Keyed>(name).stored(Stored::new(2, upload, download)).changes(last_of_each)
    };
    let mut lib = library();
    lib.components_mut().extend([(
        "pass",
        mr_core::component_maker(move || {
            once(vec![keyed("in").asynchronous()], numbers("out"), vec![], |_| {
                struct Pass;
                impl DynNode for Pass {
                    fn call(&mut self, _: usize, io: &mut Io) {
                        let v = io.input::<Keyed>(0).0.clone();
                        io.put(0, v);
                    }
                }
                Box::new(Pass)
            })
        }),
    )]);
    let g = built(|s| {
        let r = s.node("pass").named("r");
        r.read("in", s.input("Keyed").named("k")).asynchronous();
        s.output(r.out("out")).named("out");
    });
    let mut p = compile(&g, &lib).unwrap().unwrap();
    // The reader does not run: 20000 values, each one of four keys, pile up behind the one
    // that may wait.
    let element = InputElement::of("Keyed", &[]);
    let (n, floor) = (20_000u32, mr_core::PILE_FLOOR as u64);
    for i in 0..n {
        p.set_input("k", &element, vec![i % 4, i]).unwrap();
    }
    assert!(p.replaced().is_empty(), "{:?}", p.replaced());
    // Joined each time the pile reaches twice the floor (the join holds 8 words): about
    // 40000 / 8192 times, never given more than the pile's bound; and as often where the program
    // keeps what was set for one made anew, as no run took it.
    let (joins, most) = (KEY_JOINS.load(Ordering::SeqCst), KEY_JOIN_MOST.load(Ordering::SeqCst));
    assert!(joins <= 2 * (u64::from(2 * n) / (2 * floor - 8) + 1), "{joins} joins");
    assert!(most <= 2 * floor + 2, "{most} words waited");
    // The run taking them sees each key's last number, as a reader taking every value would.
    let out = p.next_values().unwrap();
    assert_eq!(out[0].words.to_vec(), [0, n - 4, 1, n - 3, 2, n - 2, 3, n - 1]);
    assert!(KEY_JOIN_MOST.load(Ordering::SeqCst) <= 2 * floor + 2);
    assert_eq!(p.arrived().iter().map(|a| a.1).max(), Some(u64::from(n)), "every value counted as taken");
}
