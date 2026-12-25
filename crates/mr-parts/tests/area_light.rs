//! An area light in the list of lights: every technique of soft light (declaring `extent`, and
//! not lossy by design)
//! casts its rays across the light's square (`lights::Shape`) as the reference judging it
//! does, on the world of textured blocks (blocks at x = 0, 2, 4) under one area light built here
//! (no world ships one): each technique within the rounding it states of the reference on CPU
//! and GPU, and the light's extent showing (the same light as a point at its centre differs).
use mr_core::{Builds, BuiltStructure, Options, Program};
use mr_parts::Fed;
use mr_testing::unopened;
use mr_testing::{built, placed, spine};

const SIDE: u32 = 48;
/// The light's strength in each colour.
const STRENGTH: f32 = 2.0;

/// The world's lights, as the input node of the world's member.
const LIGHTS: &str = "cells.lighting.lights";

/// The structure shading by `shade` with `rays` per light, on the GPU where `gpu`, its lights the
/// world's lights set apart ([`LIGHTS`]); its view asks the lights' size (the feature `extent`),
/// without which each light is seen at its centre.
fn structure(shade: &str, gpu: bool) -> BuiltStructure {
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
        let shade = placed(s.node(shade).named("shade"), gpu).knob("rays", 16);
        spine(s, view, cells, [cam, store, walk, prim, shade]);
        shade.read("lights", cells);
        shade.read("camera", cam.out("camera"));
        shade.read("query", walk.out("query"));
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

/// The techniques of soft light (the shadings, giving `colour`, that declare the feature `extent`), each with the rounding steps it states per API (but those
/// lossy by design, which state none) and the reference judging it.
fn soft() -> Vec<(&'static str, Bounds, &'static str)> {
    let lib = mr_parts::library();
    let extent = |c: &mr_core::Component| c.inputs.iter().flat_map(|p| p.features()).any(|f| f.name == "extent");
    let judge = |n: &str, c: &mr_core::Component| mr_core::check::policy(&lib, c, None).unwrap_or_else(|| panic!("{n}: no reference")).reference;
    let made = lib.made();
    let techniques = made.parts.iter().filter(|p| p.meaning == Some(mr_core::Meaning::Compared) && extent(&p.component));
    let techniques = techniques.filter(|p| p.component.outputs.iter().any(|o| o.name == "colour"));
    techniques
        .filter_map(|p| match p.component.loss {
            mr_core::Loss::Rounding(bounds) => Some((p.name, bounds, judge(p.name, &p.component))),
            mr_core::Loss::Design => None,
            _ => panic!("{}: no rounding stated", p.name),
        })
        .collect()
}

/// Each technique of soft light within the rounding steps it states of the reference on CPU and
/// GPU (where the device opens); the area differing from a point light at its centre.
#[test]
fn an_area_light_is_shaded_across_its_square_as_the_reference() {
    let _keep = mr_core::Keep::new();
    let techniques = soft();
    assert!(!techniques.is_empty(), "no technique of soft light");
    let differ = |a: &[[f32; 3]], b: &[[f32; 3]]| a.iter().zip(b).filter(|(a, b)| a != b).count();
    let mut references: Vec<&str> = techniques.iter().map(|t| t.2).collect();
    references.sort_unstable();
    references.dedup();
    let truths = references.into_iter().map(|reference| {
        let [truth, point] = [2, 0].map(|kind| image(&structure(reference, false), kind).expect("the reference runs on the CPU"));
        let extent = differ(&truth, &point);
        let sky = truth.iter().filter(|c| **c == truth[0]).count();
        eprintln!("{reference}: area against point: {extent} of {} pixels differ ({sky} as the corner)", truth.len());
        assert!(extent > 0, "{reference}: the area shades as a point at its centre");
        (reference, truth)
    });
    let truths: std::collections::BTreeMap<&str, Vec<[f32; 3]>> = truths.collect();
    for (name, bounds, reference) in techniques {
        let truth = &truths[reference];
        for (api, gpu) in [("cpu", false), ("gpu", true)] {
            let Some(got) = image(&structure(name, gpu), 2) else {
                eprintln!("{name} {api}: no device, skipped");
                continue;
            };
            let bound = bounds.iter().find(|b| b.0 == api).map_or(0, |b| b.1);
            let (n, s) = (differ(&got, truth), steps(&got, truth));
            eprintln!("{name} {api}: {n} pixels differ, {s} steps (stated {bound})");
            assert!(s <= bound, "{name} {api} differs from {reference} by {s} steps, {bound} stated");
        }
    }
}
