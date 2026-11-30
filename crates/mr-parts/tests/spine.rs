//! The spine (camera and world, one voxel storage, a walk, primary rays, shading) against its
//! reference: the same graph with the brute-force reference walk. Every component of the
//! library that fits the spine's storage or walk node is swapped in and checked too, so a new
//! storage or walk is tested by adding its directory, with no change here.
use std::fs;

use mr_core::{Builds, Graph, Image, Options, Program, Screen};

const GRAPHS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs");
const SCREEN: Screen = Screen { w: 160, h: 100 };

fn graph(name: &str) -> Graph {
    Graph::parse(&fs::read_to_string(format!("{GRAPHS}/{name}")).unwrap()).unwrap()
}

/// Two frames of `g`'s image output (the world arrives on the first, nothing changes on the
/// second).
fn frames(g: &Graph) -> Vec<Image> {
    frames_with(g, Options::default())
}

fn frames_with(g: &Graph, options: Options) -> Vec<Image> {
    let mut p =
        Program::compile_with(g, &mr_parts::library(), options).unwrap_or_else(|e| panic!("{e:?}"));
    (0..2)
        .map(|_| {
            p.frame(SCREEN)
                .into_iter()
                .find(|(n, _)| n == "image")
                .unwrap()
                .1
        })
        .collect()
}

/// The spine's views: the default camera and a low one looking across the floor.
fn views(g: &Graph) -> Vec<Graph> {
    let mut low = g.clone();
    let cam = low.nodes.iter_mut().find(|n| n.id == "cam").unwrap();
    cam.knobs.extend([
        ("x".into(), 30.0),
        ("y".into(), 2.5),
        ("z".into(), -6.0),
        ("ty".into(), 6.0),
    ]);
    vec![g.clone(), low]
}

fn assert_matches(g: &Graph, what: &str) {
    assert_matches_with(g, what, Options::default());
}

fn assert_matches_with(g: &Graph, what: &str, options: Options) {
    for (v, (view, reference)) in views(g)
        .iter()
        .zip(views(&graph("spine-reference.graph")))
        .enumerate()
    {
        let reference = frames(&reference);
        for (f, image) in frames_with(view, options).iter().enumerate() {
            let share = image.matching(&reference[f]);
            assert_eq!(
                share,
                1.0,
                "{what}, view {v}, frame {f}: {:.3} % of pixels equal the reference",
                100.0 * share
            );
        }
    }
}

#[test]
fn spine_matches_reference() {
    assert_matches(&graph("spine.graph"), "spine.graph");
}

/// Another shape with the spine's answer: the world's faces scattered into the screen, the
/// nearest winning per pixel, fused (as the rules decide) and with fusion off.
#[test]
fn scattered_faces_match_reference() {
    let g = graph("faces.graph");
    assert_matches(&g, "faces.graph");
    assert_matches_with(
        &g,
        "faces.graph unfused",
        Options {
            fuse: false,
            ..Options::default()
        },
    );
}

/// The same with the raster and shading on the GPU, by compute and by the hardware rasteriser
/// (skipped where `gpu` cannot be opened).
#[test]
fn scattered_faces_on_the_gpu_match_reference() {
    for name in ["faces-gpu.graph", "faces-hardware.graph"] {
        let g = graph(name);
        if let Err(e) = Program::compile(&g, &mr_parts::library()) {
            assert!(
                e.iter().all(|e| e.reason.contains("cannot be opened")),
                "{e:?}"
            );
            eprintln!("SKIPPED: {e:?}");
            return;
        }
        assert_matches(&g, name);
        assert_matches_with(
            &g,
            &format!("{name} unfused"),
            Options {
                fuse: false,
                ..Options::default()
            },
        );
    }
}

#[test]
fn every_storage_and_walk_that_fits_matches_reference() {
    let lib = mr_parts::library();
    let spine = graph("spine.graph");
    for node in ["store", "walk"] {
        let mut fitted = 0;
        for (component, _) in &lib.components {
            let mut g = spine.clone();
            g.nodes.iter_mut().find(|n| n.id == node).unwrap().component = component.to_string();
            if Program::compile(&g, &lib).is_ok() {
                fitted += 1;
                assert_matches(&g, &format!("{component} as {node}"));
            }
        }
        assert!(fitted >= 1, "nothing fits {node}");
    }
}

