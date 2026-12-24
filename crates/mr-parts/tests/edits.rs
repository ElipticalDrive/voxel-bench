//! Whole graphs fed world edits, judged at their ends only: the world source changes cells
//! every frame after the first, and each graph that keeps a structure from the changes
//! (storages, faces, the top surface), on the CPU and the GPU, gives each frame the image its
//! reference graph gives for the same edits. Smoke runs: the structures themselves are checked
//! against their types' references over sampled changes by the component checks
//! (`tests/references.rs`); a graph is configured only by its nodes' knobs, as a user would.
use mr_testing::{graph, images, node_mut};

use mr_parts::image::Image;
use mr_core::Graph;

const SCREEN: [u32; 2] = [160, 100];
const FRAMES: usize = 4;
const EDITS: f64 = 24.0;

/// `FRAMES` frames of the image with `EDITS` edits a frame of the world fed to it, or `None`
/// where the graph's devices cannot be opened.
fn frames(g: &Graph) -> Option<Vec<Image>> {
    images(g, &[("world", "edits", EDITS)], SCREEN, FRAMES)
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
    let images = frames(&graph("spine walk=brute_walk")).unwrap();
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
    let reference = graph("spine walk=brute_walk");
    for name in ["spine", "spine walk.place=gpu prim.place=gpu shade.place=gpu", "spine cam.place=gpu store.place=gpu walk.place=gpu prim.place=gpu shade.place=gpu"] {
        assert_matches(&graph(name), &reference, name);
    }
}

/// The exposed faces patched, rasterised on the CPU and the GPU; and found afresh every frame
/// (a knob the component checks do not vary).
#[test]
fn faces_follow_edits() {
    let reference = graph("spine walk=brute_walk");
    for name in ["faces.rs", "faces raster.place=gpu shade.place=gpu", "faces raster=hardware_face_raster raster.place=gpu shade.place=gpu"] {
        assert_matches(&graph(name), &reference, name);
    }
    let mut rebuilt = graph("faces.rs");
    node_mut(&mut rebuilt, "exposed").knobs.push(("update".into(), 0.0));
    assert_matches(&rebuilt, &reference, "faces, rebuilt");
}

/// The top surface patched, marched by column and by pixel, CPU and GPU, against the reference
/// derived from each graph ([`mr_parts::pipeline::reference_of`]), its surface the reference of
/// the top surface's type.
#[test]
fn top_surface_follows_edits() {
    for name in [
        "columns",
        "columns march.place=gpu shade.place=gpu",
        "heights",
        "heights walk.place=gpu prim.place=gpu shade.place=gpu",
    ] {
        let g = graph(name);
        let reference = mr_parts::pipeline::reference_of(&mr_parts::library(), &g).unwrap_or_else(|e| panic!("{e}"));
        assert_matches(&g, &reference, name);
    }
}

