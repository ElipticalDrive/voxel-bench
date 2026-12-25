//! Incremental discovery (discover-incremental) counted, not timed: the rays a frame casts at
//! most (four per tile asked, every round's tiles counted) against its pixels, over a still
//! camera, a move of it and edits of the world, on the CPU and on the GPU, the picture following
//! each change and settling after it; and the pole its corner rays miss where the tiles' grid
//! stands still, found where it moves (what no corner ray met is lossy by design).
use mr_testing::{Framed, structure, knobbed, outputs_at, unopened};

use mr_parts::{Fed, image::Image};
use mr_core::BuiltStructure;

const SCREEN: [u32; 2] = [160, 100];

/// A frame's image, the rays it cast at most (its tiles' corners: seeds and every round's
/// children) and its faces kept.
struct Frame {
    image: Image,
    rays: usize,
    faces: usize,
}

fn program(g: &BuiltStructure) -> Option<Fed> {
    match mr_testing::compile_feeding(g, &mr_parts::library(), Default::default()).map(mr_testing::fed) {
        Ok(p) => Some(p),
        Err(e) if unopened(&e) => {
            eprintln!("SKIPPED: {e:?}");
            None
        }
        Err(e) => panic!("{e:?}"),
    }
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
    Frame { image, rays: corners("seeds") + corners("children"), faces: items("kept", 7) }
}

/// `g` with what its nodes `disc`, `holes` and `kept` give observed as outputs `children`,
/// `seeds` and `kept` (each node's output wired to the node named after the arrow in the structure:
/// the discoverer's back to itself, the blocks' to the discoverer, the kept set's to the raster).
fn observed(mut g: BuiltStructure) -> BuiltStructure {
    for (name, node, to) in [("children", "disc", "disc"), ("seeds", "holes", "disc"), ("kept", "kept", "raster")] {
        let from = g.edges.iter().find(|e| e.from.node == node && e.to.node == to).map(|e| e.from.clone());
        g.outputs.push((name.into(), from.expect("the node and its edge")));
    }
    g
}

/// One run in phases: still (frames 0-7), the camera moved at frame 8 and still after, the world
/// edited every frame from frame 16 (24 cells a frame; setting it restarts the world, whose whole
/// is given again as changes), the edits stopped at frame 22 (a restart again) and still to frame
/// 29. Empty where its device cannot be opened.
fn phases(name: &str) -> Vec<Frame> {
    let Some(mut p) = program(&observed(structure(name))) else { return vec![] };
    println!("{name}:");
    (0..30)
        .map(|k| {
            match k {
                8 => {
                    p.program().set_input_field("view", "x", 40.0).unwrap();
                    p.program().set_input_field("view", "z", 45.0).unwrap();
                }
                16 => p.feeder.set("world", "edits", 24.0).unwrap(),
                22 => p.feeder.set("world", "edits", 0.0).unwrap(),
                _ => {}
            }
            let f = run(&mut p);
            println!("frame {k}: rays at most {} of {} pixels, {} faces kept", f.rays, SCREEN[0] * SCREEN[1], f.faces);
            f
        })
        .collect()
}

#[test]
fn rays_fall_to_a_small_share_and_the_picture_follows() {
    let _keep = mr_core::Keep::new();
    for name in ["discover-incremental", "discover-incremental-gpu"] {
        let frames = phases(name);
        if frames.is_empty() {
            continue;
        }
        let pixels = (SCREEN[0] * SCREEN[1]) as f64;
        let share = |k: usize| frames[k].rays as f64 / pixels;
        // Each phase's first frame asks every block (a first view, a move, a restarted world).
        for k in [0, 8, 16, 22] {
            assert!(share(k) > 0.3, "{name}, frame {k}: {}", share(k));
        }
        // Still, after two frames: the blocks asked in turn (one in `period`, 8) bound it, about
        // the first frame's share over the period.
        for k in (2..8).chain(10..16).chain(24..30) {
            assert!(share(k) <= 0.15, "{name}, frame {k}: rays at most {} of the pixels", share(k));
        }
        // The picture follows each change at once and then all but stands.
        let alike = |a: usize, b: usize| frames[a].image.matching(&frames[b].image);
        assert!(alike(7, 8) < 0.9 && alike(16, 21) < 1.0, "{name}: moved {}, edited {}", alike(7, 8), alike(16, 21));
        for (first, last) in [(0, 7), (8, 15), (22, 29)] {
            assert!(alike(first, last) >= 0.99, "{name}, frames {first} to {last}: {} of the pixels equal", alike(first, last));
        }
    }
}

