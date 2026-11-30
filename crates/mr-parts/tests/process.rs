//! Renderers isolated by a process: a graph run in a worker process gives every frame and
//! knob answer as the same graph in a renderer on a thread; a worker dying in every way it
//! can (an abort, a segfault, an exit, killed from outside, a crash it contains, a program it
//! cannot make, a command that never connects) is shown as its failure, and stays so, while
//! the caller and the workers beside it go on, and the graph started anew runs. The workers
//! are this test binary run again (`CHILD` says what to serve). Names no component: the crash
//! is injected by wrapping a node's component found from the graph.
use std::{
    env, fs,
    process::{Command, Stdio},
    sync::OnceLock,
};

use mr_core::{
    Component, DynNode, Graph, Io, Isolated, Library, Options, Program, Renderer, Screen, Shot, Worker,
    worker,
};

const GRAPHS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs");
const SCREEN: Screen = Screen { w: 64, h: 48 };
const FRAMES: usize = 3;
/// What a worker started by this test serves: `GRAPH` or `GRAPH CRASH`.
const CHILD: &str = "MR_PROCESS_CHILD";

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

/// How the node a crash is injected into crashes, and its component.
static CRASH: OnceLock<(String, fn() -> Component)> = OnceLock::new();

/// A node crashing (as `CRASH` says) whenever one of its functions is called.
struct Crashing;

impl DynNode for Crashing {
    fn call(&mut self, _: usize, _: &mut Io) {
        undumpable();
        match CRASH.get().unwrap().0.as_str() {
            "abort" => std::process::abort(),
            // SAFETY: none; a segfault is what is wanted (an aligned, non-null address no
            // process maps, so no check catches it first).
            "segfault" => unsafe { std::ptr::without_provenance_mut::<u32>(16).write_volatile(1) },
            "exit" => std::process::exit(3),
            "killed" => {
                let _ = Command::new("kill")
                    .args(["-KILL", &std::process::id().to_string()])
                    .status();
                std::thread::sleep(std::time::Duration::from_secs(60));
            }
            _ => panic!("injected crash"),
        }
    }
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

fn crashing() -> Component {
    Component {
        new: |_| Box::new(Crashing),
        ..CRASH.get().unwrap().1()
    }
}

/// The program a worker serves: graph `name`, its first node crashing as `crash` says if given.
fn make(name: &str, crash: Option<&str>) -> Result<Program, String> {
    let (mut g, mut lib) = (graph(name), mr_parts::library());
    let Some(crash) = crash else {
        return compile(&g, &lib, Options::default()).unwrap();
    };
    if crash == "invalid" {
        g.nodes[0].component = "no_such_component".into();
    } else {
        let make = lib.components.iter().find(|(n, _)| *n == g.nodes[0].component).unwrap().1;
        CRASH.set((crash.to_string(), make)).unwrap();
        lib.components.push(("crashing", crashing));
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
    worker::serve(move || make(&name, crash.as_deref())).unwrap();
}

/// A worker serving `what` (see `CHILD`): this test binary run again.
fn start(what: &str) -> Worker {
    let mut command = Command::new(env::current_exe().unwrap());
    command
        .args(["--exact", "child", "--nocapture", "--test-threads=1"])
        .env(CHILD, what)
        .stdout(Stdio::null());
    Worker::start(what, command)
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
            let shots = (0..FRAMES).map(|_| r.shoot(knobs(), Some(SCREEN)).wait().unwrap()).collect();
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
        .map(|w| (0..FRAMES).map(|_| w.shoot(knobs(), Some(SCREEN))).collect())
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
    let missing = Worker::start("missing", missing);

    let node = graph(healthy_name).nodes[0].id.clone();
    let mut failures = vec![];
    for (kind, w) in &dying {
        let f = w.shoot(vec![], Some(SCREEN)).wait().expect_err("a dead worker gave a shot");
        println!("{kind}: {f}");
        assert_eq!(f.at, "the worker process", "{kind}");
        assert!(f.reason.starts_with("ended ("), "{kind}: {f}");
        failures.push(f);
    }
    // A crash the worker contains is its program's failure, naming the node; the worker lives.
    let shot = contained.shoot(vec![], Some(SCREEN)).wait().unwrap();
    let in_node = shot.outputs.expect_err("a crash gave a frame");
    println!("contained: {in_node}");
    assert!(in_node.at.starts_with(&node) && in_node.reason.contains("injected crash"));
    let not_made = invalid.shoot(vec![], None).wait().expect_err("an invalid graph was made");
    println!("invalid: {not_made}");
    assert!(not_made.reason.contains("no_such_component"));
    let left = leaving.shoot(vec![], None).wait().expect_err("a worker that left answered");
    println!("left before connecting: {left}");
    assert!(left.reason.starts_with("ended before connecting"));
    let not_started = missing.shoot(vec![], None).wait().expect_err("a missing program answered");
    println!("missing: {not_started}");
    assert!(not_started.reason.starts_with("cannot be started"));

    // Each stays failed with the same failure; the healthy one gives every frame as on a thread.
    for expected in expected {
        let shot = healthy.shoot(knobs(), Some(SCREEN));
        for ((_, w), f) in dying.iter().zip(&failures) {
            assert_eq!(w.shoot(vec![], Some(SCREEN)).wait(), Err(f.clone()));
        }
        let again = contained.shoot(vec![], Some(SCREEN)).wait().unwrap().outputs;
        assert_eq!(again, Err(in_node.clone()));
        assert_eq!(invalid.shoot(vec![], None).wait(), Err(not_made.clone()));
        assert_eq!(leaving.shoot(vec![], None).wait(), Err(left.clone()));
        assert_eq!(missing.shoot(vec![], None).wait(), Err(not_started.clone()));
        assert_eq!(shot.wait().unwrap().outputs, expected.outputs);
    }
    // Started anew, the graph runs.
    let anew = start(healthy_name);
    assert_eq!(anew.shoot(knobs(), Some(SCREEN)).wait().unwrap().outputs, expected[0].outputs);
}