/// Every placement of the nodes of the spine and of the faces graph in the default kernel and a
/// kernel on the device `gpu`, with every component that fits a node `store` or `raster` (in
/// either kernel): each valid one
/// matches the reference; an invalid one may only lack code for its back end, carry a type with
/// no stored form across back ends, or ask for what a back end does not run yet. Skipped,
/// saying so, where that device cannot be opened.
#[test]
fn every_placement_matches_reference() {
    let lib = mr_parts::library();
    if let Err(e) = Program::compile(&graph("spine-gpu.graph"), &lib) {
        assert!(
            e.iter().all(|e| e.reason.contains("cannot be opened")),
            "{e:?}"
        );
        eprintln!("SKIPPED: {e:?}");
        return;
    }
    for name in ["spine.graph", "faces.graph"] {
        let mut base = graph(name);
        base.kernels.push(("gpu".into(), vec!["gpu".into()]));
        let n = base.nodes.len();
        let (mut valid, mut lacking) = (0, 0);
        let variants: Vec<Graph> = match base
            .nodes
            .iter()
            .position(|n| n.id == "store" || n.id == "raster")
        {
            Some(at) => lib
                .components
                .iter()
                .map(|(c, _)| {
                    let mut g = base.clone();
                    g.nodes[at].component = c.to_string();
                    g
                })
                .filter(|g| {
                    let mut on_gpu = g.clone();
                    on_gpu.nodes[at].kernel = Some("gpu".into());
                    Program::compile(g, &lib).is_ok() || Program::compile(&on_gpu, &lib).is_ok()
                })
                .collect(),
            None => vec![base],
        };
        for (variant, mask) in variants
            .iter()
            .flat_map(|g| (0..1u32 << n).map(move |m| (g, m)))
        {
            let mut g = variant.clone();
            for (i, node) in g.nodes.iter_mut().enumerate() {
                node.kernel = (mask >> i & 1 == 1).then(|| "gpu".into());
            }
            let on_gpu: Vec<String> = g
                .nodes
                .iter()
                .filter(|n| n.kernel.is_some())
                .map(|n| format!("{} ({})", n.id, n.component))
                .collect();
            match Program::compile(&g, &lib) {
                Ok(_) => {
                    valid += 1;
                    assert_matches(&g, &format!("{name} on the GPU: {on_gpu:?}"));
                }
                Err(errs) => {
                    lacking += 1;
                    for e in errs {
                        assert!(
                            (e.reason.contains("and has no `") && e.reason.ends_with("` code"))
                                || e.reason.contains("has no stored form to cross")
                                || e.reason.contains("cannot take its words back")
                                || e.reason.starts_with("not yet"),
                            "{name} on the GPU: {on_gpu:?}: {e}"
                        );
                    }
                }
            }
        }
        eprintln!(
            "{name}: {valid} placements valid and matching, {lacking} lacking code or a stored form"
        );
        assert!(valid >= 2, "{name}");
    }
}

/// Nodes split across both devices of a kernel of two (each device running a share of the
/// rows), every other node on one of them, with every storage that fits: each valid graph
/// matches the reference; an invalid one may only be split where its work is not per pixel,
/// lack code or a stored form, or ask for what is not run yet. Skipped where `gpu` cannot be
/// opened.
#[test]
fn nodes_split_across_devices_match_reference() {
    let lib = mr_parts::library();
    if let Err(e) = Program::compile(&graph("spine-gpu.graph"), &lib) {
        assert!(
            e.iter().all(|e| e.reason.contains("cannot be opened")),
            "{e:?}"
        );
        eprintln!("SKIPPED: {e:?}");
        return;
    }
    let mut spine = graph("spine.graph");
    spine
        .kernels
        .push(("both".into(), vec!["cpu".into(), "gpu".into()]));
    let n = spine.nodes.len();
    let (mut valid, mut refused) = (0, 0);
    for (c, _) in &lib.components {
        let mut g = spine.clone();
        g.nodes
            .iter_mut()
            .find(|n| n.id == "store")
            .unwrap()
            .component = c.to_string();
        if Program::compile(&g, &lib).is_err() {
            continue;
        }
        for (split, rest) in (0..1u32 << n).flat_map(|m| [(m, "cpu"), (m, "gpu")]) {
            let mut g = g.clone();
            for (i, node) in g.nodes.iter_mut().enumerate() {
                node.kernel = Some("both".into());
                node.on = match split >> i & 1 {
                    1 => vec!["cpu".into(), "gpu".into()],
                    _ => vec![rest.into()],
                };
            }
            let what: Vec<String> = g
                .nodes
                .iter()
                .map(|n| format!("{} on {:?}", n.id, n.on))
                .collect();
            match Program::compile(&g, &lib) {
                Ok(_) => {
                    valid += 1;
                    assert_matches(&g, &format!("{c} as store: {what:?}"));
                }
                Err(errs) => {
                    refused += 1;
                    for e in errs {
                        assert!(
                            e.reason.starts_with("is split across devices, and")
                                || (e.reason.contains("and has no `")
                                    && e.reason.ends_with("` code"))
                                || e.reason.contains("has no stored form")
                                || e.reason.contains("cannot take its words back")
                                || e.reason.starts_with("not yet"),
                            "{c} as store: {what:?}: {e}"
                        );
                    }
                }
            }
        }
    }
    eprintln!("{valid} split placements valid and matching, {refused} refused");
    assert!(valid >= 4);
}

