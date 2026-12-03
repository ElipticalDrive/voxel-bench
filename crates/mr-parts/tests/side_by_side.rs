//! Renderers side by side, each isolated by a thread of its own: several graphs run at once,
//! every frame equal to the same graph run alone; one failing (a crash in a node, a crash in
//! the work handed to it, a graph that cannot be compiled, a crash while making it) is shown
//! as that renderer's failure, while the others go on. A failed renderer stays failed until
//! restarted: then its frames are those of a program compiled anew with the knobs set since
//! its start (and the inputs: a frame with none set anew is the same), whether a node, the work handed to it or setting a knob again crashed it or its
//! thread died; a restart that cannot compile shows why and may be tried again, a knob it
//! refuses is kept for the next, and a healthy renderer restarted starts over. Names no
//! component: a crash is injected by wrapping a node's component found from the graph.
use mr_parts::{Feeder, image::Image};
use std::collections::HashSet;
use std::fs;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::channel;

use mr_core::{Component, DynNode, MakeComponent, Graph, InputElement, Io, Isolated, Knob, Library, Options, Program, Renderer};

const GRAPHS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs");
const SCREEN: [u32; 2] = [64, 48];
const FRAMES: usize = 3;
const NAMES: [&str; 4] = ["spine.graph", "faces.graph", "spine-all-gpu.graph", "faces-gpu.graph"];

fn graph(name: &str) -> Graph {
    Graph::parse(&fs::read_to_string(format!("{GRAPHS}/{name}")).unwrap()).unwrap()
}

/// `g` compiled, or `None` where its devices cannot be opened here.
fn compile(g: &Graph, lib: &Library, options: Options) -> Option<Result<Program, String>> {
    match Program::compile_with(g, lib, options) {
        Err(e) if e.iter().all(|e| e.reason.contains("cannot be opened")) => None,
        made => Some(made.map_err(|e| format!("{e:?}"))),
    }
}

/// One frame's outputs.
type Frame = Vec<mr_core::compile::Output>;

/// The graphs whose devices can be opened, with their frames run alone, one after another.
fn alone() -> Vec<(&'static str, Vec<Frame>)> {
    NAMES
        .iter()
        .filter_map(|&name| {
            let mut p = compile(&graph(name), &mr_parts::library(), Options::default())?.unwrap();
            let frames = (0..FRAMES).map(|_| outputs_at(&mut p, SCREEN).unwrap()).collect();
            Some((name, frames))
        })
        .collect()
}

/// A renderer running graph `name` as compiled with the default options.
fn start(name: &'static str) -> Renderer {
    Renderer::start(name, move || {
        compile(&graph(name), &mr_parts::library(), Options::default()).unwrap()
    })
}

#[test]
fn renderers_run_side_by_side() {
    let alone = alone();
    let renderers: Vec<Renderer> = alone.iter().map(|(name, _)| start(name)).collect();
    // Every piece of work handed over before any answer is waited for.
    let threads: Vec<_> = renderers.iter().map(|r| r.ask(|_| std::thread::current().id())).collect();
    let frames: Vec<Vec<_>> = renderers
        .iter()
        .map(|r| (0..FRAMES).map(|_| r.ask(|p| outputs_at(p, SCREEN))).collect())
        .collect();
    let threads: HashSet<_> = threads.into_iter().map(|t| t.wait().unwrap()).collect();
    assert_eq!(threads.len(), renderers.len(), "a thread each");
    assert!(!threads.contains(&std::thread::current().id()));
    for ((name, expected), replies) in alone.iter().zip(frames) {
        for (i, (reply, expected)) in replies.into_iter().zip(expected).enumerate() {
            let got = reply.wait().unwrap().unwrap_or_else(|f| panic!("{name}: {f}"));
            assert_eq!(&got, expected, "{name}, frame {i}");
        }
    }
    println!("side by side, each frame as alone: {:?}", alone.iter().map(|a| a.0).collect::<Vec<_>>());
}

