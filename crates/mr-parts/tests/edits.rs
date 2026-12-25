//! Whole structures fed world edits: the world source changes cells every frame after the first,
//! and each structure that keeps a structure from the changes (a storage, faces, the top surface)
//! gives each frame the same image wherever its nodes run, and, where a knob builds the structure
//! afresh every frame, the image it gives patching it. The structures themselves are checked
//! against their types' references over sampled changes by the component checks
//! (`tests/references.rs`); a structure is configured only by its nodes' knobs, as a user would.
//! And lists of edits the caller sets one after another before a run all reach the world, read
//! as they are set or over an asynchronous edge.
use mr_testing::{edge_mut, structure, images, node_mut};

use mr_parts::image::Image;
use mr_core::{BuiltStructure, Options, Program};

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

/// Two blocks placed by two lists of edits set before one run both stand, the later list deciding
/// a cell both set: the image is that of one list of all three, and not that of either alone.
#[test]
fn two_lists_of_edits_set_before_one_run_both_arrive() {
    let near = structure("spine");
    // The edits waiting on an asynchronous edge for the storage to take them.
    let mut waiting = near.clone();
    edge_mut(&mut waiting, "world", "store.changes").asynchronous = true;
    // Per edit its cell and the material it is set to, a wall where the camera looks.
    let block = |x: u32, material: u32| {
        (0..6).flat_map(move |a| (0..6).map(move |b| [x + a, 1 + b, 16, material])).collect::<Vec<_>>()
    };
    let (left, right) = (block(8, 1), [block(18, 2), vec![[8, 1, 16, 0]]].concat());
    for (what, g) in [("the caller's part", &near), ("over an asynchronous edge", &waiting)] {
        let shown = |lists: &[&[[u32; 4]]]| {
            let options = Options { deterministic: true, ..Options::default() };
            let mut p = Program::compile_with(g, &mr_parts::library(), options).unwrap_or_else(|e| panic!("{what}: {e:?}"));
            mr_parts::set_size(&mut p, SCREEN).unwrap();
            // The world's materials and lights as fed, its cells those of `lists` alone.
            let (cells, others): (Vec<_>, Vec<_>) = mr_testing::feeder(&p.inputs()).values().into_iter().partition(|(_, e, _)| e.ty == "world changes");
            others.into_iter().for_each(|(name, element, words)| p.set_input(&name, &element, words).unwrap());
            let (name, element, _) = &cells[0];
            for list in lists {
                p.set_input(name, element, list.concat()).unwrap();
            }
            (0..FRAMES).map(|_| p.next_values().unwrap()[0].words.clone()).last()
        };
        let both = shown(&[&left, &right]);
        // The cell taken away again where it first was, as the join puts it.
        let mut all = left.clone();
        all[0][3] = 0;
        all.extend(&right[..right.len() - 1]);
        assert!(both == shown(&[&all]), "{what}: two lists show what one of all their edits does");
        assert!(both != shown(&[&left]) && both != shown(&[&right]), "{what}: each list shows");
    }
}
