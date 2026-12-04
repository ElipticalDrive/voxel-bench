//! Incremental discovery (discover-incremental.graph) counted, not timed: over a still camera
//! the picture against the spine reference's frame by frame (the share of pixels equal printed;
//! the pixels left differing are the faces no corner ray met: lossy by design), the rays a frame
//! casts at most (four per tile asked, every round's tiles counted) against its pixels, and
//! after edits of the world and a move of the camera the picture following the reference's.
use mr_testing::{Framed, graph, outputs_at};

use mr_parts::{Fed, image::Image};
use mr_core::{Graph, Program};

const SCREEN: [u32; 2] = [160, 100];

/// `g` with the knobs set on the inputs or nodes of these ids.
fn set(g: &Graph, knobs: &[(&str, &str, f64)]) -> Graph {
    let mut g = g.clone();
    for &(node, knob, value) in knobs {
        if let Some(n) = g.nodes.iter_mut().find(|n| n.id == node) {
            n.knobs.push((knob.into(), value));
        } else if let Some(i) = g.inputs.iter_mut().find(|i| i.name == node && i.name != "world") {
            i.fields.push((knob.into(), value));
        }
    }
    g
}

/// A frame's image, the tiles it asked (seeds and every round's children) and its faces kept.
struct Frame {
    image: Image,
    tiles: usize,
    faces: usize,
}

fn program(g: &Graph, world: &[(&str, f64)]) -> Fed {
    let mut p = Program::compile(g, &mr_parts::library()).map(Fed::new).unwrap();
    for &(setting, value) in world {
        p.feeder.set("world", setting, value).unwrap();
    }
    p
}

fn run(p: &mut Fed) -> Frame {
    let out = outputs_at(p, SCREEN).unwrap();
    let items = |name: &str, words: usize| out.iter().find(|o| o.name == name).map_or(0, |o| o.words.len() / words);
    let image = mr_parts::images(&out, Some(SCREEN)).into_iter().find(|(n, _)| n == "image").unwrap().1;
    Frame { image, tiles: items("seeds", 4) + items("children", 4), faces: items("faces", 7) }
}

/// Frames of the incremental graph and of the reference side by side, `change` applied to both
/// graphs' programs before each frame: per frame the share of pixels equal, the rays at most and
/// the faces kept.
fn compare(view: &[(&str, &str, f64)], world: &[(&str, f64)], count: usize, mut change: impl FnMut(usize, &mut Fed)) -> Vec<(f64, usize, usize)> {
    let mut a = program(&set(&graph("discover-incremental.graph"), view), world);
    let mut r = program(&set(&graph("spine-reference.graph"), view), world);
    (0..count)
        .map(|k| {
            change(k, &mut a);
            change(k, &mut r);
            let (f, want) = (run(&mut a), run(&mut r));
            let share = f.image.matching(&want.image);
            let rays = 4 * f.tiles;
            println!("frame {k}: {:.4} of pixels equal, rays at most {rays} of {} pixels, {} faces kept", share, SCREEN[0] * SCREEN[1], f.faces);
            (share, rays, f.faces)
        })
        .collect()
}

#[test]
fn still_camera_reaches_the_reference_but_for_missed_faces() {
    let _keep = mr_core::Keep::new();
    let frames = compare(&[("seed", "size", 16.0)], &[], 4, |_, _| {});
    for (k, &(share, rays, _)) in frames.iter().enumerate() {
        assert!(share >= 0.99, "frame {k}: {share}");
        assert!(rays < (SCREEN[0] * SCREEN[1]) as usize, "frame {k}: {rays} rays");
    }
    // A still camera: the same set every frame.
    assert!(frames.windows(2).all(|w| w[0].2 == w[1].2));
}

#[test]
fn the_set_follows_world_edits_and_a_camera_move() {
    let _keep = mr_core::Keep::new();
    let edits = compare(&[("seed", "size", 16.0)], &[("edits", 24.0)], 6, |_, _| {});
    for (k, &(share, _, _)) in edits.iter().enumerate() {
        assert!(share >= 0.99, "edits, frame {k}: {share}");
    }
    let moved = compare(&[("seed", "size", 16.0)], &[], 4, |k, p| {
        if k == 2 {
            p.program().set_input_field("view", "x", 40.0).unwrap();
            p.program().set_input_field("view", "z", 45.0).unwrap();
        }
    });
    for (k, &(share, _, _)) in moved.iter().enumerate() {
        assert!(share >= 0.99, "moved, frame {k}: {share}");
    }
}
