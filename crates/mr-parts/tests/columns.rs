//! The column march (one call per screen column over a heightfield, each pixel written once)
//! against its reference: the reference walk over the voxel volume the same heightfield fills.
use std::fs;

use mr_core::{Graph, Image, Program, Screen};

const GRAPHS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs");
const SCREEN: Screen = Screen { w: 160, h: 100 };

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

/// Two frames of the image (the world arrives on the first).
fn frames(g: &Graph) -> Vec<Image> {
    let mut p = Program::compile(g, &mr_parts::library()).unwrap_or_else(|e| panic!("{e:?}"));
    (0..2).map(|_| p.frame(SCREEN).into_iter().find(|(n, _)| n == "image").unwrap().1).collect()
}

/// The share of pixels equal to the reference, worst of both frames.
fn share(knobs: &[(&str, &str, f64)]) -> f64 {
    let reference = frames(&set(&graph("columns-reference.graph"), knobs));
    let images = frames(&set(&graph("columns.graph"), knobs));
    images.iter().zip(&reference).map(|(a, b)| a.matching(b)).fold(1.0, f64::min)
}

/// Level cameras (looking down and up by lens shift, high and low), both ways of treating
/// tilted cameras: exactly the reference.
#[test]
fn level_columns_match_reference() {
    let views: [&[(&str, &str, f64)]; 2] =
        [&[], &[("cam", "x", 30.0), ("cam", "y", 2.5), ("cam", "z", -6.0), ("cam", "ty", 2.5), ("cam", "shift", 0.2)]];
    for (v, view) in views.iter().enumerate() {
        for tilt in [0.0, 1.0] {
            let knobs: Vec<_> = view.iter().copied().chain([("march", "tilt", tilt)]).collect();
            let s = share(&knobs);
            assert_eq!(s, 1.0, "view {v}, tilt {tilt}: {:.3} % equal", 100.0 * s);
        }
    }
}

/// A camera looking down by turning (its screen columns converge): projected, the image is
/// the classic approximation, close to the reference but not equal.
#[test]
fn tilted_camera_projected_is_close() {
    let s = share(&[("cam", "ty", 4.0), ("cam", "shift", 0.0), ("march", "tilt", 1.0)]);
    eprintln!("tilted camera, projected: {:.3} % equal", 100.0 * s);
    assert!(s > 0.5 && s < 1.0, "{:.3} % equal", 100.0 * s);
}

/// The same camera with tilted cameras refused: the march says why.
#[test]
#[should_panic(expected = "is not in the vertical plane of its screen column")]
fn tilted_camera_refused_when_exact() {
    share(&[("cam", "ty", 4.0), ("cam", "shift", 0.0)]);
}
