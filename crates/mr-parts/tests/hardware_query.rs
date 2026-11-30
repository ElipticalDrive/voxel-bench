//! Ray queries answered by the GPU's ray-query hardware (one box per non-empty cell) against
//! the reference walk on the CPU: several views and frame sizes, and frames of world edits.
//! Equal but for rays grazing a box's edge within float rounding (WGSL's division is not
//! exactly rounded): at most one pixel in ten thousand.
use std::fs;

use mr_core::{Graph, Image, Program, Screen};

const GRAPHS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs");
const ROUNDING: f64 = 0.9999;

fn graph(name: &str) -> Graph {
    Graph::parse(&fs::read_to_string(format!("{GRAPHS}/{name}")).unwrap()).unwrap()
}

fn set(g: &Graph, knobs: &[(&str, &str, f64)]) -> Graph {
    let mut g = g.clone();
    for &(node, knob, value) in knobs {
        if let Some(n) = g.nodes.iter_mut().find(|n| n.id == node) {
            n.knobs.push((knob.into(), value));
        }
    }
    g
}

/// `count` frames of the image, or `None` where the GPU cannot be opened or offers no
/// hardware ray queries.
fn frames(g: &Graph, screen: Screen, count: usize) -> Option<Vec<Image>> {
    let mut p = match Program::compile(g, &mr_parts::library()) {
        Ok(p) => p,
        Err(e)
            if e.iter().all(|e| {
                e.reason.contains("cannot be opened") || e.reason.contains("no hardware ray queries")
            }) =>
        {
            eprintln!("SKIPPED: {e:?}");
            return None;
        }
        Err(e) => panic!("{e:?}"),
    };
    Some(
        (0..count)
            .map(|_| p.frame(screen).into_iter().find(|(n, _)| n == "image").unwrap().1)
            .collect(),
    )
}

/// Asserts every frame of the hardware graph is equal to the reference's, to rounding.
fn assert_matches(knobs: &[(&str, &str, f64)], screen: Screen, count: usize, what: &str) {
    let Some(images) = frames(&set(&graph("cells-hardware.graph"), knobs), screen, count) else {
        return;
    };
    let reference = frames(&set(&graph("spine-reference.graph"), knobs), screen, count).unwrap();
    for (f, (a, b)) in images.iter().zip(&reference).enumerate() {
        let share = a.matching(b);
        assert!(share >= ROUNDING, "{what}, frame {f}: {:.4} % of pixels equal the reference", 100.0 * share);
    }
}

#[test]
fn views_and_sizes() {
    let views: [&[(&str, &str, f64)]; 3] = [
        &[],
        &[("cam", "x", 40.0), ("cam", "y", 6.0), ("cam", "z", 3.0)],
        &[("cam", "x", 16.5), ("cam", "y", 8.0), ("cam", "z", 16.5), ("cam", "ty", 0.0), ("cam", "tz", 30.0)],
    ];
    for (v, view) in views.iter().enumerate() {
        for (w, h) in [(160, 100), (320, 200), (640, 400)] {
            assert_matches(view, Screen { w, h }, 2, &format!("view {v}, {w}x{h}"));
        }
    }
}

#[test]
fn follows_edits() {
    assert_matches(&[("world", "edits", 32.0)], Screen { w: 160, h: 100 }, 12, "edits");
}
