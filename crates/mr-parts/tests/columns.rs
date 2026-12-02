//! Whole graphs over a heightfield, judged by their images against the reference graph: the
//! reference walk over the voxel volume the same heightfield fills. The column march (one call
//! per screen column, each pixel written once) is exact only for level cameras, the region it
//! states for its exact mode (the component checks, `tests/references.rs`, sample it there);
//! here whole images over views and both ways of treating tilted cameras. The other graphs
//! are smoke runs, their components checked against their types' references by the
//! component checks.
use std::fs;

use mr_parts::{Fed, image::Image};
use mr_core::{Builds, Graph, Options, Program};

const GRAPHS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs");
const SCREEN: [u32; 2] = [160, 100];

fn graph(name: &str) -> Graph {
    Graph::parse(&fs::read_to_string(format!("{GRAPHS}/{name}")).unwrap()).unwrap()
}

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
    let mut p = match Program::compile(g, &mr_parts::library()).map(Fed::new) {
        Ok(p) => p,
        Err(e) if e.iter().all(|e| e.reason.contains("cannot be opened")) => {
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
    share_of("columns.graph", "columns-reference.graph", knobs).unwrap()
}

/// Level cameras (looking down and up by lens shift, high and low), both ways of treating
/// tilted cameras: exactly the reference.
#[test]
fn level_columns_match_reference() {
    level_columns_of("columns.graph");
}

/// The same with the march and shading on the GPU (skipped where `gpu` cannot be opened).
#[test]
fn level_columns_on_the_gpu_match_reference() {
    level_columns_of("columns-gpu.graph");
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
            let Some(s) = share_of(name, "columns-reference.graph", &knobs) else {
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
    for name in ["columns.graph", "columns-gpu.graph"] {
        for tilt in [0.0, 1.0] {
            let g = set(&graph(name), &[("march", "tilt", tilt)]);
            let Some(whole) = frames(&g) else { break };
            let mut p = Program::compile(&g, &mr_parts::library()).map(Fed::new).unwrap();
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
    let Some(s) = share_of("columns-gpu.graph", "columns.graph", &projected) else {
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
        let Some(s) = share_of("columns-gpu.graph", "columns.graph", &[("march", "chunk", chunk)]) else {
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
    for name in ["columns.graph", "columns-gpu.graph"] {
        let mut first = None;
        for options in [unfused, fused] {
            let tilted = set(&graph(name), &[("view", "ty", 4.0), ("view", "shift", 0.0)]);
            let mut p = match Program::compile_with(&tilted, &mr_parts::library(), options).map(Fed::new) {
                Ok(p) => p,
                Err(e) if e.iter().all(|e| e.reason.contains("cannot be opened")) => {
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

            let mut level = Program::compile_with(&graph(name), &mr_parts::library(), options).map(Fed::new).unwrap();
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
    for name in ["columns.graph", "columns-gpu.graph"] {
        let tilted = |by: f64, knobs: &[(&str, &str, f64)]| {
            let view = [("view", "ty", 20.0 - by), ("view", "shift", 0.0)];
            let g = set(&graph(name), &[&view, knobs].concat());
            match Program::compile(&g, &mr_parts::library()).map(Fed::new) {
                Ok(mut p) => Some(frame(&mut p, SCREEN).map(|_| ()).map_err(|f| f.reason)),
                Err(e) if e.iter().all(|e| e.reason.contains("cannot be opened")) => None,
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
    let Some(s) = share_of("columns-filled-gpu.graph", "columns-reference.graph", &[]) else {
        return;
    };
    assert_eq!(s, 1.0, "{:.3} % equal", 100.0 * s);
}

/// The per-pixel heightfield march (one ray per pixel, any camera), on the CPU and on the GPU
/// (skipped where `gpu` cannot be opened): the same image as the reference walk over the
/// volume the heightfield fills.
#[test]
fn heightfield_march_matches_reference() {
    for name in ["heights.graph", "heights-gpu.graph"] {
        let Some(s) = share_of(name, "columns-reference.graph", &[]) else {
            return;
        };
        assert_eq!(s, 1.0, "{name}: {:.3} % equal", 100.0 * s);
    }
}

/// One frame of `p` at the frame size `s` (its size inputs set first): the outputs an observer
/// shows, as images.
#[allow(dead_code)]
fn frame(p: &mut Fed, s: [u32; 2]) -> Result<Vec<(String, Image)>, mr_core::Failure> {
    // A failed program refuses inputs; its frame says why.
    let _ = mr_parts::set_size(p, s);
    p.frame().map(|o| mr_parts::images(&o, Some(s)))
}

/// One frame of `p` at the frame size `s` (its size inputs set first): every output's words.
#[allow(dead_code)]
fn frame_stored(p: &mut Fed, s: [u32; 2]) -> Result<Vec<(String, Vec<u32>, mr_core::Stored)>, mr_core::Failure> {
    // A failed program refuses inputs; its frame says why.
    let _ = mr_parts::set_size(p, s);
    p.frame_stored()
}
