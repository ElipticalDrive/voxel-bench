//! The check of a compiled pipeline as a black box ([`mr_parts::pipeline`]): every graph in
//! `graphs/` with the reference renderer's ends is checked and its result read, a graph with
//! other ends is said to be unchecked; a technique planted broken inside a pipeline is caught at
//! its ends; turned off, the reference runs not and the pipeline's frames are its own.
use std::sync::Mutex;

use mr_core::{Component, DynNode, Graph, Knobs, Library, Options, Program, Role};
use mr_parts::{Fed, Feeder, pipeline::Checked, planted::Dropping};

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
        let role = lib.component(&n.component).map(|c| c.role);
        assert_eq!(role, Some(Role::Reference), "the reference renderer's node `{}` is no reference component", n.id);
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
            (c.role == Role::Technique).then_some((*name, f))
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
