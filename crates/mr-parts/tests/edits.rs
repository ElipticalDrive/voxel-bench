//! Whole graphs fed world edits, judged at their ends only: the world source changes cells
//! every frame after the first, and each graph that keeps a structure from the changes
//! (storages, faces, the top surface), on the CPU and the GPU, gives each frame the image its
//! reference graph gives for the same edits. Smoke runs: the structures themselves are checked
//! against their types' references over sampled changes by the component checks
//! (`tests/references.rs`); a graph is configured only by its nodes' knobs, as a user would.
use std::fs;

use mr_parts::{Fed, image::Image};
use mr_core::{Graph, Program};

const GRAPHS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs");
const SCREEN: [u32; 2] = [160, 100];
const FRAMES: usize = 4;
const EDITS: f64 = 24.0;

fn graph(name: &str) -> Graph {
    Graph::parse(&fs::read_to_string(format!("{GRAPHS}/{name}")).unwrap()).unwrap()
}

/// `g` with these knobs set by node id.
fn set(g: &Graph, knobs: &[(&str, &str, f64)]) -> Graph {
    let mut g = g.clone();
    for &(node, knob, value) in knobs {
        let n = g.nodes.iter_mut().find(|n| n.id == node).unwrap();
        n.knobs.push((knob.into(), value));
    }
    g
}

/// `FRAMES` frames of the image with `EDITS` edits a frame of the world fed to it, or `None`
/// where the graph's devices cannot be opened.
fn frames(g: &Graph) -> Option<Vec<Image>> {
    let mut p = match Program::compile(g, &mr_parts::library()).map(Fed::new) {
        Ok(p) => p,
        Err(e) if e.iter().all(|e| e.reason.contains("cannot be opened")) => {
            eprintln!("SKIPPED: {e:?}");
            return None;
        }
        Err(e) => panic!("{e:?}"),
    };
    p.feeder.set("world", "edits", EDITS).unwrap();
    Some(
        (0..FRAMES)
            .map(|_| {
                frame(&mut p, SCREEN).unwrap()
                    .into_iter()
                    .find(|(n, _)| n == "image")
                    .unwrap()
                    .1
            })
            .collect(),
    )
}

/// Asserts every frame of `g` equals `reference`'s, both with the same edits.
fn assert_matches(g: &Graph, reference: &Graph, what: &str) {
    let Some(reference) = frames(reference) else {
        return;
    };
    let Some(images) = frames(g) else { return };
    for (f, (a, b)) in images.iter().zip(&reference).enumerate() {
        let share = a.matching(b);
        assert_eq!(
            share,
            1.0,
            "{what}, frame {f}: {:.3} % of pixels equal the reference",
            100.0 * share
        );
    }
}

/// The edits are seen: the last frame differs from the second.
#[test]
fn edits_change_the_image() {
    let images = frames(&set(&graph("spine-reference.graph"), &[])).unwrap();
    assert!(
        images[1].matching(&images[FRAMES - 1]) < 0.99,
        "the edits left the image as it was"
    );
}

/// The spine on the CPU, its storage on the CPU walked on the GPU (the GPU's copy of the
/// storage given only the words the edits change), and (the world emitted there too) all on
/// the GPU.
#[test]
fn spines_follow_edits() {
    let reference = set(&graph("spine-reference.graph"), &[]);
    for name in ["spine.graph", "spine-gpu.graph", "spine-all-gpu.graph"] {
        assert_matches(&set(&graph(name), &[]), &reference, name);
    }
}

/// The exposed faces patched, rasterised on the CPU and the GPU; and found afresh every frame
/// (a knob the component checks do not vary).
#[test]
fn faces_follow_edits() {
    let reference = set(&graph("spine-reference.graph"), &[]);
    for name in ["faces.graph", "faces-gpu.graph", "faces-hardware.graph"] {
        assert_matches(&set(&graph(name), &[]), &reference, name);
    }
    let rebuilt = set(&graph("faces.graph"), &[("exposed", "update", 0.0)]);
    assert_matches(&rebuilt, &reference, "faces.graph, rebuilt");
}

/// The top surface patched, marched by column and by pixel, CPU and GPU, against the reference
/// walk over the volume the surface fills, the surface rebuilt every frame there (a knob the
/// component checks do not vary).
#[test]
fn top_surface_follows_edits() {
    let reference = set(&graph("columns-reference.graph"), &[("surface", "update", 0.0)]);
    for name in [
        "columns.graph",
        "columns-gpu.graph",
        "heights.graph",
        "heights-gpu.graph",
    ] {
        assert_matches(&set(&graph(name), &[]), &reference, name);
    }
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
