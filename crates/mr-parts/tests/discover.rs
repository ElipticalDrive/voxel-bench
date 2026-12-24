//! Work that creates work: quadtree discovery, whose tiles come back to it round by round over
//! an iterated edge, against the spine's reference, for several seed tile sizes (one pixel: no
//! round after the first), views and a world edited every frame; on the CPU and with the
//! rounds on the GPU (skipped where `gpu` cannot be opened).
use mr_testing::{graph, images, knobbed};

const SCREEN: [u32; 2] = [160, 100];

/// The frames of discovery on the CPU and the GPU each equal the spine reference's, `count` of
/// them, the graphs given `knobs` (nodes not in a graph left out) and the world fed `world`.
fn assert_equal(knobs: &[(&str, &str, f64)], world: &[(&str, &str, f64)], count: usize) {
    let frames = |name: &str| images(&knobbed(&graph(name), knobs), world, SCREEN, count).unwrap_or_default();
    let reference = frames("spine walk=brute_walk");
    for name in ["discover", "discover store.place=gpu walk.place=gpu disc.place=gpu shade.place=gpu"] {
        for (k, (a, b)) in frames(name).iter().zip(&reference).enumerate() {
            assert_eq!(a.matching(b), 1.0, "{name}, frame {k}, knobs {knobs:?}, world {world:?}");
        }
    }
}

#[test]
fn discovery_matches_the_reference() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let views: [&[(&str, &str, f64)]; 3] = [
        &[],
        &[("view", "x", 40.0), ("view", "y", 6.0), ("view", "z", 45.0)],
        // Looking away from the world: nothing in sight, no round after the first.
        &[("view", "tx", -100.0), ("view", "ty", 20.0), ("view", "tz", -100.0)],
    ];
    for view in views {
        for size in [1.0, 7.0, 64.0, 1000.0] {
            let mut knobs = view.to_vec();
            knobs.push(("seed", "size", size));
            assert_equal(&knobs, &[], 2);
        }
    }
}

#[test]
fn discovery_follows_world_edits() {
    assert_equal(&[], &[("world", "edits", 24.0)], 6);
}