/// A node crashing whenever one of its functions is called.
struct Crashing;

impl DynNode for Crashing {
    fn call(&mut self, _: usize, _: &mut Io) {
        panic!("injected crash");
    }
}

/// Component `make`, its nodes crashing.
fn crashing(make: MakeComponent) -> MakeComponent {
    mr_core::component_maker(move || Component { new: mr_core::node_maker(|_| Box::new(Crashing)), ..make() })
}

#[test]
fn one_failing_leaves_the_others_going_on() {
    let alone = alone();
    let healthy: Vec<Renderer> = alone.iter().map(|(name, _)| start(name)).collect();

    // A crash in a node: the first node of the first graph.
    let mut g = graph(NAMES[0]);
    let mut lib = mr_parts::library();
    let make = lib.components.iter().find(|(n, _)| *n == g.nodes[0].component).unwrap().1.clone();
    lib.components.push(("crashing", crashing(make)));
    g.nodes[0].component = "crashing".into();
    let node = g.nodes[0].id.clone();
    let unfused = Options {
        fuse: false,
        ..Options::default()
    };
    let in_node = Renderer::start("crash in a node", move || compile(&g, &lib, unfused).unwrap());
    // A crash in the work handed to the renderer, outside its program.
    let in_work = start(NAMES[0]);
    // A graph that cannot be compiled, and a crash while making the program.
    let invalid = Renderer::start("invalid", || {
        let g = Graph::parse("node a = no_such_component\noutput image = a.image").map_err(|e| e.to_string())?;
        compile(&g, &mr_parts::library(), Options::default()).unwrap()
    });
    let making = Renderer::start("crash while making", || -> Result<Program, String> { panic!("injected crash") });

    let node_failed = in_node.ask(|p| outputs_at(p, SCREEN)).wait().unwrap().expect_err("a crash gave a frame");
    println!("crash in a node: {node_failed}");
    assert!(node_failed.at.starts_with(&node) && node_failed.reason.contains("injected crash"));
    let work_failed = in_work.ask(|_| panic!("injected crash")).wait().expect_err("a crash gave an answer");
    println!("crash in the work: {work_failed}");
    assert!(work_failed.at.contains("thread") && work_failed.reason.contains("injected crash"));
    let invalid_failed = invalid.ask(|_| ()).wait().expect_err("an invalid graph ran");
    println!("invalid graph: {invalid_failed}");
    assert!(invalid_failed.reason.contains("no_such_component"));
    let making_failed = making.ask(|_| ()).wait().expect_err("a crashed renderer ran");
    println!("crash while making: {making_failed}");
    assert!(making_failed.reason.contains("injected crash"));

    // The failed stay failed, with the same failure; the healthy give every frame as alone.
    for i in 0..FRAMES {
        let asked: Vec<_> = healthy.iter().map(|r| r.ask(|p| outputs_at(p, SCREEN))).collect();
        assert_eq!(in_node.ask(|p| outputs_at(p, SCREEN)).wait().unwrap(), Err(node_failed.clone()));
        assert_eq!(in_work.ask(|p| outputs_at(p, SCREEN)).wait().map(|_| ()), Err(work_failed.clone()));
        assert_eq!(invalid.ask(|_| ()).wait(), Err(invalid_failed.clone()));
        assert_eq!(making.ask(|_| ()).wait(), Err(making_failed.clone()));
        for ((name, expected), reply) in alone.iter().zip(asked) {
            let got = reply.wait().unwrap().unwrap_or_else(|f| panic!("{name}: {f}"));
            assert_eq!(got, expected[i], "{name}, frame {i}");
        }
    }
}

/// Set: the failing node panics when called.
static CALL_PANICS: AtomicBool = AtomicBool::new(false);
/// Set: the failing node panics when made with its `tmax` knob lowered (as a restart sets it).
static KNOB_PANICS: AtomicBool = AtomicBool::new(false);
/// What the next making of the restarted renderer's program meets ([`SOUND`] and on).
static MAKING: AtomicU8 = AtomicU8::new(SOUND);
const SOUND: u8 = 0;
const INVALID: u8 = 1;
const PANICS: u8 = 2;
/// The graph with its node `cam` renamed, so a knob of that node is refused.
const RENAMED: u8 = 3;

