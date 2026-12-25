//! Renderers isolated by a process: a structure run in a worker process gives every frame and
//! knob answer as the same structure in a renderer on a thread; a worker dying in every way it
//! can (an abort, a segfault, an exit, killed from outside, a crash it contains, a program it
//! cannot make, a command that never connects) is shown as its failure, and stays so, while
//! the caller and the workers beside it go on, and the structure started anew runs. A failed
//! worker restarted (a process anew) gives the frames of a program compiled anew from the same
//! source with the knobs and inputs set since its start, those of a frame it died in too; a restart that
//! cannot compile shows why and may be tried again. A worker that never answers is restarted and
//! dropped like any other. The workers are this test binary run again
//! (`CHILD` says what to serve). Names no component: a crash is injected by wrapping a node's
//! component found from the structure.
use mr_parts::planted::{Through, within};
use mr_testing::{compiled, opened, structure, outputs_at, sized};
use std::{
    env, fs,
    path::PathBuf,
    process::{Command, Stdio},
    time::Duration,
};

use mr_core::{
    Builds, Component, DynNode, MakeComponent, InputElement, Invalid, Io, Isolated, Knob, Options, Program, Renderer, Shot, Status,
    Unmade, Worker, compile::Format, worker,
};

const SCREEN: [u32; 2] = [64, 48];
/// The spine shaded through a medium: primary rays (`prim`) and shading, two nodes with knobs.
const MEDIUM: &str = "spine-sunlit-medium";
/// The spine, every node on the GPU.
const ON_GPU: &str = "spine cam.place=gpu store.place=gpu walk.place=gpu prim.place=gpu shade.place=gpu";
const FRAMES: usize = 3;
/// What a worker started by this test serves: `RENDERER` or `RENDERER CRASH`.
const CHILD: &str = "MR_PROCESS_CHILD";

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

/// The program a worker serves: structure `name`, its first node crashing as `crash` says if given.
fn make(name: &str, crash: Option<&str>) -> Result<Program, Vec<Invalid>> {
    let (mut g, mut lib) = (structure(name), mr_parts::library());
    let Some(crash) = crash else {
        return compiled(&g, &lib, Options::default()).unwrap();
    };
    if crash == "wait" {
        let waiting = Options {
            builds: Builds::Wait,
            ..Options::default()
        };
        return compiled(&g, &lib, waiting).unwrap();
    }
    if crash == "invalid" {
        g.nodes[0].component = "no_such_component".into();
    } else {
        let make = lib.listed(&g.nodes[0].component).unwrap().1.clone();
        lib.components_mut().push(("crashing", crashing(make, crash.to_string())));
        g.nodes[0].component = "crashing".into();
    }
    let unfused = Options {
        fuse: false,
        ..Options::default()
    };
    compiled(&g, &lib, unfused).unwrap()
}

/// Run as a worker when `CHILD` is set (otherwise does nothing).
#[test]
fn child() {
    let Ok(what) = env::var(CHILD) else { return };
    // The program with its settings, then what is to happen, a word that is no setting.
    let last = what.rsplit_once(' ').filter(|(_, last)| !last.contains('='));
    let (name, crash) = last.map_or((what.clone(), None), |(name, crash)| (name.to_string(), Some(crash.to_string())));
    if crash.as_deref() == Some("leave") {
        return;
    }
    if crash.as_deref() == Some("triggered") {
        worker::serve(triggered).unwrap();
    } else {
        let given = |_: &str, g: &mr_core::BuiltStructure| {
            let waiting = Options { builds: Builds::Wait, ..Options::default() };
            compiled(g, &mr_parts::library(), waiting).unwrap()
        };
        worker::serve_given(move |_| make(&name, crash.as_deref()), given).unwrap();
    }
}

/// A worker serving `what` (see `CHILD`): this test binary run again.
fn start(what: &str) -> Worker {
    let mut command = Command::new(env::current_exe().unwrap());
    command
        .args(["--exact", mr_testing::test_name(module_path!(), "child").as_str(), "--nocapture", "--test-threads=1"])
        .env(CHILD, what)
        .stdout(Stdio::null());
    Worker::start(what, command, "")
}