/// A node may choose its API; one no device of its kernel supports is refused for that alone.
/// Every API the library has is tried on the walk, in the default kernel.
#[test]
fn a_node_chooses_its_api_and_is_refused_only_for_want_of_a_device() {
    let lib = mr_parts::library();
    let spine = graph("spine.graph");
    for (api, _) in &lib.apis {
        let mut g = spine.clone();
        g.nodes.iter_mut().find(|n| n.id == "walk").unwrap().api = Some(api.to_string());
        match Program::compile(&g, &lib) {
            Ok(_) => assert_matches(&g, &format!("walk in {api}")),
            Err(e) => {
                assert_eq!(e.len(), 1, "{e:?}");
                assert_eq!(e[0].at, "walk");
                assert!(
                    e[0].reason
                        .starts_with(&format!("no device of its kernel supports API `{api}`")),
                    "{e:?}"
                );
            }
        }
    }
}

/// The whole spine in a kernel on `gpu`, with every storage that fits: its calls run as one
/// unit driven from the device, so a frame where nothing outgrows its room waits for the device
/// once, checking the unit's end and reading the image back together (growing costs waits of
/// its own); the images match the reference. Skipped where `gpu` cannot be opened.
#[test]
fn a_kernel_on_one_device_drives_itself() {
    let lib = mr_parts::library();
    if let Err(e) = Program::compile(&graph("spine-gpu.graph"), &lib) {
        assert!(
            e.iter().all(|e| e.reason.contains("cannot be opened")),
            "{e:?}"
        );
        eprintln!("SKIPPED: {e:?}");
        return;
    }
    let mut spine = graph("spine.graph");
    spine.kernels.push(("gpu".into(), vec!["gpu".into()]));
    spine
        .nodes
        .iter_mut()
        .for_each(|n| n.kernel = Some("gpu".into()));
    let mut tried = 0;
    for (c, _) in &lib.components {
        let mut g = spine.clone();
        g.nodes
            .iter_mut()
            .find(|n| n.id == "store")
            .unwrap()
            .component = c.to_string();
        // The fused form from the first frame: no frames of the dynamic form or checks.
        let wait = Options {
            builds: Builds::Wait,
            ..Options::default()
        };
        let Ok(mut p) = Program::compile_with(&g, &lib, wait) else {
            continue;
        };
        tried += 1;
        let waits: Vec<usize> = (0..3).map(|_| (p.frame(SCREEN), p.waits()).1).collect();
        eprintln!("store {c}: waits per frame {waits:?}");
        assert!(
            waits[1..].iter().all(|&w| w == 1),
            "store {c}: waits per frame {waits:?}"
        );
        assert_matches(&g, &format!("store {c}, all in one kernel on the GPU"));
    }
    assert!(tried >= 2, "{tried} storages fit");
}

#[test]
fn knobs_change_live() {
    let lib = mr_parts::library();
    let low = [("x", 30.0), ("y", 2.5), ("z", -6.0), ("ty", 6.0)];
    let reference = &frames(&views(&graph("spine-reference.graph"))[1])[1];
    let mut all_gpu = graph("spine.graph");
    all_gpu.kernels.push(("gpu".into(), vec!["gpu".into()]));
    all_gpu
        .nodes
        .iter_mut()
        .for_each(|n| n.kernel = Some("gpu".into()));
    for (what, g) in [
        ("spine.graph", graph("spine.graph")),
        ("all on the GPU", all_gpu),
    ] {
        let mut p = match Program::compile(&g, &lib) {
            Ok(p) => p,
            Err(e) if e.iter().all(|e| e.reason.contains("cannot be opened")) => {
                eprintln!("SKIPPED {what}: {e:?}");
                continue;
            }
            Err(e) => panic!("{what}: {e:?}"),
        };
        p.frame(SCREEN);
        for (k, v) in low {
            p.set_knob("cam", k, v).unwrap();
        }
        let image = p
            .frame(SCREEN)
            .into_iter()
            .find(|(n, _)| n == "image")
            .unwrap()
            .1;
        assert_eq!(image.matching(reference), 1.0, "{what}: camera moved live");
        // A knob whose value the world's code holds: rebuilt, and the program still runs.
        p.set_knob("world", "size", 40.0).unwrap();
        p.frame(SCREEN);
        assert!(p.set_knob("cam", "nope", 1.0).is_err() && p.set_knob("nobody", "x", 1.0).is_err());
    }
}