/// A node passing every call through to its component's own, panicking when told to.
struct Failing(Box<dyn DynNode>);

impl DynNode for Failing {
    fn call(&mut self, function: usize, io: &mut Io) {
        assert!(!CALL_PANICS.load(Ordering::SeqCst), "injected crash");
        self.0.call(function, io);
    }
    fn words_version(&self) -> u64 {
        self.0.words_version()
    }
    fn words(&self) -> Vec<Vec<u32>> {
        self.0.words()
    }
    fn grow(&mut self, read: &mut dyn FnMut(usize) -> Vec<u32>) -> Option<Vec<Vec<u32>>> {
        self.0.grow(read)
    }
    fn grow_reads(&self) -> Vec<usize> {
        self.0.grow_reads()
    }
    fn refusal_reads(&self) -> Vec<usize> {
        self.0.refusal_reads()
    }
    fn refused(&self, read: &mut dyn FnMut(usize) -> Vec<u32>) -> Option<String> {
        self.0.refused(read)
    }
    fn takes_words(&self) -> bool {
        self.0.takes_words()
    }
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        self.0.take_words(words);
    }
}

/// Component `make`, its nodes failing when told to.
fn failing(make: MakeComponent) -> MakeComponent {
    mr_core::component_maker(move || {
        let c = make();
        let new = c.new.clone();
        Component {
            new: mr_core::node_maker(move |k| {
                assert!(
                    !(KNOB_PANICS.load(Ordering::SeqCst) && k.get("tmax") < 100.0),
                    "injected crash in a knob change"
                );
                Failing(new(k)).boxed()
            }),
            ..c
        }
    })
}

impl Failing {
    fn boxed(self) -> Box<dyn DynNode> {
        Box::new(self)
    }
}

/// spine-post.graph (the spine and a tone curve, two nodes with knobs) with its node `prim`
/// failing when told to, compiled unfused as [`MAKING`]
/// says.
fn failing_spine() -> Result<Program, String> {
    let (mut g, mut lib) = (graph("spine-post.graph"), mr_parts::library());
    let at = g.nodes.iter().position(|n| n.id == "prim").unwrap();
    let make = lib.components.iter().find(|(n, _)| *n == g.nodes[at].component).unwrap().1.clone();
    lib.components.push(("failing", failing(make)));
    g.nodes[at].component = "failing".into();
    match MAKING.load(Ordering::SeqCst) {
        INVALID => g.nodes[at].component = "no_such_component".into(),
        PANICS => panic!("injected crash while making"),
        RENAMED => {
            for n in g.nodes.iter_mut().filter(|n| n.id == "post") {
                n.id = "curve".into();
            }
            for end in g.edges.iter_mut().flat_map(|e| [&mut e.from, &mut e.to]).filter(|end| end.node == "post") {
                end.node = "curve".into();
            }
            for (_, end) in g.outputs.iter_mut().filter(|(_, end)| end.node == "post") {
                end.node = "curve".into();
            }
        }
        _ => {}
    }
    let unfused = Options {
        fuse: false,
        ..Options::default()
    };
    compile(&g, &lib, unfused).unwrap()
}

/// The next [`FRAMES`] frames of a renderer.
fn frames(r: &Renderer) -> Vec<Frame> {
    (0..FRAMES)
        .map(|i| {
            let shot = r.shoot_with(vec![], sized(), true).wait().unwrap_or_else(|f| panic!("frame {i}: {f}"));
            shot.outputs.unwrap_or_else(|f| panic!("frame {i}: {f}"))
        })
        .collect()
}

/// A value whose drop crashes: given as an answer nobody waits for, it ends the thread.
struct Bomb;