/// Knobs asked with every frame: one refused (no such node), so refusals cross too.
fn knobs() -> Vec<(String, String, f64)> {
    vec![("no_such_node".into(), "x".into(), 1.0)]
}

/// The structures whose devices can be opened here, with their shots taken in a renderer on a
/// thread.
fn on_threads(names: &[&'static str]) -> Vec<(&'static str, Vec<Shot>)> {
    names
        .iter()
        .filter(|name| compiled(&structure(name), &mr_parts::library(), Options::default()).is_some())
        .map(|&name| {
            let r = Renderer::start(name, move || make(name, None));
            let shots = (0..FRAMES).map(|_| r.shoot_with(knobs(), sized(&structure("spine"), SCREEN), true).wait().unwrap()).collect();
            (name, shots)
        })
        .collect()
}

#[test]
fn a_worker_gives_what_a_thread_gives() {
    let expected = on_threads(&["spine", "spine cam.place=gpu store.place=gpu walk.place=gpu prim.place=gpu shade.place=gpu", "faces raster.place=gpu shade.place=gpu"]);
    let workers: Vec<Worker> = expected.iter().map(|(name, _)| start(name)).collect();
    // Every shot asked before any is waited for: the workers run side by side.
    let asked: Vec<Vec<_>> = workers
        .iter()
        .map(|w| (0..FRAMES).map(|_| w.shoot_with(knobs(), sized(&structure("spine"), SCREEN), true)).collect())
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

/// An output asked for in a format it cannot be given in comes as its words, the reason with it,
/// from a thread and a worker alike, and so again after a restart; asked for as words, with none.
#[test]
fn an_output_not_given_as_asked_comes_as_words_with_the_reason() {
    let name = "spine";
    let mut renderers: [Box<dyn Isolated>; 2] = [Box::new(Renderer::start(name, move || make(name, None))), Box::new(start(name))];
    let shown = |r: &dyn Isolated| {
        let shot = r.shoot_with(vec![], sized(&structure("spine"), SCREEN), true).wait().unwrap();
        let [o] = &shot.outputs.unwrap()[..] else { panic!("one output") };
        o.clone()
    };
    let output = shown(&*renderers[0]).name;
    for (r, here) in renderers.iter_mut().zip(["on the host", "another process"]) {
        for (format, why) in [(Format::Shared, "on the host"), (Format::Here, here)] {
            r.give_as(vec![(output.clone(), format), ("none".into(), format)]).wait().unwrap();
            for restarted in [false, true] {
                if restarted {
                    r.restart().wait().unwrap();
                }
                let o = shown(&**r);
                assert!(!o.words.is_empty() && o.shared.is_none() && o.lives.is_none(), "{format:?}: its words");
                assert!(o.instead.as_ref().is_some_and(|i| i.contains(why)), "{format:?}, restarted {restarted}: {:?}", o.instead);
            }
        }
        r.give_as(vec![]).wait().unwrap();
        assert_eq!(shown(&**r).instead, None, "asked for as words");
    }
}

/// A worker's output on a device, asked for shared, comes with no words: opened here it holds the
/// words a thread gives, stays so while held over the frames after (each in other memory, that let
/// go taken again), and after the worker is killed; what was not opened by then is refused.
#[test]
fn a_workers_output_is_opened_here_and_stays_while_held() {
    if compiled(&structure(ON_GPU), &mr_parts::library(), Options::default()).is_none() {
        return eprintln!("SKIPPED: no device opens");
    }
    let (thread, worker) = (Renderer::start(ON_GPU, move || make(ON_GPU, None)), start(ON_GPU));
    let shown = |r: &dyn Isolated, frame: usize| {
        let view = structure(&format!("spine view.shift=-0.{}", frame + 1));
        let shot = r.shoot_with(vec![], sized(&view, SCREEN), true).wait().unwrap();
        let [o] = &shot.outputs.unwrap()[..] else { panic!("one output") };
        o.clone()
    };
    let expected: Vec<_> = (0..6).map(|k| shown(&thread, k)).collect();
    assert!(expected.windows(2).all(|w| w[0].words != w[1].words), "each frame is another");
    worker.give_as(vec![(expected[0].name.clone(), Format::Shared)]).wait().unwrap();
    let shared = |frame: usize| {
        let o = shown(&worker, frame);
        if let Some(why) = &o.instead {
            assert_eq!(o.words, expected[frame].words, "refused, it comes as words");
            eprintln!("SKIPPED: not shared here: {why}");
            return None;
        }
        assert!(o.words.is_empty(), "frame {frame}: no words");
        Some(o.shared.expect("shared, or why not"))
    };
    let Some(first) = shared(0) else { return };
    let mut memory = vec![first.id];
    let held = opened(&first).unwrap();
    drop(first);
    assert_eq!(held.words(), expected[0].words[..], "the first frame");
    let mut last = None;
    for (frame, expected) in expected.iter().enumerate().skip(1) {
        let given = shared(frame).unwrap();
        assert_eq!(opened(&given).unwrap().words(), expected.words[..], "frame {frame}");
        memory.push(given.id);
        last = Some(given);
    }
    assert_eq!(held.words(), expected[0].words[..], "held over the frames after");
    assert!(memory[1..].iter().all(|m| *m != memory[0]), "never written while held: {memory:?}");
    memory.sort_unstable();
    memory.dedup();
    assert!(memory.len() <= 3, "what was let go is taken again: {memory:?}");
    drop(worker);
    assert_eq!(held.words(), expected[0].words[..], "after the worker is killed");
    let why = opened(&last.unwrap()).err().expect("its maker is gone");
    println!("not opened before its maker ended: {why}");
}

/// An output asked for shared goes on being given so after the program took another structure,
/// from a worker as from a thread, and one that structure alone has, asked for, is given so too;
/// what was given before, still held, keeps its value in memory of its own.
#[test]
fn shared_outputs_are_given_on_after_another_structure_is_taken() {
    if compiled(&structure(ON_GPU), &mr_parts::library(), Options::default()).is_none() {
        return eprintln!("SKIPPED: no device opens");
    }
    let shown = structure(ON_GPU).outputs[0].0.clone();
    let mut other = structure(&format!("{ON_GPU} prim.tmax=4"));
    mr_testing::show(&mut other, "hits", "prim.hits");
    let on_thread = || -> Box<dyn Isolated> { Box::new(Renderer::start(ON_GPU, || make(ON_GPU, Some("wait")))) };
    let shot = |r: &dyn Isolated| r.shoot_with(vec![], sized(&structure("spine"), SCREEN), true).wait().unwrap();
    // The words of each frame: the structure's, and two of the one taken, which shows two.
    let words = on_thread();
    let before = shot(&*words).outputs.unwrap();
    words.take_structure(&other).wait().unwrap().unwrap();
    let after = shot(&*words).outputs.unwrap();
    assert_eq!((before.len(), after.len()), (1, 2));
    assert_ne!(before[0].words, after[0].words, "the structure taken shows another picture");
    let worker: Box<dyn Isolated> = Box::new(start(&format!("{ON_GPU} wait")));
    for (who, r) in [("a thread", on_thread()), ("a worker", worker)] {
        r.give_as(vec![(shown.clone(), Format::Shared)]).wait().unwrap();
        let first = shot(&*r).outputs.unwrap().remove(0);
        if let Some(why) = first.instead {
            return eprintln!("SKIPPED: not shared here: {why}");
        }
        let held = first.shared.expect("shared, or why not");
        r.take_structure(&other).wait().unwrap().unwrap();
        let taken = shot(&*r);
        assert_eq!(taken.took, Some(Ok(())), "{who}");
        let mut given = taken.outputs.unwrap();
        assert!(!given[1].words.is_empty(), "{who}: the one not asked for shared, as words");
        r.give_as(vec![(shown.clone(), Format::Shared), ("hits".into(), Format::Shared)]).wait().unwrap();
        given.extend(shot(&*r).outputs.unwrap());
        for (o, expected) in given.iter().zip(after.iter().chain(&after)) {
            assert_eq!((&o.name, &o.instead), (&expected.name, &None), "{who}");
            let Some(shared) = &o.shared else {
                assert_eq!(o.words, expected.words, "{who}: {}", o.name);
                continue;
            };
            assert!(o.words.is_empty() && shared.id != held.id, "{who}: {}, in other memory than what is held", o.name);
            assert_eq!(opened(shared).unwrap().words(), expected.words[..], "{who}: {}", o.name);
        }
        assert_eq!(given.iter().filter(|o| o.shared.is_some()).count(), 3, "{who}");
        assert_eq!(opened(&held).unwrap().words(), before[0].words[..], "{who}: held since before");
    }
}

#[test]
fn a_dying_worker_leaves_the_rest_going_on() {
    let healthy_name = "spine";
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

    let node = structure(healthy_name).nodes[0].id.clone();
    let mut failures = vec![];
    for (kind, w) in &dying {
        let f = w.shoot_with(vec![], sized(&structure("spine"), SCREEN), true).wait().expect_err("a dead worker gave a shot");
        println!("{kind}: {f}");
        assert_eq!(f.at, "the worker process", "{kind}");
        assert!(f.reason.starts_with("ended ("), "{kind}: {f}");
        failures.push(f);
    }
    // A crash the worker contains is its program's failure, naming the node; the worker lives.
    let shot = contained.shoot_with(vec![], sized(&structure("spine"), SCREEN), true).wait().unwrap();
    let in_node = shot.outputs.expect_err("a crash gave a frame");
    println!("contained: {in_node}");
    assert!(in_node.at.starts_with(&node) && in_node.reason.contains("injected crash"));
    let not_made = invalid.shoot(vec![], false).wait().expect_err("an invalid structure was made");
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
        let shot = healthy.shoot_with(knobs(), sized(&structure("spine"), SCREEN), true);
        for ((_, w), f) in dying.iter().zip(&failures) {
            assert_eq!(w.shoot_with(vec![], sized(&structure("spine"), SCREEN), true).wait(), Err(f.clone()));
        }
        let again = contained.shoot_with(vec![], sized(&structure("spine"), SCREEN), true).wait().unwrap().outputs;
        assert_eq!(again, Err(in_node.clone()));
        assert_eq!(invalid.shoot(vec![], false).wait(), Err(not_made.clone()));
        assert_eq!(leaving.shoot(vec![], false).wait(), Err(left.clone()));
        assert_eq!(missing.shoot(vec![], false).wait(), Err(not_started.clone()));
        assert_eq!(shot.wait().unwrap().outputs, expected.outputs);
    }
    // Started anew, the structure runs.
    let anew = start(healthy_name);
    assert_eq!(anew.shoot_with(knobs(), sized(&structure("spine"), SCREEN), true).wait().unwrap().outputs, expected[0].outputs);
}

/// The directory whose files make a `triggered` worker fail: `panic` and `kill` (its node
/// `prim` then crashes when called), `hang` (it then never returns, having made `hanging`),
/// `invalid` (its structure then does not compile).
const TRIGGERS: &str = "MR_PROCESS_TRIGGERS";

fn trigger(name: &str) -> bool {
    env::var_os(TRIGGERS).is_some_and(|dir| PathBuf::from(dir).join(name).exists())
}

/// Crashes when triggered: called before each call of the node `prim` of a `triggered` worker.
fn crash_if_triggered(_: usize) {
    assert!(!trigger("panic"), "injected crash");
    if trigger("hang") {
        // Never returns, as far as the test waits; ended at last, so a failing test leaves nothing.
        fs::write(PathBuf::from(env::var_os(TRIGGERS).unwrap()).join("hanging"), "").unwrap();
        std::thread::sleep(Duration::from_secs(600));
        std::process::exit(4);
    }
    if trigger("kill") {
        undumpable();
        if cfg!(unix) {
            killed();
        }
        std::process::exit(3);
    }
}

/// Component `make`, its nodes triggered.
fn triggered_component(make: MakeComponent) -> MakeComponent {
    mr_core::component_maker(move || {
        let c = make();
        let new = c.new.clone();
        Component { new: mr_core::node_maker(move |k| Box::new(Through(new(k), crash_if_triggered))), ..c }
    })
}

/// The structure of the renderer named `name`, its node `prim` triggered, compiled unfused.
fn triggered(name: &str) -> Result<Program, Unmade> {
    let (mut g, mut lib) = (structure(name), mr_parts::library());
    let rays = mr_testing::rays(&g).id.clone();
    let at = g.nodes.iter().position(|n| n.id == rays).unwrap();
    let make = lib.listed(&g.nodes[at].component).unwrap().1.clone();
    lib.components_mut().push(("triggered", triggered_component(make)));
    g.nodes[at].component = if trigger("invalid") { "no_such_component" } else { "triggered" }.into();
    let unfused = Options {
        fuse: false,
        ..Options::default()
    };
    Ok(compiled(&g, &lib, unfused).unwrap()?)
}

type Frames = Vec<Vec<mr_core::compile::Output>>;

/// The next [`FRAMES`] frames of a renderer.
fn frames(r: &dyn Isolated) -> Frames {
    (0..FRAMES)
        .map(|i| {
            let shot = r.shoot_with(vec![], sized(&structure(MEDIUM), SCREEN), true).wait().unwrap_or_else(|f| panic!("frame {i}: {f}"));
            shot.outputs.unwrap_or_else(|f| panic!("frame {i}: {f}"))
        })
        .collect()
}

#[test]
fn a_restarted_worker_starts_over_with_its_knobs() {
    // The spine shaded through a medium: primary rays and shading, two nodes with knobs.
    let name = MEDIUM;
    if compiled(&structure(name), &mr_parts::library(), Options::default()).is_none() {
        return;
    }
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
        let mut p = triggered(name).unwrap();
        for (n, k, v) in knobs {
            p.set_knob(n, k, *v).unwrap();
        }
        (0..FRAMES).map(|_| outputs_at(&mut p, SCREEN).unwrap()).collect()
    };
    let medium = structure(name);
    let first: Knob = ("prim".into(), "tmax".into(), 35.0);
    let second: Knob = (mr_testing::shown(&medium).id.clone(), "steps".into(), 2.0);
    let one = fresh(std::slice::from_ref(&first));
    let both = fresh(&[first.clone(), second.clone()]);
    assert_ne!(one[0], both[0], "the second knob does not show");

    let beside = start(name);
    let alone = frames(&beside);
    let mut command = Command::new(env::current_exe().unwrap());
    command
        .args(["--exact", mr_testing::test_name(module_path!(), "child").as_str(), "--nocapture", "--test-threads=1"])
        .env(CHILD, format!("{name} triggered"))
        .env(TRIGGERS, &dir)
        .stdout(Stdio::null());
    let mut w = Worker::start("restarted", command, name);
    w.shoot(vec![first.clone()], false).wait().unwrap();
    assert_eq!(frames(&w), one);

    // A crash the worker contains.
    set("panic", true);
    let failure = w.shoot_with(vec![], sized(&structure(MEDIUM), SCREEN), true).wait().unwrap().outputs.expect_err("a crash gave a frame");
    set("panic", false);
    assert_eq!(w.shoot_with(vec![], sized(&structure(MEDIUM), SCREEN), true).wait().unwrap().outputs, Err(failure));
    assert_eq!(w.restart().wait().map(|r| r.refused), Ok(vec![]));
    assert_eq!(frames(&w), one, "after a contained crash");

    // The process killed in the frame of a shot setting a knob.
    set("kill", true);
    let failure = w.shoot_with(vec![second.clone()], sized(&structure(MEDIUM), SCREEN), true).wait().expect_err("a killed worker answered");
    set("kill", false);
    println!("killed: {failure}");
    assert_eq!(failure.at, "the worker process");
    assert_eq!(w.shoot_with(vec![], sized(&structure(MEDIUM), SCREEN), true).wait(), Err(failure));
    assert_eq!(frames(&beside), alone_next(name, 1));
    assert_eq!(w.restart().wait().map(|r| r.refused), Ok(vec![]));
    assert_eq!(frames(&w), both, "after the process was killed");
    // Restarted without having failed: its state starts over.
    let restarted = w.restart().wait().unwrap();
    assert_eq!(restarted.refused, Vec::<String>::new());
    assert_eq!(frames(&w), both, "restarted healthy");
    // What it restarts is what a thread renderer restarts for the same change.
    let mut thread = Renderer::start("thread", move || triggered(name));
    thread.shoot(vec![first, second], false).wait().unwrap();
    assert_eq!(thread.restart().wait().unwrap().restarted, restarted.restarted);

    // A restart that cannot compile.
    set("invalid", true);
    for _ in 0..2 {
        let failure = w.restart().wait().expect_err("restarted what cannot be compiled");
        println!("restart: {failure}");
        assert!(failure.reason.contains("no_such_component"), "{failure}");
        assert_eq!(w.shoot_with(vec![], sized(&structure(MEDIUM), SCREEN), true).wait(), Err(failure));
    }
    set("invalid", false);
    assert_eq!(w.restart().wait().map(|r| r.refused), Ok(vec![]));
    assert_eq!(frames(&w), both, "after a restart that could not compile");
    assert_eq!(frames(&beside), alone_next(name, 2));
    assert_eq!(alone, alone_next(name, 0));
    fs::remove_dir_all(&dir).unwrap();
}