/// Fusion off and on give the same images (here equal to the reference), and on a back end
/// whose API fuses (the CPU's, by a build of its own, and the GPU's), primary rays are computed
/// inside the shading call instead of being stored and read.
#[test]
fn fusion_off_and_on_agree() {
    let lib = mr_parts::library();
    let mut all_gpu = graph("spine.graph");
    all_gpu.kernels.push(("gpu".into(), vec!["gpu".into()]));
    all_gpu
        .nodes
        .iter_mut()
        .for_each(|n| n.kernel = Some("gpu".into()));
    let cases = [
        ("spine.graph", graph("spine.graph"), true),
        ("spine-gpu.graph", graph("spine-gpu.graph"), true),
        ("all on the GPU", all_gpu, true),
    ];
    for (what, g, fuses) in cases {
        let off = Options {
            fuse: false,
            ..Options::default()
        };
        let wait = Options {
            builds: Builds::Wait,
            ..Options::default()
        };
        let (fused, unfused) = match (
            Program::compile_with(&g, &lib, wait),
            Program::compile_with(&g, &lib, off),
        ) {
            (Ok(a), Ok(b)) => (a.calls(), b.calls()),
            (Err(e), _) if e.iter().all(|e| e.reason.contains("cannot be opened")) => {
                eprintln!("SKIPPED {what}: {e:?}");
                continue;
            }
            (a, b) => panic!("{what}: {:?} {:?}", a.err(), b.err()),
        };
        eprintln!("{what}: fused {fused:?}, unfused {unfused:?}");
        assert!(unfused.contains(&"prim.hits".to_string()), "{what}");
        assert_eq!(
            !fused.contains(&"prim.hits".to_string()),
            fuses,
            "{what}: {fused:?}"
        );
        assert_eq!(fused.len() + fuses as usize, unfused.len(), "{what}");
        // Built in the background (the default): the dynamic form runs until the fused one is
        // built, compared with it on one frame (shown), and swapped in; a knob changed
        // meanwhile builds it again with the new value. With no check it swaps at once.
        let low = &views(&graph("spine-reference.graph"))[1];
        let low_reference = frames(low);
        let mut images = vec![];
        for checks in [1, 0] {
            let options = Options {
                swap_checks: checks,
                ..Options::default()
            };
            let mut p = Program::compile_with(&g, &lib, options).unwrap();
            assert_eq!(
                (p.calls(), p.building()),
                (unfused.clone(), fuses),
                "{what}"
            );
            for f in 0..2 {
                for (k, v) in &low.nodes.iter().find(|n| n.id == "cam").unwrap().knobs {
                    p.set_knob("cam", k, *v).unwrap();
                }
                if f == 1 {
                    p.finish_builds();
                    let swapped = if checks == 0 {
                        fused.clone()
                    } else {
                        unfused.clone()
                    };
                    assert_eq!(p.calls(), swapped, "{what}, {checks} checks");
                    assert!(
                        p.build_failures().is_empty(),
                        "{what}: {:?}",
                        p.build_failures()
                    );
                }
                images.push(
                    p.frame(SCREEN)
                        .into_iter()
                        .find(|(n, _)| n == "image")
                        .unwrap()
                        .1,
                );
            }
            assert_eq!(
                (p.calls(), p.building()),
                (fused.clone(), false),
                "{what}, {checks} checks"
            );
            let shown: Vec<_> = p
                .swap_checks()
                .iter()
                .map(|c| (c.function.as_str(), c.frames, c.equal.clone()))
                .collect();
            let expected = if checks == 0 {
                vec![]
            } else {
                vec![("shade.colour", 1, Ok(1.0))]
            };
            assert_eq!(shown, expected, "{what}");
        }
        let low_reference = [low_reference.clone(), low_reference].concat();
        for (f, image) in images.iter().enumerate() {
            assert_eq!(
                image.matching(&low_reference[f]),
                1.0,
                "{what}, built in the background, frame {} of run {}",
                f % 2,
                f / 2
            );
        }
        for (view, reference) in views(&g).iter().zip(views(&graph("spine-reference.graph"))) {
            let reference = frames(&reference);
            let (a, b) = (frames(view), frames_with(view, off));
            for f in 0..2 {
                assert_eq!(
                    a[f].matching(&b[f]),
                    1.0,
                    "{what}, frame {f}: fused against unfused"
                );
                assert_eq!(
                    a[f].matching(&reference[f]),
                    1.0,
                    "{what}, frame {f}: against the reference"
                );
            }
        }
    }
}

