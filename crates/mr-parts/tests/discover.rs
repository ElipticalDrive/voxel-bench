//! Work that creates work: quadtree discovery, whose tiles come back to it round by round over
//! an iterated edge. The size of the seed tiles decides how many rounds a frame runs and never
//! what it shows: with tiles of one pixel nothing comes back, no round after the first, and
//! every other size gives that image, over views and a world edited every frame; on the CPU and
//! with the rounds on the GPU (skipped where `gpu` cannot be opened).
use mr_testing::{structure, images, knobbed};

const SCREEN: [u32; 2] = [160, 100];

/// `count` frames of discovery on the CPU and the GPU, at each of `sizes` of seed tiles, each
/// equal those on the CPU without a round after the first; the structures given `knobs`, the world
/// fed `world`.
fn assert_equal(sizes: &[f64], knobs: &[(&str, &str, f64)], world: &[(&str, &str, f64)], count: usize) {
    let frames = |name: &str, size: f64| images(&knobbed(&structure(name), &[knobs, &[("seed", "size", size)]].concat()), world, SCREEN, count);
    let once = frames("discover", 1.0).expect("on the CPU");
    for name in ["discover", "discover store.place=gpu walk.place=gpu disc.place=gpu shade.place=gpu"] {
        for &size in sizes {
            let Some(got) = frames(name, size) else { continue };
            for (k, (a, b)) in got.iter().zip(&once).enumerate() {
                assert_eq!(a.matching(b), 1.0, "{name}, frame {k}, tiles of {size}, knobs {knobs:?}, world {world:?}");
            }
        }
    }
}

#[test]
fn rounds_change_nothing_discovered() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let views: [&[(&str, &str, f64)]; 3] = [
        &[],
        &[("view", "x", 40.0), ("view", "y", 6.0), ("view", "z", 45.0)],
        // Looking away from the world: nothing in sight, no round after the first.
        &[("view", "tx", -100.0), ("view", "ty", 20.0), ("view", "tz", -100.0)],
    ];
    for view in views {
        assert_equal(&[1.0, 7.0, 64.0, 1000.0], view, &[], 2);
    }
}

#[test]
fn rounds_change_nothing_discovered_in_an_edited_world() {
    assert_equal(&[64.0], &[], &[("world", "edits", 24.0)], 6);
}
