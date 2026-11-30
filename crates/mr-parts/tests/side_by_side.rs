//! Renderers side by side, each isolated by a thread of its own: several graphs run at once,
//! every frame equal to the same graph run alone; one failing (a crash in a node, a crash in
//! the work handed to it, a graph that cannot be compiled, a crash while making it) is shown
//! as that renderer's failure, while the others go on. Names no component: the crash is
//! injected by wrapping a node's component found from the graph.
use std::collections::HashSet;
use std::fs;
use std::sync::OnceLock;

use mr_core::{Component, DynNode, Graph, Image, Io, Library, Options, Program, Renderer, Screen};

const GRAPHS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs");
const SCREEN: Screen = Screen { w: 64, h: 48 };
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
type Frame = Vec<(String, Image)>;

/// The graphs whose devices can be opened, with their frames run alone, one after another.
fn alone() -> Vec<(&'static str, Vec<Frame>)> {
    NAMES
        .iter()
        .filter_map(|&name| {
            let mut p = compile(&graph(name), &mr_parts::library(), Options::default())?.unwrap();
            let frames = (0..FRAMES).map(|_| p.frame(SCREEN).unwrap()).collect();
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
        .map(|r| (0..FRAMES).map(|_| r.ask(|p| p.frame(SCREEN))).collect())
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

/// The component of the node a crash is injected into.
static WRAPPED: OnceLock<fn() -> Component> = OnceLock::new();

/// A node crashing whenever one of its functions is called.
struct Crashing;

impl DynNode for Crashing {
    fn call(&mut self, _: usize, _: &mut Io) {
        panic!("injected crash");
    }
}

fn crashing() -> Component {
    Component {
        new: |_| Box::new(Crashing),
        ..WRAPPED.get().unwrap()()
    }
}

#[test]
fn one_failing_leaves_the_others_going_on() {
    let alone = alone();
    let healthy: Vec<Renderer> = alone.iter().map(|(name, _)| start(name)).collect();

    // A crash in a node: the first node of the first graph.
    let mut g = graph(NAMES[0]);
    let mut lib = mr_parts::library();
    let make = lib.components.iter().find(|(n, _)| *n == g.nodes[0].component).unwrap().1;
    WRAPPED.set(make).unwrap();
    lib.components.push(("crashing", crashing));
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
    let making = Renderer::start("crash while making", || panic!("injected crash"));

    let node_failed = in_node.ask(|p| p.frame(SCREEN)).wait().unwrap().expect_err("a crash gave a frame");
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
        let asked: Vec<_> = healthy.iter().map(|r| r.ask(|p| p.frame(SCREEN))).collect();
        assert_eq!(in_node.ask(|p| p.frame(SCREEN)).wait().unwrap(), Err(node_failed.clone()));
        assert_eq!(in_work.ask(|p| p.frame(SCREEN)).wait().map(|_| ()), Err(work_failed.clone()));
        assert_eq!(invalid.ask(|_| ()).wait(), Err(invalid_failed.clone()));
        assert_eq!(making.ask(|_| ()).wait(), Err(making_failed.clone()));
        for ((name, expected), reply) in alone.iter().zip(asked) {
            let got = reply.wait().unwrap().unwrap_or_else(|f| panic!("{name}: {f}"));
            assert_eq!(got, expected[i], "{name}, frame {i}");
        }
    }
}