/// The graph decides fusion per edge: `apart` keeps an edge stored where the rule would fuse
/// it, `fuse` is refused with the rule's reason where it cannot be, and on an edge carrying an
/// open function; fusion off ignores the marks. Every edge's outcome is shown.
#[test]
fn the_graph_marks_fusion_per_edge() {
    use mr_core::EdgeHow;
    let lib = mr_parts::library();
    let marked = |name: &str, edge_to: &str, mark: bool| {
        let mut g = graph(name);
        g.edges
            .iter_mut()
            .find(|e| e.to.to_string() == edge_to)
            .unwrap()
            .fuse = Some(mark);
        g
    };
    let how = |p: &Program, edge_to: &str| {
        p.edges()
            .iter()
            .find(|e| e.edge.ends_with(edge_to))
            .unwrap()
            .how
            .clone()
    };
    // On the CPU the rule fuses (built together); `apart` keeps it stored.
    let p = Program::compile(&graph("spine.graph"), &lib).unwrap();
    assert_eq!(how(&p, "shade.hits"), EdgeHow::Fused);
    let p = Program::compile(&marked("spine.graph", "shade.hits", false), &lib).unwrap();
    assert_eq!(
        how(&p, "shade.hits"),
        EdgeHow::Stored("marked `apart`".into())
    );
    let refused = Program::compile(&marked("spine.graph", "prim.camera", false), &lib)
        .err()
        .unwrap();
    assert!(
        refused.iter().any(|e| e.reason.contains("open function")),
        "{refused:?}"
    );
    let p = Program::compile(&graph("spine.graph"), &lib).unwrap();
    assert_eq!(how(&p, "prim.camera"), EdgeHow::Called);
    let off = Options {
        fuse: false,
        ..Options::default()
    };
    let p = Program::compile_with(&marked("spine.graph", "shade.hits", true), &lib, off).unwrap();
    assert_eq!(
        how(&p, "shade.hits"),
        EdgeHow::Stored("fusion is off".into())
    );
    // On the GPU the rule fuses; `apart` keeps it stored, `fuse` agrees.
    let p = match Program::compile(&graph("spine-gpu.graph"), &lib) {
        Ok(p) => p,
        Err(e) if e.iter().all(|e| e.reason.contains("cannot be opened")) => {
            return eprintln!("SKIPPED: {e:?}");
        }
        Err(e) => panic!("{e:?}"),
    };
    assert_eq!(
        (how(&p, "shade.hits"), how(&p, "prim.camera")),
        (EdgeHow::Fused, EdgeHow::CompiledIn)
    );
    let p = Program::compile(&marked("spine-gpu.graph", "shade.hits", true), &lib).unwrap();
    assert_eq!(how(&p, "shade.hits"), EdgeHow::Fused);
    let p = Program::compile(&marked("spine-gpu.graph", "shade.hits", false), &lib).unwrap();
    assert_eq!(
        how(&p, "shade.hits"),
        EdgeHow::Stored("marked `apart`".into())
    );
    assert!(
        p.calls().contains(&"prim.hits".to_string()),
        "{:?}",
        p.calls()
    );
    // Reader and writer on different back ends: `fuse` is refused with the rule's reason.
    let mut split = marked("spine-gpu.graph", "shade.hits", true);
    split
        .nodes
        .iter_mut()
        .find(|n| n.id == "shade")
        .unwrap()
        .kernel = None;
    let refused = Program::compile(&split, &lib).err().unwrap();
    assert!(
        refused
            .iter()
            .any(|e| e.reason.contains("marked `fuse`") && e.reason.contains("same one back end")),
        "{refused:?}"
    );
}
