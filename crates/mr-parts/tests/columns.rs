//! Whole graphs over a heightfield, judged by their images against the reference graph: the
//! reference walk over the voxel volume the same heightfield fills. The column march (one call
//! per screen column, each pixel written once) is exact only for level cameras, the region it
//! states for its exact mode (the component checks, `tests/references.rs`, sample it there);
//! here whole images over views and both ways of treating tilted cameras. The other graphs
//! are smoke runs, their components checked against their types' references by the
//! component checks.
use mr_testing::{frame, graph, unopened};

use mr_parts::image::Image;
use mr_core::{Builds, Graph, Options, Program};
use mr_core::structure::Structure;
use mr_testing::built;

const SCREEN: [u32; 2] = [160, 100];

fn set(g: &Graph, knobs: &[(&str, &str, f64)]) -> Graph {
    let mut g = g.clone();
    for &(node, knob, value) in knobs {
        if let Some(n) = g.nodes.iter_mut().find(|n| n.id == node) {
            n.knobs.push((knob.into(), value));
        } else if let Some(i) = g.inputs.iter_mut().find(|i| i.name == node) {
            i.fields.push((knob.into(), value));
        }
    }
    g
}

/// Two frames of the image (the world arrives on the first), or `None` where the graph's
/// devices cannot be opened.
fn frames(g: &Graph) -> Option<Vec<Image>> {
    let mut p = match Program::compile(g, &mr_parts::library()).map(mr_testing::fed) {
        Ok(p) => p,
        Err(e) if unopened(&e) => {
            eprintln!("SKIPPED: {e:?}");
            return None;
        }
        Err(e) => panic!("{e:?}"),
    };
    Some(
        (0..2)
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

/// The share of pixels of graph `name` equal to graph `against`, worst of both frames.
fn share_of(name: &str, against: &str, knobs: &[(&str, &str, f64)]) -> Option<f64> {
    let reference = frames(&set(&graph(against), knobs))?;
    let images = frames(&set(&graph(name), knobs))?;
    Some(
        images
            .iter()
            .zip(&reference)
            .map(|(a, b)| a.matching(b))
            .fold(1.0, f64::min),
    )
}

fn share(knobs: &[(&str, &str, f64)]) -> f64 {
    share_of("columns", "columns-reference", knobs).unwrap()
}

/// Level cameras (looking down and up by lens shift, high and low), both ways of treating
/// tilted cameras: exactly the reference.
#[test]
fn level_columns_match_reference() {
    level_columns_of("columns");
}

/// The same with the march and shading on the GPU (skipped where `gpu` cannot be opened).
#[test]
fn level_columns_on_the_gpu_match_reference() {
    level_columns_of("columns-gpu");
}

fn level_columns_of(name: &str) {
    let views: [&[(&str, &str, f64)]; 2] = [
        &[],
        &[
            ("view", "x", 30.0),
            ("view", "y", 2.5),
            ("view", "z", -6.0),
            ("view", "ty", 2.5),
            ("view", "shift", 0.2),
        ],
    ];
    for (v, view) in views.iter().enumerate() {
        for tilt in [0.0, 1.0] {
            let knobs: Vec<_> = view
                .iter()
                .copied()
                .chain([("march", "tilt", tilt)])
                .collect();
            let Some(s) = share_of(name, "columns-reference", &knobs) else {
                return;
            };
            assert_eq!(
                s,
                1.0,
                "{name}, view {v}, tilt {tilt}: {:.3} % equal",
                100.0 * s
            );
        }
    }
}

/// An output with no rows, with no columns and with neither, in both ways of treating tilted
/// cameras, on the CPU and on the GPU (skipped where `gpu` cannot be opened): an image of no
/// pixels, and at a size with pixels the image is again that of a program never run at none.
#[test]
fn an_output_of_no_pixels_is_an_image_of_none() {
    for name in ["columns", "columns-gpu"] {
        for tilt in [0.0, 1.0] {
            let g = set(&graph(name), &[("march", "tilt", tilt)]);
            let Some(whole) = frames(&g) else { break };
            let mut p = Program::compile(&g, &mr_parts::library()).map(mr_testing::fed).unwrap();
            for size in [[5, 0], [0, 5], [0, 0]] {
                let out = frame(&mut p, size).unwrap_or_else(|f| panic!("{name}, tilt {tilt}, {size:?}: {f}"));
                assert!(out.iter().all(|(_, i)| i.rgb.is_empty()), "{name}, tilt {tilt}, {size:?}: pixels");
            }
            let out = frame(&mut p, SCREEN).unwrap_or_else(|f| panic!("{name}, tilt {tilt}: {f}"));
            let image = &out.iter().find(|(n, _)| n == "image").unwrap().1;
            assert_eq!(whole[1].matching(image), 1.0, "{name}, tilt {tilt}");
        }
    }
}

/// A tilted camera projected on the GPU: the same image as on the CPU.
#[test]
fn tilted_camera_projected_on_the_gpu() {
    let projected = [("view", "ty", 4.0), ("view", "shift", 0.0), ("march", "tilt", 1.0)];
    let Some(s) = share_of("columns-gpu", "columns", &projected) else {
        return;
    };
    assert_eq!(s, 1.0, "projected: {:.3} % equal to the CPU", 100.0 * s);
}

/// The march's `chunk` knob (pixels of a column walked together on the GPU) is set: its image
/// is the CPU's at chunks of 1 pixel (every pixel walked alone), of 7 (a column's pixels
/// split unevenly) and of 0 (taken as 1), as at the default of 32.
#[test]
fn chunks_of_the_gpu_march_change_nothing_in_the_image() {
    for chunk in [1.0, 7.0, 0.0, 32.0] {
        let Some(s) = share_of("columns-gpu", "columns", &[("march", "chunk", chunk)]) else {
            return;
        };
        assert_eq!(s, 1.0, "chunk {chunk}: {:.3} % equal to the CPU", 100.0 * s);
    }
}

/// A camera looking down by turning (its screen columns converge): projected, the image is
/// the classic approximation, close to the reference but not equal.
#[test]
fn tilted_camera_projected_is_close() {
    let s = share(&[
        ("view", "ty", 4.0),
        ("view", "shift", 0.0),
        ("march", "tilt", 1.0),
    ]);
    eprintln!("tilted camera, projected: {:.3} % equal", 100.0 * s);
    assert!(s > 0.5 && s < 1.0, "{:.3} % equal", 100.0 * s);
}

/// The same camera in exact mode, outside the region it accepts, on the CPU and on the GPU
/// (skipped where `gpu` cannot be opened), unfused and fused (the fused code built before the
/// first frame): refused openly, the frame failing with a failure naming the march and
/// `refused: ` with the same reason on both APIs (apart from the column's number), never an
/// image; the graph compiled anew with its level camera runs.
#[test]
fn tilted_camera_refused_when_exact() {
    let unfused = Options { fuse: false, ..Options::default() };
    let fused = Options { builds: Builds::Wait, ..Options::default() };
    let mut reasons = vec![];
    for name in ["columns", "columns-gpu"] {
        let mut first = None;
        for options in [unfused, fused] {
            let tilted = set(&graph(name), &[("view", "ty", 4.0), ("view", "shift", 0.0)]);
            let mut p = match Program::compile_with(&tilted, &mr_parts::library(), options).map(mr_testing::fed) {
                Ok(p) => p,
                Err(e) if unopened(&e) => {
                    eprintln!("SKIPPED: {e:?}");
                    continue;
                }
                Err(e) => panic!("{e:?}"),
            };
            assert!(p.building().is_empty() && p.build_failures().is_empty());
            let failure = frame(&mut p, SCREEN).expect_err(&format!("{name}: a tilted camera gave an image in exact mode"));
            eprintln!("{name}, fuse {}: {failure}", options.fuse);
            assert!(
                failure.at.starts_with("march")
                    && failure.reason.starts_with("refused: ")
                    && failure.reason.contains("not in one vertical plane"),
                "{name}: {failure}"
            );
            assert_eq!(frame(&mut p, SCREEN).err().as_ref(), Some(&failure), "{name}: the program did not stay failed");
            // Which refused column is named is not fixed (the GPU's calls run at once).
            let said = (failure.at, failure.reason.replace(|c: char| c.is_ascii_digit(), ""));
            assert_eq!(first.get_or_insert_with(|| said.clone()), &said, "{name}: fused refuses differently");
            reasons.push(said.1);

            let mut level = Program::compile_with(&graph(name), &mr_parts::library(), options).map(mr_testing::fed).unwrap();
            frame(&mut level, SCREEN).unwrap_or_else(|f| panic!("{name}, level camera: {f}"));
        }
    }
    // The CPU's and the GPU's reason: the same text apart from the column's number.
    reasons.dedup();
    assert!(reasons.len() == 1, "the APIs refuse differently: {reasons:?}");
}

/// How far off its plane a ray may be is the knob `in_plane`, on the CPU and on the GPU (skipped
/// where `gpu` cannot be opened): a camera tilted a little (looking down 0.2 cells) is refused at
/// the knob's default, taken at 0.1, and a camera tilted more is refused there too.
#[test]
fn a_slightly_tilted_camera_is_taken_by_a_wider_tolerance() {
    for name in ["columns", "columns-gpu"] {
        let tilted = |by: f64, knobs: &[(&str, &str, f64)]| {
            let view = [("view", "ty", 20.0 - by), ("view", "shift", 0.0)];
            let g = set(&graph(name), &[&view, knobs].concat());
            match Program::compile(&g, &mr_parts::library()).map(mr_testing::fed) {
                Ok(mut p) => Some(frame(&mut p, SCREEN).map(|_| ()).map_err(|f| f.reason)),
                Err(e) if unopened(&e) => None,
                Err(e) => panic!("{e:?}"),
            }
        };
        let wide = [("march", "in_plane", 0.1)];
        let Some(refused) = tilted(0.2, &[]) else {
            eprintln!("SKIPPED: {name}");
            continue;
        };
        assert!(refused.is_err_and(|e| e.starts_with("refused: ")), "{name}");
        assert_eq!(tilted(0.2, &wide), Some(Ok(())), "{name}");
        assert!(tilted(16.0, &wide).unwrap().is_err_and(|e| e.starts_with("refused: ")), "{name}");
    }
}

/// The volume the top surface fills, read on the GPU (by a walk compiled there, next to the
/// heightfield in the same node's code): the same image as the reference walk's on the CPU.
#[test]
fn filled_volume_on_the_gpu_matches_reference() {
    let Some(s) = share_of("columns-filled-gpu", "columns-reference", &[]) else {
        return;
    };
    assert_eq!(s, 1.0, "{:.3} % equal", 100.0 * s);
}

/// The per-pixel heightfield march (one ray per pixel, any camera), on the CPU and on the GPU
/// (skipped where `gpu` cannot be opened): the same image as the reference walk over the
/// volume the heightfield fills.
#[test]
fn heightfield_march_matches_reference() {
    for name in ["heights", "heights-gpu"] {
        let Some(s) = share_of(name, "columns-reference", &[]) else {
            return;
        };
        assert_eq!(s, 1.0, "{name}: {:.3} % equal", 100.0 * s);
    }
}


/// A tilted view (looking down at a slant, no lens shift), which the exact march refuses, made
/// level by the view input's knob `level`: the march is used on it over a world it was not
/// shown on (the library's first other than the tests' world), its image the reference's (the
/// same knob set there) on both frames.
#[test]
fn a_tilted_view_made_level_by_the_view_input_is_marched_as_the_reference() {
    let worlds = mr_parts::worlds();
    let other = worlds.iter().map(|w| w.0).find(|&w| w != mr_testing::tests_world()).unwrap();
    let knobs = [("view", "ty", 4.0), ("view", "shift", 0.0), ("view", "level", 1.0)];
    let run = |name: &str| -> Option<Vec<Image>> {
        let g = set(&graph(name), &knobs);
        let p = match Program::compile(&g, &mr_parts::library()) {
            Ok(p) => p,
            Err(e) if unopened(&e) => return None,
            Err(e) => panic!("{e:?}"),
        };
        let mut fed = mr_parts::Fed::with(p, other).unwrap();
        Some((0..2).map(|_| frame(&mut fed, SCREEN).unwrap().into_iter().find(|(n, _)| n == "image").unwrap().1).collect())
    };
    for name in ["columns", "columns-gpu"] {
        let (Some(images), Some(reference)) = (run(name), run("columns-reference")) else { continue };
        for (f, (a, b)) in images.iter().zip(&reference).enumerate() {
            assert_eq!(a.matching(b), 1.0, "{name} on {other}, frame {f}: {:.3} % equal", 100.0 * a.matching(b));
        }
    }
}

/// The view input's knob `level` makes arbitrary given views level: the target at the eye's
/// height, and a pinhole camera of the view handed on gives each screen column's rays in one
/// vertical plane (the region the exact march accepts, within its default tolerance).
#[test]
fn the_view_inputs_level_knob_hands_on_level_views_of_arbitrary_views() {
    let text = |s: &Structure| {
        let view = s.input("camera data")
            .named("view")
            .field("w", 9)
            .field("h", 7)
            .field("level", 1);
        let cam = s.node("pinhole_camera").named("cam");
        cam.read("view", view);
        let probe = s.node("ray_probe").named("probe");
        probe.read("camera", cam.out("camera"));
        probe.read("view", view);
        s.output(probe.out("rays"));
        s.output(view).named("given");
    };
    let g = built(text);
    let mut p = Program::compile(&g, &mr_parts::library()).unwrap();
    let mut seed = 0x9e37_79b9_u32;
    let mut next = |lo: f64, hi: f64| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        lo + (hi - lo) * f64::from(seed) / f64::from(u32::MAX)
    };
    for case in 0..64 {
        let view = [
            ("x", next(-50.0, 50.0)),
            ("y", next(-50.0, 50.0)),
            ("z", next(-50.0, 50.0)),
            ("tx", next(-50.0, 50.0)),
            ("ty", next(-50.0, 50.0)),
            ("tz", next(-50.0, 50.0)),
            ("fov", next(20.0, 100.0)),
            ("shift", next(-1.0, 1.0)),
        ];
        for (field, v) in view {
            p.set_input_field("view", field, v).unwrap();
        }
        let out = p.next_stored().unwrap();
        let words = |n: &str| out.iter().find(|o| o.0 == n).unwrap().1.clone();
        let given = words("given");
        assert_eq!(given[1], given[4], "case {case}: the target at the eye's height ({view:?})");
        let rays = words("rays");
        let f = |i: usize| f64::from(f32::from_bits(rays[i]));
        for c in 0..9 {
            let at = |y: usize| 6 * (y * 9 + c);
            let ground = (0..7).map(|y| [f(at(y) + 3), f(at(y) + 5)]).max_by(|a, b| a[0].hypot(a[1]).total_cmp(&b[0].hypot(b[1]))).unwrap();
            let len = ground[0].hypot(ground[1]);
            for y in 0..7 {
                let side = (f(at(y) + 3) * ground[1] - f(at(y) + 5) * ground[0]) / len;
                assert!(side.abs() <= 1e-4, "case {case}, column {c}, row {y}: {side} off the column's plane ({view:?})");
            }
        }
    }
}