impl Drop for Bomb {
    fn drop(&mut self) {
        panic!("injected crash ending the thread");
    }
}

#[test]
fn a_restart_compiles_anew_and_sets_the_knobs_again() {
    if compile(&graph("spine.graph"), &mr_parts::library(), Options::default()).is_none() {
        return;
    }
    let alone = alone();
    let healthy: Vec<Renderer> = alone.iter().map(|(name, _)| start(name)).collect();
    // The others give their next frame as alone, whatever happens to the one restarted.
    let others = |i: usize| {
        for ((name, expected), r) in alone.iter().zip(&healthy) {
            let got = r.ask(|p| outputs_at(p, SCREEN)).wait().unwrap().unwrap_or_else(|f| panic!("{name}: {f}"));
            assert_eq!(got, expected[i], "{name}, frame {i}");
        }
    };
    let knobs: Vec<Knob> = vec![("prim".into(), "tmax".into(), 35.0), ("post".into(), "white".into(), 1.0)];
    let (expected, plain) = {
        let mut p = failing_spine().unwrap();
        let plain: Vec<Frame> = (0..FRAMES).map(|_| outputs_at(&mut p, SCREEN).unwrap()).collect();
        let mut p = failing_spine().unwrap();
        for (n, k, v) in &knobs {
            p.set_knob(n, k, *v).unwrap();
        }
        let expected: Vec<Frame> = (0..FRAMES).map(|_| outputs_at(&mut p, SCREEN).unwrap()).collect();
        (expected, plain)
    };
    assert_ne!(expected[0], plain[0], "the knobs do not show");

    let mut r = Renderer::start("restarted", failing_spine);
    // One knob set by a shot (with one refused, which is not kept), one by work handed over.
    let shot = r
        .shoot(vec![knobs[0].clone(), ("no_such_node".into(), "x".into(), 1.0)], false)
        .wait()
        .unwrap();
    assert_eq!(shot.refused.len(), 1);
    r.ask(|p| p.set_knob("post", "white", 1.0)).wait().unwrap().unwrap();
    assert_eq!(frames(&r), expected);

    // A crash in a node: failed with the same failure until restarted.
    CALL_PANICS.store(true, Ordering::SeqCst);
    let failure = r.shoot_with(vec![], sized(), true).wait().unwrap().outputs.expect_err("a crash gave a frame");
    CALL_PANICS.store(false, Ordering::SeqCst);
    println!("crash in a node: {failure}");
    others(0);
    for frame in [true, false] {
        assert_eq!(r.shoot(vec![], frame).wait().unwrap().outputs, Err(failure.clone()));
    }
    assert_eq!(r.restart().wait(), Ok(vec![]));
    assert_eq!(frames(&r), expected, "after a crash in a node");
    // Restarted without having failed: its state starts over.
    assert_eq!(r.restart().wait(), Ok(vec![]));
    assert_eq!(frames(&r), expected, "restarted healthy");

    // A crash in the work handed to it.
    let failure = r.ask::<()>(|_| panic!("injected crash")).wait().expect_err("a crash gave an answer");
    assert_eq!(r.shoot_with(vec![], sized(), true).wait(), Err(failure));
    assert_eq!(r.restart().wait(), Ok(vec![]));
    assert_eq!(frames(&r), expected, "after a crash in the work");

    // The thread itself dying.
    let (go, wait) = channel::<()>();
    drop(r.ask(move |_| {
        wait.recv().unwrap();
        Bomb
    }));
    go.send(()).unwrap();
    let failure = r.shoot_with(vec![], sized(), true).wait().expect_err("a dead thread answered");
    println!("thread died: {failure}");
    assert_eq!(r.shoot_with(vec![], sized(), true).wait(), Err(failure));
    assert_eq!(r.restart().wait(), Ok(vec![]));
    assert_eq!(frames(&r), expected, "after the thread died");
    others(1);

    // Restarts that cannot compile, or crash while making or setting a knob: shown, kept,
    // and tried again.
    for (making, says) in [(INVALID, "no_such_component"), (PANICS, "injected crash while making")] {
        MAKING.store(making, Ordering::SeqCst);
        for _ in 0..2 {
            let failure = r.restart().wait().expect_err("restarted what cannot be made");
            println!("restart: {failure}");
            assert!(failure.reason.contains(says), "{failure}");
            assert_eq!(r.shoot_with(vec![], sized(), true).wait(), Err(failure));
        }
        MAKING.store(SOUND, Ordering::SeqCst);
        assert_eq!(r.restart().wait(), Ok(vec![]));
        assert_eq!(frames(&r), expected, "after a restart that could not be made");
    }
    KNOB_PANICS.store(true, Ordering::SeqCst);
    let failure = r.restart().wait().expect_err("a crashing knob was set again");
    KNOB_PANICS.store(false, Ordering::SeqCst);
    println!("restart: {failure}");
    assert!(failure.reason.contains("injected crash in a knob change"), "{failure}");
    assert_eq!(r.shoot_with(vec![], sized(), true).wait().unwrap().outputs, Err(failure));
    assert_eq!(r.restart().wait(), Ok(vec![]));
    assert_eq!(frames(&r), expected, "after a restart a knob crashed");

    // A knob refused at a restart is said, and set again by the next.
    MAKING.store(RENAMED, Ordering::SeqCst);
    let refused = r.restart().wait().unwrap();
    assert!(refused.len() == 1 && refused[0].contains("no node `post`"), "{refused:?}");
    r.shoot_with(vec![], sized(), true).wait().unwrap().outputs.unwrap();
    MAKING.store(SOUND, Ordering::SeqCst);
    assert_eq!(r.restart().wait(), Ok(vec![]));
    assert_eq!(frames(&r), expected, "after a refused knob");
    others(2);
}