/// Structure `name` with its world input replaced by a planted one: a pole one cell thick (x 0..1,
/// y 0..12, z 0..1) and a strip far below it (x -40..41, y -20, z 0) widening the volume's bounds
/// around the pole, seen from 60 cells away (eye x 2: the unshifted grid's corners pass beside
/// the pole), `knobs` set.
fn planted(name: &str, knobs: &[(&str, &str, f64)]) -> BuiltStructure {
    let mut g = mr_testing::structure(name);
    g.nodes.insert(0, mr_testing::node_of("cells", "stated_cells"));
    for e in g.edges.iter_mut().filter(|e| e.from.node == "world" && e.to.port == "changes") {
        e.from = mr_testing::end("cells.changes");
    }
    let pole = [("a_x0", 0.0), ("a_y0", 0.0), ("a_z0", 0.0), ("a_x1", 1.0), ("a_y1", 12.0), ("a_z1", 1.0), ("a_material", 3.0)];
    let strip = [("b_x0", -40.0), ("b_y0", -20.0), ("b_z0", 0.0), ("b_x1", 41.0), ("b_y1", -19.0), ("b_z1", 1.0), ("b_material", 5.0)];
    let view = [("x", 2.0), ("y", 5.0), ("z", -60.0), ("tx", 2.0), ("ty", 5.0), ("tz", 0.0)];
    let mut all: Vec<(&str, &str, f64)> = pole.iter().chain(&strip).map(|&(k, v)| ("cells", k, v)).collect();
    all.extend(view.iter().map(|&(k, v)| ("view", k, v)));
    all.extend_from_slice(knobs);
    g = knobbed(&g, &all);
    g
}

/// Of each of `count` frames of `name` (planted, `knobs`), the pixels showing something other than
/// the sky's rows: those differing from the same frame of the world without the pole.
fn pole_pixels(name: &str, knobs: &[(&str, &str, f64)], count: usize) -> Vec<usize> {
    let none = [&[("cells", "a_y1", 0.0)], knobs].concat();
    let mut with = program(&planted(name, knobs)).unwrap();
    let mut without = program(&planted(name, &none)).unwrap();
    (0..count)
        .map(|_| {
            let (a, b) = (run(&mut with), run(&mut without));
            a.image.rgb.iter().zip(&b.image.rgb).filter(|(x, y)| x != y).count()
        })
        .collect()
}

/// A still camera, an all-miss tile accepted up to 4 pixels a side (`sky` = 4): without jitter
/// the pole's pixels between the corners stay missed (the lossy case, counted); with jitter the
/// grid moves each turn of 8 frames and as many of the pole's pixels are found as with every
/// all-miss tile asked down to its pixels (`sky` = 1), and stay.
#[test]
fn jitter_finds_a_thin_pole_between_corners() {
    let _keep = mr_core::Keep::new();
    let name = "discover-incremental";
    let seen = |sky: f64, jitter: f64, count: usize| pole_pixels(name, &[("disc", "sky", sky), ("holes", "jitter", jitter)], count);
    let whole = *seen(1.0, 0.0, 2).last().unwrap();
    let (fixed, moving) = (seen(4.0, 0.0, 48), seen(4.0, 1.0, 48));
    println!("the pole's pixels: {whole}; without jitter, found per frame: {fixed:?}");
    println!("with jitter: {moving:?}");
    assert!(whole > 0 && fixed.iter().all(|&d| d < whole), "without jitter the pole is found: {fixed:?} of {whole}");
    let k = moving.iter().position(|&d| d == whole).expect("with jitter the whole pole is found");
    println!("with jitter all found from frame {k}");
    assert!(k <= 24, "within three turns of the grid: frame {k}");
    assert!(moving[k..].iter().all(|&d| d == whole), "{moving:?}");
}
