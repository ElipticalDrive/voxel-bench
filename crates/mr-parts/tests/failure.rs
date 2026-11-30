//! Failure is defined: a crash injected into any node of a graph, on the CPU and on the GPU,
//! fails that frame naming the node; the program lives on, giving the same
//! failure for every later frame, and the graph compiled again runs. Names no component: the
//! node crashed is each of a graph's in turn, its component wrapped.
use std::fs;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use mr_core::{Component, DynNode, Graph, Io, Options, Program, Screen};

const GRAPHS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs");
const SCREEN: Screen = Screen { w: 64, h: 48 };

/// The component of the node a crash is injected into.
static WRAPPED: Mutex<Option<fn() -> Component>> = Mutex::new(None);
/// Set: the wrapped node crashes the next time the system calls into it.
static ARMED: AtomicBool = AtomicBool::new(false);
/// Whether it did.
static CRASHED: AtomicBool = AtomicBool::new(false);

fn crash_if_armed() {
    if ARMED.load(Ordering::SeqCst) {
        CRASHED.store(true, Ordering::SeqCst);
        panic!("injected crash");
    }
}

/// A node passing every call through to its component's own, crashing while armed.
struct Crashing(Box<dyn DynNode>);

impl DynNode for Crashing {
    fn call(&mut self, function: usize, io: &mut Io) {
        crash_if_armed();
        self.0.call(function, io);
    }
    fn words_version(&self) -> u64 {
        crash_if_armed();
        self.0.words_version()
    }
    fn words(&self) -> Vec<Vec<u32>> {
        crash_if_armed();
        self.0.words()
    }
    fn grow(&mut self, read: &mut dyn FnMut(usize) -> Vec<u32>) -> Option<Vec<Vec<u32>>> {
        crash_if_armed();
        self.0.grow(read)
    }
    fn grow_reads(&self) -> Vec<usize> {
        self.0.grow_reads()
    }
    fn takes_words(&self) -> bool {
        self.0.takes_words()
    }
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        crash_if_armed();
        self.0.take_words(words);
    }
}

fn wrapped() -> Component {
    WRAPPED.lock().unwrap().expect("a component to wrap")()
}

fn crashing() -> Component {
    Component {
        new: |k| Box::new(Crashing((wrapped().new)(k))),
        ..wrapped()
    }
}

/// `g` compiled unfused (so every native call goes through the nodes), or `None` where its
/// devices cannot be opened.
fn compile(g: &Graph, lib: &mr_core::Library) -> Option<Program> {
    let options = Options {
        fuse: false,
        ..Options::default()
    };
    match Program::compile_with(g, lib, options) {
        Ok(p) => Some(p),
        Err(e) if e.iter().all(|e| e.reason.contains("cannot be opened")) => {
            eprintln!("SKIPPED: {e:?}");
            None
        }
        Err(e) => panic!("{e:?}"),
    }
}

#[test]
fn a_crash_in_any_node_leaves_the_program_running() {
    for name in ["spine.graph", "spine-all-gpu.graph"] {
        let g = Graph::parse(&fs::read_to_string(format!("{GRAPHS}/{name}")).unwrap()).unwrap();
        let mut crashed = 0;
        for (i, node) in g.nodes.iter().enumerate() {
            let mut lib = mr_parts::library();
            let make = lib.components.iter().find(|(n, _)| *n == node.component).unwrap().1;
            *WRAPPED.lock().unwrap() = Some(make);
            lib.components.push(("crashing", crashing));
            let mut with = g.clone();
            with.nodes[i].component = "crashing".into();
            let Some(mut p) = compile(&with, &lib) else { return };
            ARMED.store(false, Ordering::SeqCst);
            p.frame(SCREEN).unwrap_or_else(|f| panic!("{name}, {}: unarmed: {f}", node.id));
            CRASHED.store(false, Ordering::SeqCst);
            ARMED.store(true, Ordering::SeqCst);
            let second = p.frame(SCREEN);
            ARMED.store(false, Ordering::SeqCst);
            if !CRASHED.load(Ordering::SeqCst) {
                // Not called into during a frame (its functions compiled into its callers).
                second.unwrap_or_else(|f| panic!("{name}, {}: failed uncrashed: {f}", node.id));
                continue;
            }
            crashed += 1;
            let failure = second.expect_err("a crash gave a frame");
            println!("{name}, crash in {}: {failure}", node.id);
            assert!(failure.reason.contains("injected crash"), "{failure}");
            assert!(failure.at.split(['.', ' ']).next() == Some(node.id.as_str()), "{failure}");
            assert_eq!(p.frame(SCREEN).expect_err("a failed program ran"), failure);
            assert_eq!(p.failure(), Some(&failure));
            let mut again = compile(&g, &mr_parts::library()).unwrap();
            for _ in 0..2 {
                again.frame(SCREEN).unwrap_or_else(|f| panic!("{name} after a crash in {}: {f}", node.id));
            }
        }
        assert!(crashed > 0, "{name}: no node was called into");
    }
}
