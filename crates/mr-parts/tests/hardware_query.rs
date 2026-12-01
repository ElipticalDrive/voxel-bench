//! Ray queries answered by the GPU's ray-query hardware (one box per non-empty cell): the
//! whole graph against the reference graph over frames of world edits, its hits and image
//! compared element by element in their types' own measures. A smoke run: the query itself is
//! checked against its type's reference over sampled changes and rays by the component checks
//! (`tests/references.rs`). No tolerance: rays grazing a box's edge may differ in rounding
//! steps of t (WGSL's division is not exactly rounded), and the score shows how many and how
//! far; what must hold is that no hit is in a wrong cell.
use mr_parts::{Fed, image::Image};
use std::fs;

use mr_core::check::Compared;
use mr_core::graph::End;
use mr_core::{Graph, Program};

const GRAPHS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs");

/// The graph `name` with `knobs` set and the primary node's hits as an output too.
fn graph(name: &str, knobs: &[(&str, &str, f64)]) -> Graph {
    let mut g = Graph::parse(&fs::read_to_string(format!("{GRAPHS}/{name}")).unwrap()).unwrap();
    for &(node, knob, value) in knobs {
        if let Some(n) = g.nodes.iter_mut().find(|n| n.id == node) {
            n.knobs.push((knob.into(), value));
        }
    }
    g.outputs.push(("hits".into(), End { node: "prim".into(), port: "hits".into() }));
    g
}

/// The program of `g`, or `None` where the GPU cannot be opened or offers no hardware ray
/// queries.
fn program(g: &Graph) -> Option<Fed> {
    match Program::compile(g, &mr_parts::library()).map(Fed::new) {
        Ok(p) => Some(p),
        Err(e)
            if e.iter().all(|e| {
                e.reason.contains("cannot be opened") || e.reason.contains("no hardware ray queries")
            }) =>
        {
            eprintln!("SKIPPED: {e:?}");
            None
        }
        Err(e) => panic!("{e:?}"),
    }
}

/// Compares `count` frames of every stored output of the hardware graph with the reference's;
/// prints the scores and asserts no hit is in a wrong cell.
fn assert_matches(knobs: &[(&str, &str, f64)], screen: [u32; 2], count: usize, what: &str) {
    let Some(mut ours) = program(&graph("cells-hardware.graph", knobs)) else {
        return;
    };
    let mut theirs = program(&graph("spine-reference.graph", knobs)).unwrap();
    // Settings of the world fed to an input.
    for &(node, setting, value) in knobs {
        for p in [&mut ours, &mut theirs] {
            if p.feeder.feeds(node) {
                p.feeder.set(node, setting, value).unwrap();
            }
        }
    }
    let mut scores: Vec<Compared> = vec![];
    for _ in 0..count {
        let reference = frame_stored(&mut theirs, screen).unwrap();
        for (name, words, stored) in frame_stored(&mut ours, screen).unwrap() {
            let (_, want, _) = reference.iter().find(|(n, ..)| *n == name).unwrap();
            if !scores.iter().any(|c| c.output == name) {
                scores.push(Compared::new(&name, &stored));
            }
            scores.iter_mut().find(|c| c.output == name).unwrap().add(&words, want);
        }
    }
    for c in &scores {
        println!("{what}: {c}");
    }
    let hits = scores.iter().find(|c| c.output == "hits").expect("hits compared");
    assert!(hits.measured() && hits.total > 0, "{what}: {hits}");
    assert!(hits.kind("wrong cell").is_none(), "{what}: {hits}");
}

#[test]
fn follows_edits() {
    assert_matches(&[("world", "edits", 32.0)], [160, 100], 6, "edits");
}

/// One frame of `p` at the frame size `s` (its size inputs set first): the outputs an observer
/// shows, as images.
#[allow(dead_code)]
fn frame(p: &mut Fed, s: [u32; 2]) -> Result<Vec<(String, Image)>, mr_core::Failure> {
    // A failed program refuses inputs; its frame says why.
    let _ = mr_parts::set_size(p, s);
    p.frame().map(|o| mr_parts::images(&o, Some(s)))
}

/// One frame of `p` at the frame size `s` (its size inputs set first): every output's words.
#[allow(dead_code)]
fn frame_stored(p: &mut Fed, s: [u32; 2]) -> Result<Vec<(String, Vec<u32>, mr_core::Stored)>, mr_core::Failure> {
    // A failed program refuses inputs; its frame says why.
    let _ = mr_parts::set_size(p, s);
    p.frame_stored()
}
