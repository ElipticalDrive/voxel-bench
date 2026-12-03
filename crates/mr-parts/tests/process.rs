//! Renderers isolated by a process: a graph run in a worker process gives every frame and
//! knob answer as the same graph in a renderer on a thread; a worker dying in every way it
//! can (an abort, a segfault, an exit, killed from outside, a crash it contains, a program it
//! cannot make, a command that never connects) is shown as its failure, and stays so, while
//! the caller and the workers beside it go on, and the graph started anew runs. A failed
//! worker restarted (a process anew) gives the frames of a program compiled anew from the same
//! source with the knobs and inputs set since its start, those of a frame it died in too; a restart that
//! cannot compile shows why and may be tried again. The workers are this test binary run again
//! (`CHILD` says what to serve). Names no component: a crash is injected by wrapping a node's
//! component found from the graph.
use mr_parts::{Feeder, image::Image};
use std::{
    env, fs,
    path::PathBuf,
    process::{Command, Stdio},
};

use mr_core::{
    Builds, Component, DynNode, MakeComponent, Graph, InputElement, Invalid, Io, Isolated, Knob, Library, Options, Program, Renderer, Shot, Status,
    Unmade, Worker, worker,
};

const GRAPHS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs");
const SCREEN: [u32; 2] = [64, 48];
const FRAMES: usize = 3;
/// What a worker started by this test serves: `GRAPH` or `GRAPH CRASH`.
const CHILD: &str = "MR_PROCESS_CHILD";

fn graph(name: &str) -> Graph {
    Graph::parse(&fs::read_to_string(format!("{GRAPHS}/{name}")).unwrap()).unwrap()
}

/// `g` compiled, or `None` where its devices cannot be opened here.
fn compile(g: &Graph, lib: &Library, options: Options) -> Option<Result<Program, Vec<Invalid>>> {
    match Program::compile_with(g, lib, options) {
        Err(e) if e.iter().all(|e| e.reason.contains("cannot be opened")) => None,
        made => Some(made),
    }
}

/// A node crashing (as its crash says: `abort`, `segfault`, `exit`, `killed`, else a panic)
/// whenever one of its functions is called.
struct Crashing(String);

impl DynNode for Crashing {
    fn call(&mut self, _: usize, _: &mut Io) {
        undumpable();
        match self.0.as_str() {
            "abort" => std::process::abort(),
            // SAFETY: none; a segfault is what is wanted (an aligned, non-null address no
            // process maps, so no check catches it first).
            "segfault" => unsafe { std::ptr::without_provenance_mut::<u32>(16).write_volatile(1) },
            "exit" => std::process::exit(3),
            "killed" => killed(),
            _ => panic!("injected crash"),
        }
    }
}

/// Has this process killed from outside.
fn killed() {
    let _ = Command::new("kill")
        .args(["-KILL", &std::process::id().to_string()])
        .status();
    std::thread::sleep(std::time::Duration::from_secs(60));
}

/// Keeps the crashes injected from being dumped as cores (and from reaching crash reporters).
#[cfg(target_os = "linux")]
fn undumpable() {
    unsafe extern "C" {
        fn prctl(option: i32, ...) -> i32;
    }
    const PR_SET_DUMPABLE: i32 = 4;
    // SAFETY: prctl with PR_SET_DUMPABLE takes one integer argument.
    unsafe { prctl(PR_SET_DUMPABLE, 0u64) };
}

#[cfg(not(target_os = "linux"))]
fn undumpable() {}

/// Component `make`, its nodes crashing as `crash` says.
fn crashing(make: MakeComponent, crash: String) -> MakeComponent {
    mr_core::component_maker(move || {
        let crash = crash.clone();
        Component { new: mr_core::node_maker(move |_| Box::new(Crashing(crash.clone()))), ..make() }
    })
}

/// The program a worker serves: graph `name`, its first node crashing as `crash` says if given.
fn make(name: &str, crash: Option<&str>) -> Result<Program, Vec<Invalid>> {
    let (mut g, mut lib) = (graph(name), mr_parts::library());
    let Some(crash) = crash else {
        return compile(&g, &lib, Options::default()).unwrap();
    };
    if crash == "wait" {
        let waiting = Options {
            builds: Builds::Wait,
            ..Options::default()
        };
        return compile(&g, &lib, waiting).unwrap();
    }
    if crash == "invalid" {
        g.nodes[0].component = "no_such_component".into();
    } else {
        let make = lib.components.iter().find(|(n, _)| *n == g.nodes[0].component).unwrap().1.clone();
        lib.components.push(("crashing", crashing(make, crash.to_string())));
        g.nodes[0].component = "crashing".into();
    }
    let unfused = Options {
        fuse: false,
        ..Options::default()
    };
    compile(&g, &lib, unfused).unwrap()
}

