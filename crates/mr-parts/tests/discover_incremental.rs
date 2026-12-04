//! Incremental discovery (discover-incremental.graph) counted, not timed: over a still camera
//! the picture against the spine reference's frame by frame (the share of pixels equal printed;
//! the pixels left differing are the faces no corner ray met: lossy by design), the rays a frame
//! casts at most (four per tile asked, every round's tiles counted) against its pixels, and
//! after edits of the world and a move of the camera the picture following the reference's.
use mr_testing::{Framed, graph, outputs_at, unopened};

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

/// A frame's image, the rays it cast at most (its tiles' corners: seeds and every round's
/// children) and its faces kept.
struct Frame {
    image: Image,
    rays: usize,
    faces: usize,
}

fn program(g: &Graph, world: &[(&str, f64)]) -> Option<Fed> {
    let mut p = match Program::compile(g, &mr_parts::library()).map(Fed::new) {
        Ok(p) => p,
        Err(e) if unopened(&e) => {
            eprintln!("SKIPPED: {e:?}");
            return None;
        }
        Err(e) => panic!("{e:?}"),
    };
    for &(setting, value) in world {
        p.feeder.set("world", setting, value).unwrap();
    }
    Some(p)
}

fn run(p: &mut Fed) -> Frame {
    let out = outputs_at(p, SCREEN).unwrap();
    let items = |name: &str, words: usize| out.iter().find(|o| o.name == name).map_or(0, |o| o.words.len() / words);
    // A tile's distinct corner pixels: the rays it casts at most (fewer where cut to what the
    // camera sees of the volume; a pixel of an accepted tile beside its face's square would cast
    // one more, which a pinhole camera never leaves).
    let corners = |name: &str| {
        let words = out.iter().find(|o| o.name == name).map_or(&[][..], |o| &o.words[..]);
        words.chunks(4).map(|t| (t[2] - t[0]).min(2) as usize * (t[3] - t[1]).min(2) as usize).sum::<usize>()
    };
    let image = mr_parts::images(&out, Some(SCREEN)).into_iter().find(|(n, _)| n == "image").unwrap().1;
    Frame { image, rays: corners("seeds") + corners("children"), faces: items("faces", 7) }
}

/// Frames of the incremental graph and of the reference side by side, `change` applied to both
/// graphs' programs before each frame: per frame the share of pixels equal, the rays at most and
/// the faces kept.
fn compare(name: &str, view: &[(&str, &str, f64)], world: &[(&str, f64)], count: usize, mut change: impl FnMut(usize, &mut Fed)) -> Vec<(f64, usize, usize)> {
    let Some(mut a) = program(&set(&graph(name), view), world) else { return vec![] };
    let mut r = program(&set(&graph("spine-reference.graph"), view), world).unwrap();
    println!("{name}:");
    (0..count)
        .map(|k| {
            change(k, &mut a);
            change(k, &mut r);
            let (f, want) = (run(&mut a), run(&mut r));
            let share = f.image.matching(&want.image);
            let rays = f.rays;
            println!("frame {k}: {:.4} of pixels equal, rays at most {rays} of {} pixels, {} faces kept", share, SCREEN[0] * SCREEN[1], f.faces);
            (share, rays, f.faces)
        })
        .collect()
}

/// One run in phases, both graphs given the same: still (frames 0-7), the camera moved at frame
/// 8 and still after, the world edited every frame from frame 16 (24 cells a frame; setting it
/// restarts the world, whose whole is given again as changes), the edits stopped at frame 22 (a
/// restart again) and still to frame 29.
fn phases(name: &str) -> Vec<(f64, usize, usize)> {
    compare(name, &[], &[], 30, |k, p| match k {
        8 => {
            p.program().set_input_field("view", "x", 40.0).unwrap();
            p.program().set_input_field("view", "z", 45.0).unwrap();
        }
        16 => p.feeder.set("world", "edits", 24.0).unwrap(),
        22 => p.feeder.set("world", "edits", 0.0).unwrap(),
        _ => {}
    })
}

#[test]
fn rays_fall_to_a_small_share_and_the_picture_follows() {
    let _keep = mr_core::Keep::new();
    for name in ["discover-incremental.graph", "discover-incremental-gpu.graph"] {
        let frames = phases(name);
        if frames.is_empty() {
            continue;
        }
        let pixels = (SCREEN[0] * SCREEN[1]) as f64;
        let share = |k: usize| frames[k].1 as f64 / pixels;
        // Each phase's first frame asks every block (a first view, a move, a restarted world).
        for k in [0, 8, 16, 22] {
            assert!(share(k) > 0.3, "{name}, frame {k}: {}", share(k));
        }
        // Still, after two frames: the blocks asked in turn (one in `period`, 8) bound it, about
        // the first frame's share over the period.
        for k in (2..8).chain(10..16).chain(24..30) {
            assert!(share(k) <= 0.15, "{name}, frame {k}: rays at most {} of the pixels", share(k));
        }
        for (k, &(equal, _, _)) in frames.iter().enumerate() {
            assert!(equal >= 0.99, "{name}, frame {k}: {equal} of the pixels equal");
        }
    }
}
