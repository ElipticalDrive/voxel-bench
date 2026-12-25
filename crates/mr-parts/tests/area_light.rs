//! An area light in the list of lights: every technique of soft light (declaring `extent`, and
//! not lossy by design), found in the library, casts its rays across the light's square
//! (`lights::Shape`) as the reference judging it does, on the world of textured blocks (blocks at
//! x = 0, 2, 4) under one area light built here (no world ships one). One giving colours stands as
//! the shading itself; one giving something a shading reads (a light's share) stands beside each
//! shading reading it, against the same structure with its reference. Each is within the rounding
//! stated ([`Soft`]) on CPU and GPU, and the light's extent shows (the same light as a point at
//! its centre differs).
use mr_core::{Builds, BuiltStructure, Options, Program};
use mr_parts::Fed;
use mr_testing::unopened;
use mr_testing::{built, placed, shared, spine};

const SIDE: u32 = 48;
/// The light's strength in each colour.
const STRENGTH: f32 = 2.0;

/// The world's lights, as the input node of the world's member.
const LIGHTS: &str = "cells.lighting.lights";

/// The shading of a structure and, where that reads it from another node, what gives it its light.
type Pair = (&'static str, Option<&'static str>);

/// The structure shading by `shade`, given each light's share by `share` where there is one, the
/// one of them casting rays towards the lights with 16 per light, on the GPU where `gpu`, its
/// lights the world's lights set apart ([`LIGHTS`]); its view asks the lights' size (the feature
/// `extent`), without which each light is seen at its centre.
fn structure((shade, share): Pair, gpu: bool) -> BuiltStructure {
    built(|s| {
        let gpu = gpu.then(|| s.unit(&["gpu"]));
        let view = s.input("camera data").named("view").field("w", f64::from(SIDE)).field("h", f64::from(SIDE));
        let view = view.field("x", 3).field("y", 3).field("z", -1.5).field("tx", 2.5).field("ty", 0.8);
        let view = view.field("tz", 0.5).field("extent", 1);
        let cells = s.input("world").named("cells");
        let cam = s.node("pinhole_camera").named("cam");
        let store = s.node("dense_grid").named("store");
        let walk = placed(s.node("dda").named("walk"), gpu);
        let prim = placed(s.node("primary").named("prim"), gpu);
        let shade = placed(s.node(shade).named("shade"), gpu);
        spine(s, view, cells, [cam, store, walk, prim, shade]);
        shade.read("lights", cells);
        shade.read("camera", cam.out("camera"));
        let casts = match share {
            Some(share) => shared(s, share, gpu, view, cells, [cam, walk, prim, shade]),
            None => {
                shade.read("query", walk.out("query"));
                shade
            }
        };
        casts.knob("rays", 16);
    })
}

/// One light of `kind` in its stored form (kind; place; strength; angular size; the half-edges
/// u, v): at (6, 1.5, 0.5), of strength [`STRENGTH`], half-edges (0, 1, 0) and (0, 0, 1) (an
/// area: kind 2; a point at the area's centre: kind 0): the light from y = 0.5 to 2.5, its part
/// below y = 1 hidden from the blocks' tops by the blocks nearer to it.
fn lamp(kind: u32) -> Vec<u32> {
    let s = STRENGTH;
    let fs = [6.0, 1.5, 0.5, s, s, s, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    std::iter::once(kind).chain(fs.iter().map(|f: &f32| f.to_bits())).collect()
}

/// What `g` shows on the world of textured blocks under [`lamp`] of `kind`; `None` where the
/// device does not open.
fn image(g: &BuiltStructure, kind: u32) -> Option<Vec<[f32; 3]>> {
    let options = Options { builds: Builds::Wait, ..Options::default() };
    let p = match Program::compile_with(g, &mr_parts::library(), options) {
        Ok(p) => p,
        Err(e) if unopened(&e) => return None,
        Err(e) => panic!("{e:?}\n{g}"),
    };
    let mut p = Fed::with(p, mr_testing::pictured_by_side()).unwrap_or_else(|e| panic!("{e}"));
    mr_parts::set_size(&mut p, [SIDE, SIDE]).unwrap();
    p.feeder.feed(&mut p.program).unwrap_or_else(|e| panic!("{e}"));
    let element = p.program.input_element(LIGHTS).unwrap_or_else(|e| panic!("{e}: {:?}", p.program.inputs())).clone();
    p.program.set_input(LIGHTS, &element, lamp(kind)).unwrap_or_else(|e| panic!("{e}"));
    let f = p.program.next_values().unwrap_or_else(|e| panic!("{e}"));
    let words = f.into_iter().find(|o| o.name == "image").expect("image").words;
    Some(words.chunks(3).map(|c| [c[0], c[1], c[2]].map(f32::from_bits)).collect())
}

/// The most rounding steps between two images' colour components.
fn steps(a: &[[f32; 3]], b: &[[f32; 3]]) -> u64 {
    a.iter().flatten().zip(b.iter().flatten()).map(|(x, y)| mr_core::math::rounding_steps(*x, *y)).max().unwrap_or(0)
}

/// Rounding steps stated per API.
type Bounds = &'static [(&'static str, u64)];