/// Run as a worker when `CHILD` is set (otherwise does nothing).
#[test]
fn child() {
    let Ok(what) = env::var(CHILD) else { return };
    let mut words = what.split(' ');
    let (name, crash) = (words.next().unwrap().to_string(), words.next().map(str::to_string));
    if crash.as_deref() == Some("leave") {
        return;
    }
    if crash.as_deref() == Some("triggered") {
        worker::serve(triggered).unwrap();
    } else {
        worker::serve(move |_| make(&name, crash.as_deref())).unwrap();
    }
}

/// A worker serving `what` (see `CHILD`): this test binary run again.
fn start(what: &str) -> Worker {
    let mut command = Command::new(env::current_exe().unwrap());
    command
        .args(["--exact", "child", "--nocapture", "--test-threads=1"])
        .env(CHILD, what)
        .stdout(Stdio::null());
    Worker::start(what, command, "")
}

/// Knobs asked with every frame: one refused (no such node), so refusals cross too.
fn knobs() -> Vec<(String, String, f64)> {
    vec![("no_such_node".into(), "x".into(), 1.0)]
}

/// The graphs whose devices can be opened here, with their shots taken in a renderer on a
/// thread.
fn on_threads(names: &[&'static str]) -> Vec<(&'static str, Vec<Shot>)> {
    names
        .iter()
        .filter(|name| compile(&graph(name), &mr_parts::library(), Options::default()).is_some())
        .map(|&name| {
            let r = Renderer::start(name, move || make(name, None));
            let shots = (0..FRAMES).map(|_| r.shoot_with(knobs(), sized(), true).wait().unwrap()).collect();
            (name, shots)
        })
        .collect()
}

#[test]
fn a_worker_gives_what_a_thread_gives() {
    let expected = on_threads(&["spine.graph", "spine-all-gpu.graph", "faces-gpu.graph"]);
    let workers: Vec<Worker> = expected.iter().map(|(name, _)| start(name)).collect();
    // Every shot asked before any is waited for: the workers run side by side.
    let asked: Vec<Vec<_>> = workers
        .iter()
        .map(|w| (0..FRAMES).map(|_| w.shoot_with(knobs(), sized(), true)).collect())
        .collect();
    for ((name, expected), asked) in expected.iter().zip(asked) {
        for (i, (reply, expected)) in asked.into_iter().zip(expected).enumerate() {
            let shot = reply.wait().unwrap_or_else(|f| panic!("{name}: {f}"));
            assert!(shot.outputs.is_ok(), "{name}: {:?}", shot.outputs);
            assert!(!shot.refused.is_empty(), "{name}: the unknown knob was not refused");
            // Device waits are how the frame went, not what it gave (they may differ run to run).
            assert_eq!((&shot.outputs, &shot.refused), (&expected.outputs, &expected.refused), "{name}, shot {i}");
        }
    }
    println!("in workers, each shot as on a thread: {:?}", expected.iter().map(|e| e.0).collect::<Vec<_>>());
}

#[test]
fn a_dying_worker_leaves_the_rest_going_on() {
    let healthy_name = "spine.graph";
    let expected = &on_threads(&[healthy_name])[0].1;
    let healthy = start(healthy_name);
    let mut kinds = vec!["abort", "segfault", "exit"];
    if cfg!(unix) {
        kinds.push("killed");
    }
    let dying: Vec<(&str, Worker)> =
        kinds.iter().map(|&k| (k, start(&format!("{healthy_name} {k}")))).collect();
    let contained = start(&format!("{healthy_name} panic"));
    let invalid = start(&format!("{healthy_name} invalid"));
    let leaving = start(&format!("{healthy_name} leave"));
    let mut missing = Command::new(env::current_exe().unwrap().with_file_name("no-such-program"));
    missing.stdout(Stdio::null());
    let missing = Worker::start("missing", missing, "");

    let node = graph(healthy_name).nodes[0].id.clone();
    let mut failures = vec![];
    for (kind, w) in &dying {
        let f = w.shoot_with(vec![], sized(), true).wait().expect_err("a dead worker gave a shot");
        println!("{kind}: {f}");
        assert_eq!(f.at, "the worker process", "{kind}");
        assert!(f.reason.starts_with("ended ("), "{kind}: {f}");
        failures.push(f);
    }
    // A crash the worker contains is its program's failure, naming the node; the worker lives.
    let shot = contained.shoot_with(vec![], sized(), true).wait().unwrap();
    let in_node = shot.outputs.expect_err("a crash gave a frame");
    println!("contained: {in_node}");
    assert!(in_node.at.starts_with(&node) && in_node.reason.contains("injected crash"));
    let not_made = invalid.shoot(vec![], false).wait().expect_err("an invalid graph was made");
    println!("invalid: {not_made}");
    assert!(not_made.reason.contains("no_such_component"));
    let left = leaving.shoot(vec![], false).wait().expect_err("a worker that left answered");
    println!("left before connecting: {left}");
    assert!(left.reason.starts_with("ended before connecting"));
    let not_started = missing.shoot(vec![], false).wait().expect_err("a missing program answered");
    println!("missing: {not_started}");
    assert!(not_started.reason.starts_with("cannot be started"));

    // Each stays failed with the same failure; the healthy one gives every frame as on a thread.
    for expected in expected {
        let shot = healthy.shoot_with(knobs(), sized(), true);
        for ((_, w), f) in dying.iter().zip(&failures) {
            assert_eq!(w.shoot_with(vec![], sized(), true).wait(), Err(f.clone()));
        }
        let again = contained.shoot_with(vec![], sized(), true).wait().unwrap().outputs;
        assert_eq!(again, Err(in_node.clone()));
        assert_eq!(invalid.shoot(vec![], false).wait(), Err(not_made.clone()));
        assert_eq!(leaving.shoot(vec![], false).wait(), Err(left.clone()));
        assert_eq!(missing.shoot(vec![], false).wait(), Err(not_started.clone()));
        assert_eq!(shot.wait().unwrap().outputs, expected.outputs);
    }
    // Started anew, the graph runs.
    let anew = start(healthy_name);
    assert_eq!(anew.shoot_with(knobs(), sized(), true).wait().unwrap().outputs, expected[0].outputs);
}

/// The directory whose files make a `triggered` worker fail: `panic` and `kill` (its node
/// `prim` then crashes when called), `invalid` (its graph then does not compile).
const TRIGGERS: &str = "MR_PROCESS_TRIGGERS";

fn trigger(name: &str) -> bool {
    env::var_os(TRIGGERS).is_some_and(|dir| PathBuf::from(dir).join(name).exists())
}

/// A node passing every call through to its component's own, crashing when triggered.
struct Triggered(Box<dyn DynNode>);

impl DynNode for Triggered {
    fn call(&mut self, function: usize, io: &mut Io) {
        assert!(!trigger("panic"), "injected crash");
        if trigger("kill") {
            undumpable();
            if cfg!(unix) {
                killed();
            }
            std::process::exit(3);
        }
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

/// Component `make`, its nodes triggered.
fn triggered_component(make: MakeComponent) -> MakeComponent {
    mr_core::component_maker(move || {
        let c = make();
        let new = c.new.clone();
        Component { new: mr_core::node_maker(move |k| Box::new(Triggered(new(k)))), ..c }
    })
}

/// The graph `source` says, its node `prim` triggered, compiled unfused.
fn triggered(source: &str) -> Result<Program, Unmade> {
    let (mut g, mut lib) = (Graph::parse(source)?, mr_parts::library());
    let at = g.nodes.iter().position(|n| n.id == "prim").unwrap();
    let make = lib.components.iter().find(|(n, _)| *n == g.nodes[at].component).unwrap().1.clone();
    lib.components.push(("triggered", triggered_component(make)));
    g.nodes[at].component = if trigger("invalid") { "no_such_component" } else { "triggered" }.into();
    let unfused = Options {
        fuse: false,
        ..Options::default()
    };
    Ok(compile(&g, &lib, unfused).unwrap()?)
}

type Frames = Vec<Vec<mr_core::compile::Output>>;

/// The next [`FRAMES`] frames of a renderer.
fn frames(r: &dyn Isolated) -> Frames {
    (0..FRAMES)
        .map(|i| {
            let shot = r.shoot_with(vec![], sized(), true).wait().unwrap_or_else(|f| panic!("frame {i}: {f}"));
            shot.outputs.unwrap_or_else(|f| panic!("frame {i}: {f}"))
        })
        .collect()
}

#[test]
fn a_restarted_worker_starts_over_with_its_knobs() {
    // The spine and a tone curve: two nodes with knobs.
    let name = "spine-post.graph";
    if compile(&graph(name), &mr_parts::library(), Options::default()).is_none() {
        return;
    }
    let source = fs::read_to_string(format!("{GRAPHS}/{name}")).unwrap();
    let dir = env::temp_dir().join(format!("mr-restart-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let set = |file: &str, on: bool| {
        if on {
            fs::write(dir.join(file), "").unwrap();
        } else {
            fs::remove_file(dir.join(file)).unwrap();
        }
    };
    // The frames of a program compiled anew with `knobs` set.
    let fresh = |knobs: &[Knob]| -> Frames {
        let mut p = triggered(&source).unwrap();
        for (n, k, v) in knobs {
            p.set_knob(n, k, *v).unwrap();
        }
        (0..FRAMES).map(|_| outputs_at(&mut p, SCREEN).unwrap()).collect()
    };
    let first: Knob = ("prim".into(), "tmax".into(), 35.0);
    let second: Knob = ("post".into(), "white".into(), 1.0);
    let one = fresh(std::slice::from_ref(&first));
    let both = fresh(&[first.clone(), second.clone()]);
    assert_ne!(one[0], both[0], "the second knob does not show");

    let beside = start(name);
    let alone = frames(&beside);
    let mut command = Command::new(env::current_exe().unwrap());
    command
        .args(["--exact", "child", "--nocapture", "--test-threads=1"])
        .env(CHILD, format!("{name} triggered"))
        .env(TRIGGERS, &dir)
        .stdout(Stdio::null());
    let mut w = Worker::start("restarted", command, &source);
    w.shoot(vec![first], false).wait().unwrap();
    assert_eq!(frames(&w), one);

    // A crash the worker contains.
    set("panic", true);
    let failure = w.shoot_with(vec![], sized(), true).wait().unwrap().outputs.expect_err("a crash gave a frame");
    set("panic", false);
    assert_eq!(w.shoot_with(vec![], sized(), true).wait().unwrap().outputs, Err(failure));
    assert_eq!(w.restart().wait(), Ok(vec![]));
    assert_eq!(frames(&w), one, "after a contained crash");

    // The process killed in the frame of a shot setting a knob.
    set("kill", true);
    let failure = w.shoot_with(vec![second], sized(), true).wait().expect_err("a killed worker answered");
    set("kill", false);
    println!("killed: {failure}");
    assert_eq!(failure.at, "the worker process");
    assert_eq!(w.shoot_with(vec![], sized(), true).wait(), Err(failure));
    assert_eq!(frames(&beside), alone_next(name, 1));
    assert_eq!(w.restart().wait(), Ok(vec![]));
    assert_eq!(frames(&w), both, "after the process was killed");
    // Restarted without having failed: its state starts over.
    assert_eq!(w.restart().wait(), Ok(vec![]));
    assert_eq!(frames(&w), both, "restarted healthy");

    // A restart that cannot compile.
    set("invalid", true);
    for _ in 0..2 {
        let failure = w.restart().wait().expect_err("restarted what cannot be compiled");
        println!("restart: {failure}");
        assert!(failure.reason.contains("no_such_component"), "{failure}");
        assert_eq!(w.shoot_with(vec![], sized(), true).wait(), Err(failure));
    }
    set("invalid", false);
    assert_eq!(w.restart().wait(), Ok(vec![]));
    assert_eq!(frames(&w), both, "after a restart that could not compile");
    assert_eq!(frames(&beside), alone_next(name, 2));
    assert_eq!(alone, alone_next(name, 0));
    fs::remove_dir_all(&dir).unwrap();
}

/// The inputs set before a restart are in force after it (one refused is not kept).
#[test]
fn a_restarted_worker_has_its_inputs() {
    let name = "spine.graph";
    if compile(&graph(name), &mr_parts::library(), Options::default()).is_none() {
        return;
    }
    let mut w = start(name);
    let outputs = |w: &Worker| w.shoot(vec![], true).wait().unwrap().outputs.unwrap();
    let plain = outputs(&w);
    let mut asked = sized();
    asked.push(("view".into(), InputElement::of("View", &[]), vec![1]));
    assert_eq!(w.shoot_with(vec![], asked, false).wait().unwrap().refused.len(), 1);
    let set = outputs(&w);
    assert_ne!(set, plain, "the inputs do not show");
    for _ in 0..2 {
        assert_eq!(w.restart().wait(), Ok(vec![]));
        assert_eq!(outputs(&w), set);
    }
}

/// The frames graph `name` gives in its renderer after `before` lots of [`FRAMES`] frames.
fn alone_next(name: &str, before: usize) -> Frames {
    let mut p = make(name, None).unwrap();
    for _ in 0..before * FRAMES {
        outputs_at(&mut p, SCREEN).unwrap();
    }
    (0..FRAMES).map(|_| outputs_at(&mut p, SCREEN).unwrap()).collect()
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

/// A status with what differs run to run set aside: the seconds a build took and how it was
/// made (compiled, found in this process or in the cache), where it was made.
fn steady(mut s: Status) -> Status {
    for b in &mut s.builds {
        b.seconds = 0.0;
        b.how = b.how.as_ref().map(|_| String::new()).map_err(Clone::clone);
    }
    s
}

/// A renderer on a thread and a worker process serving `what` (see `CHILD`), each shot as asked
/// `FRAMES` times, and their statuses.
fn statuses(name: &'static str, what: &str, crash: Option<&'static str>) -> (Status, Status) {
    let thread = Renderer::start(name, move || make(name, crash));
    let worker = start(what);
    for _ in 0..FRAMES {
        let (a, b) = (thread.shoot_with(vec![], sized(), true), worker.shoot_with(vec![], sized(), true));
        assert_eq!(a.wait().map(|s| s.outputs.is_ok()), b.wait().map(|s| s.outputs.is_ok()), "{what}");
    }
    let (a, b) = (thread.status().wait().unwrap(), worker.status().wait().unwrap());
    (steady(a), steady(b))
}

#[test]
fn a_worker_reports_what_a_thread_reports() {
    let mut listed_builds = false;
    for name in ["spine.graph", "spine-all-gpu.graph", "faces-gpu.graph"] {
        if compile(&graph(name), &mr_parts::library(), Options::default()).is_none() {
            continue;
        }
        let (thread, worker) = statuses(name, &format!("{name} wait"), Some("wait"));
        assert_eq!(thread, worker, "{name}: the status of a worker is that of a thread");
        let g = graph(name);
        assert!(thread.made && thread.failure.is_none(), "{name}: {:?}", thread.failure);
        assert_eq!(thread.edges.len(), g.edges.len(), "{name}: every edge of the graph, named and shown");
        assert!(thread.edges.iter().all(|e| e.edge.contains("->")), "{name}: {:?}", thread.edges);
        assert!(!thread.ran.is_empty() && !thread.outputs.is_empty(), "{name}");
        listed_builds |= !thread.builds.is_empty();
        println!("{name}: {} edges, {} builds, {} functions run, equal in a thread and a worker", thread.edges.len(), thread.builds.len(), thread.ran.len());
    }
    assert!(listed_builds, "no graph listed a build");
}

#[test]
fn a_worker_reports_why_a_graph_does_not_compile_as_a_thread_does() {
    let name = "spine.graph";
    let (thread, worker) = statuses(name, &format!("{name} invalid"), Some("invalid"));
    assert_eq!(thread, worker);
    assert!(!thread.made);
    assert!(!thread.invalid.is_empty(), "the reasons are given with their places");
    assert!(thread.invalid.iter().all(|i| !i.at.is_empty() && !i.reason.is_empty()), "{:?}", thread.invalid);
    let failure = thread.failure.unwrap();
    assert!(failure.reason.contains("no_such_component"), "{failure}");
    println!("not compiled, the same reasons in a thread and a worker: {:?}", thread.invalid);
}

#[test]
fn a_worker_reports_the_failure_of_its_program_as_a_thread_does() {
    let name = "spine.graph";
    let (thread, worker) = statuses(name, &format!("{name} panic"), Some("panic"));
    assert_eq!(thread, worker);
    assert!(thread.made);
    let failure = thread.failure.as_ref().expect("the program failed");
    assert!(failure.reason.contains("injected crash"), "{failure}");
    assert!(!thread.edges.is_empty(), "the failed program still shows its edges");
    println!("failed, the same status in a thread and a worker: {failure}");
}
