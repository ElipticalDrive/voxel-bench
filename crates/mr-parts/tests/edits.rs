//! Structures updated from world edits: the world source changes cells every frame after the
//! first, and every structure kept from the changes (storages, faces, the top surface), on the
//! CPU and the GPU, gives each frame what its reference gives for the same edits.
use std::fs;

use mr_core::{Graph, Image, Program, Screen};

const GRAPHS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs");
const SCREEN: Screen = Screen { w: 160, h: 100 };
const FRAMES: usize = 8;
const EDITS: f64 = 24.0;

fn graph(name: &str) -> Graph {
    Graph::parse(&fs::read_to_string(format!("{GRAPHS}/{name}")).unwrap()).unwrap()
}

/// `g` with `EDITS` edits a frame and, if given, knob `update` on the node the world feeds.
fn set(g: &Graph, update: Option<f64>) -> Graph {
    let mut g = g.clone();
    let fed = g
        .edges
        .iter()
        .find(|e| e.from.node == "world")
        .map(|e| e.to.node.clone())
        .unwrap();
    for n in &mut g.nodes {
        if n.id == "world" {
            n.knobs.push(("edits".into(), EDITS));
        }
        if let (true, Some(u)) = (n.id == fed, update) {
            n.knobs.push(("update".into(), u));
        }
    }
    g
}

/// `FRAMES` frames of the image with edits, or `None` where the graph's devices cannot be opened.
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
        (0..FRAMES)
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
    let images = frames(&set(&graph("spine-reference.graph"), None)).unwrap();
    assert!(
        images[1].matching(&images[FRAMES - 1]) < 0.99,
        "the edits left the image as it was"
    );
}

/// Every storage that fits the spine, on the CPU and (the world emitted there too) on the GPU.
#[test]
fn storages_follow_edits() {
    let lib = mr_parts::library();
    let reference = set(&graph("spine-reference.graph"), None);
    for name in ["spine.graph", "spine-all-gpu.graph"] {
        let mut fitted = 0;
        for (component, _) in &lib.components {
            let mut g = set(&graph(name), None);
            g.nodes
                .iter_mut()
                .find(|n| n.id == "store")
                .unwrap()
                .component = component.to_string();
            if Program::compile(&g, &lib).is_ok() {
                fitted += 1;
                assert_matches(&g, &reference, &format!("{component} in {name}"));
            }
        }
        eprintln!("{name}: {fitted} storages");
    }
}

/// The exposed faces patched and rebuilt, rasterised on the CPU and the GPU.
#[test]
fn faces_follow_edits() {
    let reference = set(&graph("spine-reference.graph"), None);
    for name in ["faces.graph", "faces-gpu.graph", "faces-hardware.graph"] {
        for update in [0.0, 1.0] {
            let g = set(&graph(name), Some(update));
            assert_matches(&g, &reference, &format!("{name}, update {update}"));
        }
    }
}

/// The top surface patched equals it rebuilt on every change (the reference walk over the
/// rebuilt surface's filled volume), marched by column and by pixel, CPU and GPU.
#[test]
fn top_surface_follows_edits() {
    let reference = set(&graph("columns-reference.graph"), Some(0.0));
    for name in [
        "columns.graph",
        "columns-gpu.graph",
        "heights.graph",
        "heights-gpu.graph",
    ] {
        for update in [0.0, 1.0] {
            let g = set(&graph(name), Some(update));
            assert_matches(&g, &reference, &format!("{name}, update {update}"));
        }
    }
    let patched = set(&graph("columns-reference.graph"), None);
    assert_matches(&patched, &reference, "columns-reference.graph patched");
}
