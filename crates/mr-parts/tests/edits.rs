//! Whole structures fed world edits: the world source changes cells every frame after the first,
//! and each structure that keeps a structure from the changes (a storage, faces, the top surface)
//! gives each frame the same image wherever its nodes run, and, where a knob builds the structure
//! afresh every frame, the image it gives patching it. The structures themselves are checked
//! against their types' references over sampled changes by the component checks
//! (`tests/references.rs`); a structure is configured only by its nodes' knobs, as a user would.
use mr_testing::{structure, images, node_mut};

use mr_parts::image::Image;
use mr_core::BuiltStructure;

const SCREEN: [u32; 2] = [160, 100];
const FRAMES: usize = 4;
const EDITS: f64 = 24.0;

/// `FRAMES` frames of the image with `EDITS` edits a frame of the world fed to it, or `None`
/// where the structure's devices cannot be opened.
fn frames(g: &BuiltStructure) -> Option<Vec<Image>> {
    images(g, &[("world", "edits", EDITS)], SCREEN, FRAMES)
}

/// Asserts every frame of each of `others` (one structure, otherwise placed or set) equals `g`'s,
/// all with the same edits, which `g`'s frames show.
fn same(g: &BuiltStructure, others: &[(&str, BuiltStructure)]) {
    let want = frames(g).expect("on the CPU");
    assert!(want[1].matching(&want[FRAMES - 1]) < 0.99, "the edits left the image as it was");
    for (what, other) in others {
        let Some(images) = frames(other) else { continue };
        for (f, (a, b)) in images.iter().zip(&want).enumerate() {
            assert_eq!(a.matching(b), 1.0, "{what}, frame {f}: {:.3} % of pixels equal", 100.0 * a.matching(b));
        }
    }
}

/// `names`' structures by name.
fn named<'a>(names: &[&'a str]) -> Vec<(&'a str, BuiltStructure)> {
    names.iter().map(|n| (*n, structure(n))).collect()
}

/// The spine's storage on the CPU walked on the GPU (the GPU's copy of the storage given only
/// the words the edits change), and all of it on the GPU.
#[test]
fn spines_follow_edits_wherever_they_run() {
    same(&structure("spine"), &named(&["spine walk.place=gpu prim.place=gpu shade.place=gpu", "spine cam.place=gpu store.place=gpu walk.place=gpu prim.place=gpu shade.place=gpu"]));
}

/// The exposed faces patched, rasterised on the GPU; and found afresh every frame (a knob the
/// component checks do not vary).
#[test]
fn faces_follow_edits_wherever_they_run_and_patched_as_rebuilt() {
    let mut rebuilt = structure("faces.rs");
    node_mut(&mut rebuilt, "exposed").knobs.push(("update".into(), 0.0));
    same(&structure("faces.rs"), &[named(&["faces raster.place=gpu shade.place=gpu"]), vec![("faces, rebuilt", rebuilt)]].concat());
}

/// The top surface patched, marched by column and by pixel, on the CPU and the GPU; and found
/// afresh every frame.
#[test]
fn top_surface_follows_edits_wherever_it_runs_and_patched_as_rebuilt() {
    for (name, on_gpu) in [("columns", "columns march.place=gpu shade.place=gpu"), ("heights", "heights walk.place=gpu prim.place=gpu shade.place=gpu")] {
        let mut rebuilt = structure(name);
        node_mut(&mut rebuilt, "surface").knobs.push(("update".into(), 0.0));
        same(&structure(name), &[named(&[on_gpu]), vec![("the surface rebuilt", rebuilt)]].concat());
    }
}
