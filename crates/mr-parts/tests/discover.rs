//! Work that creates work: quadtree discovery, whose tiles come back to it round by round over
//! an iterated edge, against the spine's reference, for several seed tile sizes (one pixel: no
//! round after the first), views and a world edited every frame.
use std::fs;

use mr_core::{Graph, Image, Program, Screen};

const GRAPHS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs");
const SCREEN: Screen = Screen { w: 160, h: 100 };

fn graph(name: &str) -> Graph {
    Graph::parse(&fs::read_to_string(format!("{GRAPHS}/{name}")).unwrap()).unwrap()
}

/// `g` with the knobs set on the nodes of these ids (nodes not in `g` ignored).
fn set(g: &Graph, knobs: &[(&str, &str, f64)]) -> Graph {
    let mut g = g.clone();
    for &(node, knob, value) in knobs {
        if let Some(n) = g.nodes.iter_mut().find(|n| n.id == node) {
            n.knobs.push((knob.into(), value));
        }
    }
    g
}

fn frames(g: &Graph, count: usize) -> Vec<Image> {
    let mut p = Program::compile(g, &mr_parts::library()).unwrap_or_else(|e| panic!("{e:?}"));
    (0..count)
        .map(|_| p.frame(SCREEN).into_iter().find(|(n, _)| n == "image").unwrap().1)
        .collect()
}

fn assert_equal(knobs: &[(&str, &str, f64)], count: usize) {
    let reference = frames(&set(&graph("spine-reference.graph"), knobs), count);
    let images = frames(&set(&graph("discover.graph"), knobs), count);
    for (k, (a, b)) in images.iter().zip(&reference).enumerate() {
        assert_eq!(a.matching(b), 1.0, "frame {k}, knobs {knobs:?}");
    }
}

#[test]
fn discovery_matches_the_reference() {
    let views: [&[(&str, &str, f64)]; 3] = [
        &[],
        &[("cam", "x", 40.0), ("cam", "y", 6.0), ("cam", "z", 45.0)],
        // Looking away from the world: nothing in sight, no round after the first.
        &[("cam", "tx", -100.0), ("cam", "ty", 20.0), ("cam", "tz", -100.0)],
    ];
    for view in views {
        for size in [1.0, 7.0, 64.0, 1000.0] {
            let mut knobs = view.to_vec();
            knobs.push(("seed", "size", size));
            assert_equal(&knobs, 2);
        }
    }
}

#[test]
fn discovery_follows_world_edits() {
    assert_equal(&[("world", "edits", 24.0)], 6);
}