/// A worker whose component never returns: restarted, it gives the frames of a program made anew,
/// what was asked of it before failed; dropped, whether it hangs or is only starting, it ends.
#[test]
fn a_hanging_worker_is_restarted_and_dropped() {
    let name = "spine";
    if compiled(&structure(name), &mr_parts::library(), Options::default()).is_none() {
        return;
    }
    let dir = env::temp_dir().join(format!("mr-hanging-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let mut command = Command::new(env::current_exe().unwrap());
    command
        .args(["--exact", mr_testing::test_name(module_path!(), "child").as_str(), "--nocapture", "--test-threads=1"])
        .env(CHILD, format!("{name} triggered"))
        .env(TRIGGERS, &dir)
        .stdout(Stdio::null());
    let at = dir.clone();
    let test = move || {
        let shot = |w: &Worker| w.shoot_with(vec![], sized(&structure(name), SCREEN), true);
        let hang = |w: &Worker| {
            fs::write(at.join("hang"), "").unwrap();
            let asked = [shot(w), shot(w)];
            while !at.join("hanging").exists() {
                std::thread::sleep(Duration::from_millis(5));
            }
            fs::remove_file(at.join("hang")).unwrap();
            fs::remove_file(at.join("hanging")).unwrap();
            asked
        };
        let ended = |asked: [mr_core::renderer::Reply<Shot>; 2]| {
            for reply in asked {
                let f = reply.wait().expect_err("a hanging worker answered");
                assert_eq!(f.at, "the worker process");
                assert!(f.reason.starts_with("ended ("), "{f}");
            }
        };
        let mut w = Worker::start("hanging", command, name);
        let first = shot(&w).wait().unwrap().outputs.unwrap();
        let asked = hang(&w);
        assert_eq!(w.restart().wait().map(|r| r.refused), Ok(vec![]));
        ended(asked);
        assert_eq!(shot(&w).wait().unwrap().outputs.unwrap(), first);
        let asked = hang(&w);
        drop(w);
        ended(asked);
        // Restarted and dropped at once, whatever its thread has come to.
        let mut w = start(name);
        let restarted = [w.restart(), w.restart()];
        assert_eq!(shot(&w).wait().unwrap().outputs.unwrap(), first);
        drop(restarted);
        drop(w);
    };
    within(Duration::from_secs(60), || {}, test);
    fs::remove_dir_all(&dir).unwrap();
}

/// The inputs set before a restart are in force after it (one refused is not kept).
#[test]
fn a_restarted_worker_has_its_inputs() {
    let name = "spine";
    if compiled(&structure(name), &mr_parts::library(), Options::default()).is_none() {
        return;
    }
    let mut w = start(name);
    let outputs = |w: &Worker| w.shoot(vec![], true).wait().unwrap().outputs.unwrap();
    let plain = outputs(&w);
    let mut asked = sized(&structure("spine"), SCREEN);
    asked.push((mr_testing::input_of(&structure("spine"), "camera data").into(), InputElement::of("camera data", &[]), vec![1]));
    assert_eq!(w.shoot_with(vec![], asked, false).wait().unwrap().refused.len(), 1);
    let set = outputs(&w);
    assert_ne!(set, plain, "the inputs do not show");
    for _ in 0..2 {
        assert_eq!(w.restart().wait().map(|r| r.refused), Ok(vec![]));
        assert_eq!(outputs(&w), set);
    }
}

/// The frames structure `name` gives in its renderer after `before` lots of [`FRAMES`] frames.
fn alone_next(name: &str, before: usize) -> Frames {
    let mut p = make(name, None).unwrap();
    for _ in 0..before * FRAMES {
        outputs_at(&mut p, SCREEN).unwrap();
    }
    (0..FRAMES).map(|_| outputs_at(&mut p, SCREEN).unwrap()).collect()
}

/// A status with what differs run to run set aside: the seconds a build took and how it was
/// made (compiled, found in this process or in the cache) and the bytes it made, where it was
/// made.
fn steady(mut s: Status) -> Status {
    for b in &mut s.builds {
        b.seconds = 0.0;
        b.bytes = None;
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
        let (a, b) = (thread.shoot_with(vec![], sized(&structure("spine"), SCREEN), true), worker.shoot_with(vec![], sized(&structure("spine"), SCREEN), true));
        assert_eq!(a.wait().map(|s| s.outputs.is_ok()), b.wait().map(|s| s.outputs.is_ok()), "{what}");
    }
    let (a, b) = (thread.status().wait().unwrap(), worker.status().wait().unwrap());
    (steady(a), steady(b))
}

#[test]
fn a_worker_reports_what_a_thread_reports() {
    let mut listed_builds = false;
    for name in ["spine", "spine cam.place=gpu store.place=gpu walk.place=gpu prim.place=gpu shade.place=gpu", "faces raster.place=gpu shade.place=gpu"] {
        if compiled(&structure(name), &mr_parts::library(), Options::default()).is_none() {
            continue;
        }
        let (thread, worker) = statuses(name, &format!("{name} wait"), Some("wait"));
        assert_eq!(thread, worker, "{name}: the status of a worker is that of a thread");
        let g = structure(name);
        assert!(thread.made && thread.failure.is_none(), "{name}: {:?}", thread.failure);
        // An edge of a type of members is shown once per member held, named for it.
        let shown = |e: &mr_core::structure::EdgeSpec| {
            thread.edges.iter().any(|s| s.edge.starts_with(&e.from.node) && s.edge.contains(&format!("-> {}", e.to)))
        };
        assert!(g.edges.iter().all(shown), "{name}: every edge of the structure, named and shown: {:?}", thread.edges);
        assert!(thread.edges.iter().all(|e| e.edge.contains("->")), "{name}: {:?}", thread.edges);
        assert!(!thread.ran.is_empty() && !thread.outputs.is_empty(), "{name}");
        listed_builds |= !thread.builds.is_empty();
        println!("{name}: {} edges, {} builds, {} functions run, equal in a thread and a worker", thread.edges.len(), thread.builds.len(), thread.ran.len());
    }
    assert!(listed_builds, "no structure listed a build");
}

#[test]
fn a_worker_reports_why_a_structure_does_not_compile_as_a_thread_does() {
    let name = "spine";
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
    let name = "spine";
    let (thread, worker) = statuses(name, &format!("{name} panic"), Some("panic"));
    assert_eq!(thread, worker);
    assert!(thread.made);
    let failure = thread.failure.as_ref().expect("the program failed");
    assert!(failure.reason.contains("injected crash"), "{failure}");
    assert!(!thread.edges.is_empty(), "the failed program still shows its edges");
    println!("failed, the same status in a thread and a worker: {failure}");
}

/// [`MEDIUM`]'s structure, a history of its picture put behind it as its output, its picture
/// itself shown as `bare`.
fn with_history() -> mr_core::BuiltStructure {
    let mut g = structure(MEDIUM);
    let (name, from) = g.outputs[0].clone();
    let view = mr_testing::input_of(&g, "camera data").to_string();
    let mut history = mr_testing::node_of("history", "temporal_accumulate");
    history.knobs.push(("weight".into(), 0.25));
    g.nodes.push(history);
    let mut last = mr_testing::link("history.colour", "history.last");
    last.late = true;
    g.edges.extend([mr_testing::link(&from.to_string(), "history.colour"), mr_testing::link(&view, "history.view"), last]);
    g.outputs[0] = (name, mr_testing::end("history.colour"));
    g.outputs.push(("bare".into(), from));
    g
}

/// A structure handed to a running renderer takes over from what it runs, in a worker as on a
/// thread, and a node of it is started over; what cannot be is refused, the renderer going on.
/// Restarted, it is made again of the structure that took over last.
#[test]
fn a_running_renderer_takes_another_structure() {
    let r = || compiled(&structure(MEDIUM), &mr_parts::library(), Options::default());
    if r().is_none() {
        return;
    }
    let thread = Renderer::start("thread", || make(MEDIUM, Some("wait")));
    let worker = start(&format!("{MEDIUM} wait"));
    let [mut thread, mut worker]: [Box<dyn Isolated>; 2] = [Box::new(thread), Box::new(worker)];
    let given = sized(&structure(MEDIUM), SCREEN);
    let view = mr_testing::input_of(&structure(MEDIUM), "camera data").to_string();
    let run = |r: &dyn Isolated, tmax: f64| -> Shot {
        r.shoot_with(vec![("prim".into(), "tmax".into(), tmax)], vec![], true).wait().unwrap()
    };
    let mut all = vec![];
    for r in [&mut thread, &mut worker] {
        r.shoot_with(vec![], given.clone(), true).wait().unwrap();
        let mut shots = vec![];
        r.take_structure(&with_history()).wait().unwrap().unwrap();
        let first = run(&**r, 30.0);
        assert_eq!(first.took, Some(Ok(())));
        assert!(!first.restarted.contains(&view), "{:?}", first.restarted);
        shots.push(first);
        // Another picture: the history shows in it; started over, it does not.
        shots.push(run(&**r, 4.0));
        r.start_over(vec!["history".into()]).wait().unwrap().unwrap();
        shots.push(run(&**r, 30.0));
        let outputs = |s: &Shot| s.outputs.clone().unwrap();
        let bare = |s: &Shot| outputs(s)[0].words == outputs(s)[1].words;
        assert_eq!(shots.iter().map(bare).collect::<Vec<_>>(), [true, false, true]);
        assert!(r.start_over(vec!["nobody".into()]).wait().unwrap().unwrap_err().contains("no node"));
        // One that does not compile is told by the next shot, one that cannot cross at once.
        let mut wrong = with_history();
        wrong.nodes[0].component = "no_such_component".into();
        r.take_structure(&wrong).wait().unwrap().unwrap();
        let refused = run(&**r, 4.0);
        assert!(refused.took.as_ref().unwrap().as_ref().unwrap_err().contains("no_such_component"), "{:?}", refused.took);
        assert!(!bare(&refused), "the history went on");
        shots.push(refused);
        let restarted = r.restart().wait().unwrap();
        assert_eq!(restarted.refused, Vec::<String>::new());
        shots.push(r.shoot_with(vec![], given.clone(), true).wait().unwrap());
        assert_eq!(outputs(&shots[4]).len(), 2, "made of the structure handed");
        assert!(bare(&shots[4]), "restarted, its first frame");
        all.push(shots.into_iter().map(|s| (s.outputs, s.took, s.restarted)).collect::<Vec<_>>());
    }
    assert!(all[0] == all[1], "the worker gives other than the thread");
    let mut checked = with_history();
    checked.checked = true;
    let why = worker.take_structure(&checked).wait().unwrap().unwrap_err();
    assert!(why.contains("would be lost: that it is made for a check"), "{why}");
}

/// Every shipped renderer's structure crosses to a worker as it is, none losing anything.
#[test]
fn every_shipped_structure_can_be_handed_to_a_worker() {
    let shipped = mr_testing::shipped();
    let lost: Vec<String> = shipped
        .iter()
        .filter_map(|(name, g)| Some(format!("{name}: {}", Worker::start_built(name, Command::new("no-such-program"), "", g).err()?)))
        .collect();
    assert_eq!(lost, Vec::<String>::new(), "of {}", shipped.len());
}
