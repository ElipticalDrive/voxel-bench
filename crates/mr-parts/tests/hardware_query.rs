//! Ray queries answered by the GPU's ray-query hardware (one box per non-empty cell): the
//! whole graph against the reference graph over frames of world edits, its hits and image
//! compared element by element in their types' own measures. A smoke run: the query itself is
//! checked against its type's reference over sampled changes and rays by the component checks
//! (`tests/references.rs`). No tolerance: rays grazing a box's edge may differ in rounding
//! steps of t (WGSL's division is not exactly rounded), and the score shows how many and how
//! far; what must hold is that no hit is in a wrong cell.
use std::fs;

use mr_core::check::Compared;
use mr_core::graph::End;
use mr_core::{Graph, Program, Screen};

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
fn program(g: &Graph) -> Option<Program> {
    match Program::compile(g, &mr_parts::library()) {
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
fn assert_matches(knobs: &[(&str, &str, f64)], screen: Screen, count: usize, what: &str) {
    let Some(mut ours) = program(&graph("cells-hardware.graph", knobs)) else {
        return;
    };
    let mut theirs = program(&graph("spine-reference.graph", knobs)).unwrap();
    let mut scores: Vec<Compared> = vec![];
    for _ in 0..count {
        let reference = theirs.frame_stored(screen).unwrap();
        for (name, words, stored) in ours.frame_stored(screen).unwrap() {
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
    assert_matches(&[("world", "edits", 32.0)], Screen { w: 160, h: 100 }, 6, "edits");
}
