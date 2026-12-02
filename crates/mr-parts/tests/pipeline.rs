//! The check of a compiled pipeline as a black box ([`mr_parts::pipeline`]): every graph in
//! `graphs/` with the reference renderer's ends is checked and its result read, a graph with
//! other ends is said to be unchecked; a technique planted broken inside a pipeline is caught at
//! its ends; turned off, the reference runs not and the pipeline's frames are its own. The same
//! check made where the program is out of reach ([`mr_parts::pipeline::side_by_side`]):
//! renderers side by side on threads and in worker processes (this test binary run again,
//! `CHILD` says what to serve), one planted broken, each checked on its own; and as `fly` makes
//! it, a renderer's first frame checked, then again after a restart.
use std::{env, process::Command, process::Stdio, sync::Mutex};

use mr_core::{Component, DynNode, Graph, InputValue, Isolated, Knobs, Library, Options, Program, Renderer, Worker, worker};
use mr_parts::{
    Fed, Feeder,
    pipeline::{Check, Checked, side_by_side},
    planted::Dropping,
};

/// What a worker started by this test serves: `GRAPH` or `GRAPH planted`.
const CHILD: &str = "MR_PIPELINE_CHILD";

const SIZE: [u32; 2] = [64, 40];
const FRAMES: usize = 2;

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn graph(name: &str) -> Graph {
    let path = root().join("graphs").join(name);
    Graph::parse(&std::fs::read_to_string(&path).unwrap()).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn reference() -> Graph {
    graph("reference.graph")
}

fn compiled(g: &Graph, lib: &Library) -> Result<Program, String> {
    Program::compile_with(g, lib, Options { fuse: false, ..Options::default() })
        .map_err(|e| e.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; "))
}

/// `g` compiled with `lib` and checked against the reference (when `on`), at [`SIZE`].
fn checked(g: &Graph, lib: &Library, on: bool) -> Result<Checked, String> {
    let reference = reference();
    let mut c = Checked::new(Fed::new(compiled(g, lib)?), g, on.then_some(&reference));
    c.set_size(SIZE)?;
    Ok(c)
}

#[test]
fn every_graph_with_the_same_ends_is_checked() {
    let lib = mr_parts::library();
    for n in &reference().nodes {
        let meaning = lib.component(&n.component).and_then(|c| mr_core::meta::meaning(&lib, &c));
        assert_eq!(meaning, Some(mr_core::Meaning::Reference), "the reference renderer's node `{}` is no reference component", n.id);
    }
    let (mut checked_n, mut unchecked_n) = (0, 0);
    let mut paths: Vec<_> = std::fs::read_dir(root().join("graphs")).unwrap().map(|e| e.unwrap().path()).collect();
    paths.sort();
    for path in paths {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let g = graph(&name);
        let mut c = match checked(&g, &lib, true) {
            Ok(c) => c,
            Err(e) => {
                println!("{name}: not compiled here: {e}");
                continue;
            }
        };
        if let Some(why) = &c.not_checked {
            assert!(why.contains("node `"), "{name}: unchecked without naming the end: {why}");
            let beside = c.pipeline.program.frame().map(|ours| {
                Check::beside(&g, &reference()).and_then(|mut b| b.compare(sized(&g), &ours))
            });
            assert!(!matches!(beside, Ok(Ok(()))), "{name}: unchecked, but checked beside");
            println!("{name}: {why}");
            unchecked_n += 1;
            continue;
        }
        for _ in 0..FRAMES {
            if let Err(f) = c.frame() {
                println!("{name}: not compiled here: {f}");
                break;
            }
        }
        // Checked beside (as an isolated renderer is): the same verdict.
        let ours = c.pipeline.program.frame();
        if let Ok(ours) = &ours {
            let beside = Check::beside(&g, &reference()).and_then(|mut b| b.compare(sized(&g), ours));
            assert!(beside.is_ok(), "{name}: checked, but not beside: {beside:?}");
        }
        let Some(check) = c.check() else { panic!("{name}: neither checked nor said why not") };
        if check.frames == 0 {
            continue;
        }
        assert_eq!(check.frames, FRAMES, "{name}: {}", check.said());
        assert!(!check.compared.is_empty() && check.compared.iter().all(|o| o.total > 0), "{name}: {}", check.said());
        println!("{name}: {}", check.said());
        if name == "reference.graph" || name == "spine.graph" {
            assert!(check.compared.iter().all(|o| o.equal == o.total), "{name}: {}", check.said());
        }
        checked_n += 1;
    }
    assert!(checked_n >= 2 && unchecked_n >= 1, "{checked_n} checked, {unchecked_n} said unchecked");
}

/// The technique planted: its name, its own `new`, and the function whose calls are dropped.
static PLANTED: Mutex<Option<Planting>> = Mutex::new(None);

type Planting = (&'static str, fn(&Knobs) -> Box<dyn DynNode>, usize);

/// The first technique of `g` reading an input node fed a world with a function writing only
/// state (the world's changes taken in), replaced in the library under its own name by one
/// dropping every call of that function.
fn planted(g: &Graph) -> Library {
    let mut lib = mr_parts::library();
    let inputs: Vec<(String, String)> = g.inputs.iter().map(|i| (i.name.clone(), i.ty.clone())).collect();
    let fed = Feeder::new(&inputs);
    let (name, function) = g
        .edges
        .iter()
        .filter(|e| fed.feeds(&e.from.node))
        .find_map(|e| {
            let n = g.nodes.iter().find(|n| n.id == e.to.node)?;
            let (name, make) = lib.components.iter().find(|(c, _)| *c == n.component)?;
            let c = make();
            let f = c.functions.iter().position(|f| f.writes_state() && f.writes.len() == 1)?;
            (mr_core::meta::meaning(&lib, &c) == Some(mr_core::Meaning::Compared)).then_some((*name, f))
        })
        .expect("a technique taking in a fed world in the pipeline");
    *PLANTED.lock().unwrap() = Some((name, lib.component(name).unwrap().new, function));
    for (n, make) in lib.components.iter_mut() {
        if *n == name {
            *make = || {
                let (name, ..) = PLANTED.lock().unwrap().expect("planted");
                Component {
                    new: |k| {
                        let (_, new, function) = PLANTED.lock().unwrap().expect("planted");
                        Box::new(Dropping { inner: new(k), drop: Box::new(move |f| f == function) })
                    },
                    ..mr_parts::library().component(name).unwrap()
                }
            };
        }
    }
    lib
}

#[test]
fn a_planted_broken_technique_is_caught_at_the_ends() {
    let g = graph("spine.graph");
    let mut c = checked(&g, &planted(&g), true).unwrap();
    assert!(c.not_checked.is_none(), "{:?}", c.not_checked);
    for _ in 0..FRAMES {
        c.frame().unwrap();
    }
    let check = c.check().unwrap();
    println!("planted: {}", check.said());
    assert!(check.compared.iter().any(|o| o.equal < o.total), "not caught: {}", check.said());
}

#[test]
fn turned_off_nothing_is_run() {
    let lib = mr_parts::library();
    let g = graph("spine.graph");
    let mut off = checked(&g, &lib, false).unwrap();
    let mut plain = Fed::new(compiled(&g, &lib).unwrap());
    mr_parts::set_size(&mut plain, SIZE).unwrap();
    for _ in 0..FRAMES {
        let (a, b) = (off.frame().unwrap(), plain.frame().unwrap());
        assert!(a.iter().zip(&b).all(|(a, b)| a.words == b.words));
    }
    assert!(off.check().is_none() && off.not_checked.is_none());
}

/// The size inputs of `g` given [`SIZE`].
fn sized(g: &Graph) -> Vec<InputValue> {
    mr_parts::sized(g, SIZE).unwrap()
}

/// The values a renderer of `g` is given for its first frame: the size, the worlds.
fn first_inputs(g: &Graph) -> Vec<InputValue> {
    let inputs: Vec<(String, String)> = g.inputs.iter().map(|i| (i.name.clone(), i.ty.clone())).collect();
    let mut given = sized(g);
    given.extend(Feeder::new(&inputs).values());
    given
}

/// The program a renderer of `name` makes: of the graph as given, or with its technique
/// planted broken ([`planted`]).
fn make(name: &str, broken: bool) -> Result<Program, String> {
    let g = graph(name);
    let lib = if broken { planted(&g) } else { mr_parts::library() };
    compiled(&g, &lib)
}

/// Whether every output of `check` equals the reference's.
fn clean(check: &Check) -> bool {
    check.compared.iter().all(|o| o.equal == o.total)
}

/// One frame of each renderer of `spine.graph` (the second planted broken) side by side, each
/// checked: the broken one caught, the other clean, each said under its name.
fn checked_side_by_side(renderers: &[Box<dyn Isolated>]) {
    let g = graph("spine.graph");
    let asked: Vec<_> = renderers.iter().map(|r| (&**r, &g, first_inputs(&g))).collect();
    let shown = side_by_side(&asked, Some(&reference()));
    assert_eq!(shown.len(), 2);
    let mut verdicts = vec![];
    for (r, s) in renderers.iter().zip(&shown) {
        assert!(s.outputs.is_ok(), "{}: {:?}", r.name(), s.outputs);
        let check = s.check.as_ref().expect("the check is on").as_ref().unwrap_or_else(|e| panic!("{}: {e}", r.name()));
        println!("{}: {}", r.name(), check.said());
        assert_eq!(check.frames, 1);
        verdicts.push(clean(check));
    }
    assert_eq!(verdicts, [true, false], "the plain one clean, the broken one caught");
    // Off: frames, no check.
    let shown = side_by_side(&asked, None);
    assert!(shown.iter().all(|s| s.outputs.is_ok() && s.check.is_none()));
}

#[test]
fn side_by_side_each_renderer_is_checked() {
    let renderers: Vec<Box<dyn Isolated>> = vec![
        Box::new(Renderer::start("plain", || make("spine.graph", false))),
        Box::new(Renderer::start("broken", || make("spine.graph", true))),
    ];
    checked_side_by_side(&renderers);
}

/// Run as a worker when `CHILD` is set (otherwise does nothing).
#[test]
fn child() {
    let Ok(what) = env::var(CHILD) else { return };
    let (name, broken) = what.split_once(' ').map_or((what.as_str(), false), |(n, b)| (n, b == "planted"));
    let name = name.to_string();
    worker::serve(move |_| make(&name, broken)).unwrap();
}

/// A worker serving `what` (see `CHILD`): this test binary run again.
fn start(what: &str) -> Worker {
    let mut command = Command::new(env::current_exe().unwrap());
    command.args(["--exact", "child", "--nocapture", "--test-threads=1"]).env(CHILD, what).stdout(Stdio::null());
    Worker::start(what, command, "")
}

#[test]
fn in_worker_processes_each_renderer_is_checked_here() {
    let renderers: Vec<Box<dyn Isolated>> = vec![Box::new(start("spine.graph")), Box::new(start("spine.graph planted"))];
    checked_side_by_side(&renderers);
}

/// `fly`'s check (what its window does after compiling and after each restart, no window
/// opened): the renderer's first frame checked, the broken one caught both times, the plain
/// one clean both times.
#[test]
fn fly_checks_each_compile_and_restart() {
    let g = graph("spine.graph");
    for broken in [false, true] {
        let mut r = Renderer::start("flown", move || make("spine.graph", broken));
        for compile in ["start", "restart"] {
            if compile == "restart" {
                r.restart().wait().unwrap();
            }
            let shown = side_by_side(&[(&r as &dyn Isolated, &g, first_inputs(&g))], Some(&reference()));
            let check = shown[0].check.as_ref().unwrap().as_ref().unwrap();
            println!("broken {broken}, {compile}: {}", check.said());
            assert_eq!(clean(check), !broken, "broken {broken}, {compile}: {}", check.said());
        }
    }
}
