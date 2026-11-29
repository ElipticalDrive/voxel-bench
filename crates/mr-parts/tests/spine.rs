//! The spine (camera and world, one voxel storage, a walk, primary rays, shading) against its
//! reference: the same graph with the brute-force reference walk. Every component of the
//! library that fits the spine's storage or walk node is swapped in and checked too, so a new
//! storage or walk is tested by adding its directory, with no change here.
use std::fs;

use mr_core::{Graph, Image, Program, Screen};

const GRAPHS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs");
const SCREEN: Screen = Screen { w: 160, h: 100 };

fn graph(name: &str) -> Graph {
    Graph::parse(&fs::read_to_string(format!("{GRAPHS}/{name}")).unwrap()).unwrap()
}

/// Two frames of `g`'s image output (the world arrives on the first, nothing changes on the
/// second).
fn frames(g: &Graph) -> Vec<Image> {
    let mut p = Program::compile(g, &mr_parts::library()).unwrap_or_else(|e| panic!("{e:?}"));
    (0..2)
        .map(|_| {
            p.frame(SCREEN)
                .into_iter()
                .find(|(n, _)| n == "image")
                .unwrap()
                .1
        })
        .collect()
}

/// The spine's views: the default camera and a low one looking across the floor.
fn views(g: &Graph) -> Vec<Graph> {
    let mut low = g.clone();
    let cam = low.nodes.iter_mut().find(|n| n.id == "cam").unwrap();
    cam.knobs.extend([
        ("x".into(), 30.0),
        ("y".into(), 2.5),
        ("z".into(), -6.0),
        ("ty".into(), 6.0),
    ]);
    vec![g.clone(), low]
}

fn assert_matches(g: &Graph, what: &str) {
    for (v, (view, reference)) in views(g)
        .iter()
        .zip(views(&graph("spine-reference.graph")))
        .enumerate()
    {
        let reference = frames(&reference);
        for (f, image) in frames(view).iter().enumerate() {
            let share = image.matching(&reference[f]);
            assert_eq!(
                share,
                1.0,
                "{what}, view {v}, frame {f}: {:.3} % of pixels equal the reference",
                100.0 * share
            );
        }
    }
}

#[test]
fn spine_matches_reference() {
    assert_matches(&graph("spine.graph"), "spine.graph");
}

#[test]
fn every_storage_and_walk_that_fits_matches_reference() {
    let lib = mr_parts::library();
    let spine = graph("spine.graph");
    for node in ["store", "walk"] {
        let mut fitted = 0;
        for (component, _) in &lib.components {
            let mut g = spine.clone();
            g.nodes.iter_mut().find(|n| n.id == node).unwrap().component = component.to_string();
            if Program::compile(&g, &lib).is_ok() {
                fitted += 1;
                assert_matches(&g, &format!("{component} as {node}"));
            }
        }
        assert!(fitted >= 1, "nothing fits {node}");
    }
}