/// The inputs set before a restart (whole, by field, and one refused, which is not kept) are in
/// force after it, the crash of a frame or none between.
#[test]
fn a_restart_sets_the_inputs_again() {
    let make = || compile(&graph("spine.graph"), &mr_parts::library(), Options::default()).unwrap();
    if compile(&graph("spine.graph"), &mr_parts::library(), Options::default()).is_none() {
        return;
    }
    let mut r = Renderer::start("inputs", make);
    let plain = r.shoot(vec![], true).wait().unwrap().outputs.unwrap();
    let shot = r.shoot_with(vec![], sized(), false).wait().unwrap();
    assert_eq!(shot.refused, Vec::<String>::new());
    r.ask(|p| p.set_input_field("view", "x", 3.0)).wait().unwrap().unwrap();
    let refused = r.shoot_with(vec![], vec![("view".into(), InputElement::of("View", &[]), vec![1])], false).wait().unwrap().refused;
    assert_eq!(refused.len(), 1);
    let set = r.shoot(vec![], true).wait().unwrap().outputs.unwrap();
    assert_ne!(set, plain, "the inputs do not show");
    for _ in 0..2 {
        assert_eq!(r.restart().wait(), Ok(vec![]));
        assert_eq!(r.shoot(vec![], true).wait().unwrap().outputs.unwrap(), set);
    }
    let _ = r.ask::<()>(|_| panic!("injected crash")).wait();
    assert_eq!(r.restart().wait(), Ok(vec![]));
    assert_eq!(r.shoot(vec![], true).wait().unwrap().outputs.unwrap(), set, "after a crash");
}

/// One frame of `p` at the frame size `s` (its size inputs set first): the outputs an observer
/// shows, as images.
#[allow(dead_code)]
fn frame(p: &mut Program, s: [u32; 2]) -> Result<Vec<(String, Image)>, mr_core::Failure> {
    // A failed program refuses inputs; its frame says why. The whole world each frame (as a
    // program compiled anew is given first).
    let _ = mr_parts::set_size(p, s);
    let _ = Feeder::of(p).feed(p);
    p.frame().map(|o| mr_parts::images(&o, Some(s)))
}

