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

/// Two frames of the image (the world arrives on the first), or `None` where the graph's
/// devices cannot be opened.
fn frames(g: &Graph) -> Option<Vec<Image>> {
    let mut p = match Program::compile(g, &mr_parts::library()) {
        Ok(p) => p,
        Err(e) if e.iter().all(|e| e.reason.contains("cannot be opened")) => {
            eprintln!("SKIPPED: {e:?}");
            return None;
        }
        Err(e) => panic!("{e:?}"),
    };
    Some(
        (0..2)
            .map(|_| {
                p.frame(SCREEN)
                    .into_iter()
                    .find(|(n, _)| n == "image")
                    .unwrap()
                    .1
            })
            .collect(),
    )
}

/// The share of pixels of graph `name` equal to graph `against`, worst of both frames.
fn share_of(name: &str, against: &str, knobs: &[(&str, &str, f64)]) -> Option<f64> {
    let reference = frames(&set(&graph(against), knobs))?;
    let images = frames(&set(&graph(name), knobs))?;
    Some(
        images
            .iter()
            .zip(&reference)
            .map(|(a, b)| a.matching(b))
            .fold(1.0, f64::min),
    )
}

fn share(knobs: &[(&str, &str, f64)]) -> f64 {
    share_of("columns.graph", "columns-reference.graph", knobs).unwrap()
}

/// Level cameras (looking down and up by lens shift, high and low), both ways of treating
/// tilted cameras: exactly the reference.
#[test]
fn level_columns_match_reference() {
    level_columns_of("columns.graph");
}

/// The same with the march and shading on the GPU (skipped where `gpu` cannot be opened).
#[test]
fn level_columns_on_the_gpu_match_reference() {
    level_columns_of("columns-gpu.graph");
}

fn level_columns_of(name: &str) {
    let views: [&[(&str, &str, f64)]; 2] = [
        &[],
        &[
            ("cam", "x", 30.0),
            ("cam", "y", 2.5),
            ("cam", "z", -6.0),
            ("cam", "ty", 2.5),
            ("cam", "shift", 0.2),
        ],
    ];
    for (v, view) in views.iter().enumerate() {
        for tilt in [0.0, 1.0] {
            let knobs: Vec<_> = view
                .iter()
                .copied()
                .chain([("march", "tilt", tilt)])
                .collect();
            let Some(s) = share_of(name, "columns-reference.graph", &knobs) else {
                return;
            };
            assert_eq!(
                s,
                1.0,
                "{name}, view {v}, tilt {tilt}: {:.3} % equal",
                100.0 * s
            );
        }
    }
}

/// A tilted camera projected on the GPU: the same image as on the CPU; refused in exact mode
/// (a GPU call cannot stop): its columns are misses, so far from the reference.
#[test]
fn tilted_camera_on_the_gpu() {
    let tilted = [("cam", "ty", 4.0), ("cam", "shift", 0.0)];
    let projected: Vec<_> = tilted
        .iter()
        .copied()
        .chain([("march", "tilt", 1.0)])
        .collect();
    let Some(s) = share_of("columns-gpu.graph", "columns.graph", &projected) else {
        return;
    };
    assert_eq!(s, 1.0, "projected: {:.3} % equal to the CPU", 100.0 * s);
    let s = share_of("columns-gpu.graph", "columns-reference.graph", &tilted).unwrap();
    assert!(s < 0.9, "exact: {:.3} % equal to the reference", 100.0 * s);
}

/// A camera looking down by turning (its screen columns converge): projected, the image is
/// the classic approximation, close to the reference but not equal.
#[test]
fn tilted_camera_projected_is_close() {
    let s = share(&[
        ("cam", "ty", 4.0),
        ("cam", "shift", 0.0),
        ("march", "tilt", 1.0),
    ]);
    eprintln!("tilted camera, projected: {:.3} % equal", 100.0 * s);
    assert!(s > 0.5 && s < 1.0, "{:.3} % equal", 100.0 * s);
}

/// The same camera with tilted cameras refused: the march says why.
#[test]
#[should_panic(expected = "is not in the vertical plane of its screen column")]
fn tilted_camera_refused_when_exact() {
    share(&[("cam", "ty", 4.0), ("cam", "shift", 0.0)]);
}

/// The volume the top surface fills, read on the GPU (by a walk compiled there, next to the
/// heightfield in the same node's code): the same image as the reference walk's on the CPU.
#[test]
fn filled_volume_on_the_gpu_matches_reference() {
    for knobs in [
        &[][..],
        &[
            ("cam", "x", 30.0),
            ("cam", "y", 2.5),
            ("cam", "z", -6.0),
            ("cam", "ty", 2.5),
        ][..],
    ] {
        let Some(s) = share_of("columns-filled-gpu.graph", "columns-reference.graph", knobs) else {
            return;
        };
        assert_eq!(s, 1.0, "{knobs:?}: {:.3} % equal", 100.0 * s);
    }
}

/// The per-pixel heightfield march (one ray per pixel, any camera), on the CPU and on the GPU
/// (skipped where `gpu` cannot be opened): the same image as the reference walk over the
/// volume the heightfield fills, for level, tilted and low cameras.
#[test]
fn heightfield_march_matches_reference() {
    let views: [&[(&str, &str, f64)]; 3] = [
        &[],
        &[
            ("cam", "ty", 4.0),
            ("cam", "shift", 0.0),
            ("cam", "x", 30.0),
            ("cam", "y", 12.0),
        ],
        &[
            ("cam", "x", 30.0),
            ("cam", "y", 2.5),
            ("cam", "z", -6.0),
            ("cam", "ty", 2.5),
            ("cam", "shift", 0.2),
        ],
    ];
    for name in ["heights.graph", "heights-gpu.graph"] {
        for (v, view) in views.iter().enumerate() {
            let Some(s) = share_of(name, "columns-reference.graph", view) else {
                return;
            };
            assert_eq!(s, 1.0, "{name}, view {v}: {:.3} % equal", 100.0 * s);
        }
    }
}