/// The rounding steps `bounds` states for `api`; none stated, none allowed.
fn stated(bounds: Bounds, api: &str) -> u64 {
    bounds.iter().find(|b| b.0 == api).map_or(0, |b| b.1)
}

/// The most rounding steps a colour is off where a light's share in it is off by `k`. A step is
/// at most 2^-23 of a number and at least 2^-24 of it. So the share is off by at most 2k parts in
/// 2^24; the two products it goes through (with n . toward, with the light on the material) round
/// on both sides, 2 parts more each; the terms, none below 0, are summed exactly, which adds
/// none: 2k + 4 parts, as many steps at most, and one more as the sum is rounded. Equal shares
/// give equal colours.
fn carried(k: u64) -> u64 {
    if k == 0 { 0 } else { 2 * k + 5 }
}

/// A technique of soft light in a structure, and what it is held to: per API the structure on the
/// CPU it is compared with and the rounding steps allowed.
struct Soft {
    stands: Pair,
    held: [(&'static str, Pair, u64); 2],
}

/// The techniques of soft light: those declaring the feature `extent`, but those lossy by design.
/// One giving `colour` is held to its reference by what it states. One giving what shadings read is
/// held, in each such shading, on the CPU to the same shading given the reference's, so by what its
/// own steps make of a colour ([`carried`]) alone. On the GPU the shading rounds too, and what it
/// states is said against its own reference: there the pair is held to the pair of references, by
/// the sum of both.
fn soft() -> Vec<Soft> {
    let lib = mr_parts::library();
    let made = lib.made();
    let judged = |p: &mr_core::meta::Part| match p.component.loss {
        mr_core::Loss::Rounding(bounds) => {
            let policy = mr_core::check::policy(&lib, &p.component, None);
            Some((p.name, bounds, policy.unwrap_or_else(|| panic!("{}: no reference", p.name)).reference))
        }
        mr_core::Loss::Design => None,
        _ => panic!("{}: no rounding stated", p.name),
    };
    let compared = || made.parts.iter().filter(|p| p.meaning == Some(mr_core::Meaning::Compared));
    let colours = |c: &mr_core::Component| c.outputs.iter().any(|o| o.name == "colour");
    let extent = |c: &mr_core::Component| c.inputs.iter().flat_map(|p| p.features()).any(|f| f.name == "extent");
    let mut all = vec![];
    for p in compared().filter(|p| extent(&p.component)) {
        let Some((name, bounds, reference)) = judged(p) else { continue };
        if colours(&p.component) {
            let held = ["cpu", "gpu"].map(|api| (api, (reference, None), stated(bounds, api)));
            all.push(Soft { stands: (name, None), held });
            continue;
        }
        let reads = |c: &mr_core::Component| c.inputs.iter().any(|i| p.component.outputs.iter().any(|o| o.ty == i.ty));
        let shadings: Vec<_> = compared().filter(|s| colours(&s.component) && reads(&s.component)).filter_map(judged).collect();
        assert!(!shadings.is_empty(), "{name}: no shading reads what it gives");
        all.extend(shadings.into_iter().map(|(shade, own, truth)| Soft {
            stands: (shade, Some(name)),
            held: [
                ("cpu", (shade, Some(reference)), carried(stated(bounds, "cpu"))),
                ("gpu", (truth, Some(reference)), stated(own, "gpu") + carried(stated(bounds, "gpu"))),
            ],
        }));
    }
    all
}

/// Each technique of soft light within the rounding steps allowed of what it is held to on CPU
/// and GPU (where the device opens); the area differing from a point light at its centre.
#[test]
fn an_area_light_is_shaded_across_its_square_as_the_reference() {
    let _keep = mr_core::Keep::new();
    let techniques = soft();
    assert!(!techniques.is_empty(), "no technique of soft light");
    let differ = |a: &[[f32; 3]], b: &[[f32; 3]]| a.iter().zip(b).filter(|(a, b)| a != b).count();
    let truths: std::collections::BTreeSet<Pair> = techniques.iter().flat_map(|t| t.held.map(|h| h.1)).collect();
    let truths = truths.into_iter().map(|pair| {
        let [truth, point] = [2, 0].map(|kind| image(&structure(pair, false), kind).expect("the reference runs on the CPU"));
        let extent = differ(&truth, &point);
        let sky = truth.iter().filter(|c| **c == truth[0]).count();
        eprintln!("{pair:?}: area against point: {extent} of {} pixels differ ({sky} as the corner)", truth.len());
        assert!(extent > 0, "{pair:?}: the area shades as a point at its centre");
        (pair, truth)
    });
    let truths: std::collections::BTreeMap<Pair, Vec<[f32; 3]>> = truths.collect();
    for Soft { stands, held } in techniques {
        for (api, against, bound) in held {
            let Some(got) = image(&structure(stands, api == "gpu"), 2) else {
                eprintln!("{stands:?} {api}: no device, skipped");
                continue;
            };
            let truth = &truths[&against];
            let (n, s) = (differ(&got, truth), steps(&got, truth));
            eprintln!("{stands:?} {api}: {n} pixels differ, {s} steps (allowed {bound})");
            assert!(s <= bound, "{stands:?} {api} differs from {against:?} by {s} steps, {bound} allowed");
        }
    }
}