/// One frame of `p` at the frame size `s` (its size inputs set first): every output's words.
#[allow(dead_code)]
fn frame_stored(p: &mut Program, s: [u32; 2]) -> Result<Vec<(String, Vec<u32>, mr_core::Stored)>, mr_core::Failure> {
    // A failed program refuses inputs; its frame says why. The whole world each frame (as a
    // program compiled anew is given first).
    let _ = mr_parts::set_size(p, s);
    let _ = Feeder::of(p).feed(p);
    p.frame_stored()
}

/// The frame's size, given to each graph's camera data, and the whole world to its world input
/// (theirs alike: the spine's), as a program compiled anew is given first.
#[allow(dead_code)]
fn sized() -> Vec<mr_core::InputValue> {
    let g = graph("spine.graph");
    let inputs: Vec<(String, String)> = g.inputs.iter().map(|i| (i.name.clone(), i.ty.clone())).collect();
    let mut all = mr_parts::sized(&g, SCREEN).unwrap();
    all.extend(Feeder::new(&inputs).values());
    all
}

/// One frame of `p` at the frame size `s` (its size inputs set first): every output.
#[allow(dead_code)]
fn outputs_at(p: &mut Program, s: [u32; 2]) -> Result<Vec<mr_core::compile::Output>, mr_core::Failure> {
    // A failed program refuses inputs; its frame says why. The whole world each frame (as a
    // program compiled anew is given first).
    let _ = mr_parts::set_size(p, s);
    let _ = Feeder::of(p).feed(p);
    p.frame()
}

#[test]
fn a_renderer_reports_its_pipeline_and_why_it_has_none() {
    let name = "spine.graph";
    let Some(Ok(_)) = compile(&graph(name), &mr_parts::library(), Options::default()) else { return };
    let r = Renderer::start(name, move || {
        let waiting = Options {
            builds: mr_core::Builds::Wait,
            ..Options::default()
        };
        Program::compile_with(&graph(name), &mr_parts::library(), waiting)
    });
    r.shoot_with(vec![], sized(), true).wait().unwrap();
    let status = r.status().wait().unwrap();
    assert!(status.made && status.failure.is_none() && status.invalid.is_empty());
    assert_eq!(status.edges.len(), graph(name).edges.len(), "every edge, shown");
    assert!(!status.ran.is_empty() && !status.outputs.is_empty());
    println!("{name}: {:?}", status.edges.iter().map(|e| (&e.edge, &e.how)).collect::<Vec<_>>());

    // A graph that cannot be compiled: the reasons, each with its place, and the failure text.
    let mut g = graph(name);
    g.nodes[0].component = "no_such_component".into();
    let reasons = Program::compile(&g, &mr_parts::library()).err().expect("invalid");
    let bad = Renderer::start("invalid", move || Program::compile(&g, &mr_parts::library()));
    let status = bad.status().wait().unwrap();
    assert!(!status.made);
    assert_eq!(status.invalid, reasons);
    assert!(status.invalid.iter().all(|i| !i.at.is_empty()));
    let failure = status.failure.expect("the failure of the renderer");
    assert_eq!(failure.at, "making the program");
    assert!(failure.reason.contains("no_such_component"), "{failure}");
    // A program made from a text error has the text only.
    let text = Renderer::start("text", || Err::<Program, _>("no way".to_string()));
    let status = text.status().wait().unwrap();
    assert!(status.invalid.is_empty() && status.failure.unwrap().reason == "no way");
}

#[test]
fn a_renderer_failed_by_its_work_reports_the_failure() {
    let r = Renderer::start("crashed", || compile(&graph("spine.graph"), &mr_parts::library(), Options::default()).unwrap());
    let failure = r.ask(|_| -> () { panic!("injected crash") }).wait().unwrap_err();
    let status = r.status().wait().unwrap();
    assert!(!status.made);
    assert_eq!(status.failure, Some(failure));
}
