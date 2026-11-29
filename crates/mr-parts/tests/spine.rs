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

/// Every placement of the spine's nodes in the default kernel and a kernel on the device
/// `gpu`, with every storage that fits: each valid one matches the reference; an invalid one
/// may only lack code for its back end, carry a type with no stored form across back ends, or
/// ask for what a back end does not run yet. Skipped, saying so, where that device cannot be
/// opened.
#[test]
fn every_placement_matches_reference() {
    let lib = mr_parts::library();
    if let Err(e) = Program::compile(&graph("spine-gpu.graph"), &lib) {
        assert!(e.iter().all(|e| e.reason.contains("cannot be opened")), "{e:?}");
        eprintln!("SKIPPED: {e:?}");
        return;
    }
    let mut spine = graph("spine.graph");
    spine.kernels.push(("gpu".into(), vec!["gpu".into()]));
    let n = spine.nodes.len();
    let (mut valid, mut lacking) = (0, 0);
    let storages: Vec<Graph> = lib
        .components
        .iter()
        .map(|(c, _)| {
            let mut g = spine.clone();
            g.nodes.iter_mut().find(|n| n.id == "store").unwrap().component = c.to_string();
            g
        })
        .filter(|g| Program::compile(g, &lib).is_ok())
        .collect();
    for (spine, mask) in storages.iter().flat_map(|g| (0..1u32 << n).map(move |m| (g, m))) {
        let mut g = spine.clone();
        for (i, node) in g.nodes.iter_mut().enumerate() {
            node.kernel = (mask >> i & 1 == 1).then(|| "gpu".into());
        }
        let on_gpu: Vec<String> = g
            .nodes
            .iter()
            .filter(|n| n.kernel.is_some())
            .map(|n| format!("{} ({})", n.id, n.component))
            .collect();
        match Program::compile(&g, &lib) {
            Ok(_) => {
                valid += 1;
                assert_matches(&g, &format!("on the GPU: {on_gpu:?}"));
            }
            Err(errs) => {
                lacking += 1;
                for e in errs {
                    assert!(
                        e.reason.contains("has no `wgsl` code")
                            || e.reason.contains("has no stored form to cross")
                            || e.reason.starts_with("not yet"),
                        "on the GPU: {on_gpu:?}: {e}"
                    );
                }
            }
        }
    }
    eprintln!("{valid} placements valid and matching, {lacking} lacking code or a stored form");
    assert!(valid >= 2);
}

/// A node may choose its API; one no device of its kernel supports is refused for that alone.
/// Every API the library has is tried on the walk, in the default kernel.
#[test]
fn a_node_chooses_its_api_and_is_refused_only_for_want_of_a_device() {
    let lib = mr_parts::library();
    let spine = graph("spine.graph");
    for (api, _) in &lib.apis {
        let mut g = spine.clone();
        g.nodes.iter_mut().find(|n| n.id == "walk").unwrap().api = Some(api.to_string());
        match Program::compile(&g, &lib) {
            Ok(_) => assert_matches(&g, &format!("walk in {api}")),
            Err(e) => {
                assert_eq!(e.len(), 1, "{e:?}");
                assert_eq!(e[0].at, "walk");
                assert!(
                    e[0].reason.starts_with(&format!("no device of its kernel supports API `{api}`")),
                    "{e:?}"
                );
            }
        }
    }
}
