//! Every shading technique takes pictures: on the world of textured blocks, each technique that
//! turns a hit's material into a surface colour shades with textures on CPU and GPU, its knobs
//! set so that it shows what the shading type's reference shows, and agrees with the reference
//! (known texels at chosen pixels, every pixel alike but on a texel's edge); with its own knobs
//! at their defaults the pictures still change what it shows. Not requested by the view or no
//! pictures fed, the same image and the same sources built word for word, and nothing built
//! names the pictures or the place.
use mr_testing::unopened;

use mr_core::{Builds, Graph, Options, Program};
use mr_parts::Fed;
use mr_testing::recorded;

const SIDE: u32 = 33;
const MIDDLE: u32 = SIDE / 2;

/// The techniques newly textured, each with the knobs that make it show the reference's image.
const TECHNIQUES: &[&str] = &["fog density=0", "sky_shade fall=0", "absorbing_medium red=0 green=0 blue=0"];

/// A technique's name and its knobs.
fn named(t: &str) -> (&str, &str) {
    t.split_once(' ').unwrap_or((t, ""))
}

/// The world of textured blocks (blocks at x = 0, 2, 4 of materials 1, 2, 3): the one world
/// whose pictures differ by side.
fn world() -> &'static str {
    mr_testing::pictured_by_side()
}

/// The world's inputs and the shading by `shade` (or the reference's), pictures fed when
/// `pictures`, the eye at `eye` looking at `at`; the view requesting lighting, and textures
/// where pictures are fed and `knob` is not ` textures=0`.
fn scene(eye: [f32; 3], at: [f32; 3], shade: Option<&str>, gpu: bool, pictures: bool, knob: &str) -> String {
    let [x, y, z] = eye;
    let [tx, ty, tz] = at;
    let on = if gpu { " in gpu" } else { "" };
    let kernel = if gpu { "kernel gpu = gpu\n" } else { "" };
    let pics = if pictures { "input pictures : Arc<Pictures>\nedge pictures -> shade.pictures\n" } else { "" };
    let asked = format!(" lighting=1{}", textures(pictures, knob));
    let nodes = match shade {
        None => "node walk = brute_walk\nnode prim = pixel_rays\nnode shade = material_shade\n".to_string(),
        Some(s) => {
            let (name, knobs) = named(s);
            format!("node walk = dda{on}\nnode prim = primary{on}\nnode shade = {name}{on} {knobs}\n")
        }
    };
    format!(
        "{kernel}input view : View w={SIDE} h={SIDE} x={x} y={y} z={z} tx={tx} ty={ty} tz={tz}{asked}\n\
         input cells : Arc<Vec<Change>>\ninput colours : Arc<Vec<Material>>\ninput lighting : Lights\n\
         node cam = pinhole_camera\nnode store = dense_grid\n{nodes}\
         edge view -> cam.view\nedge cells -> store.changes\nedge store.volume -> walk.volume\n\
         edge cam.camera -> prim.camera\nedge walk.query -> prim.query\nedge view -> prim.view\n\
         edge prim.hits -> shade.hits\nedge colours -> shade.materials\nedge lighting -> shade.lights\n\
         edge view -> shade.view\n{pics}output image = shade.colour\n"
    )
}

/// The view's knob requesting textures: where pictures are fed and `knob` does not leave them
/// out (` textures=0`).
fn textures(pictures: bool, knob: &str) -> &'static str {
    if pictures && knob != " textures=0" { " textures=1" } else { "" }
}

/// An image's pixels (r, g, b) and the sources built.
type Shown = (Vec<[f32; 3]>, Vec<String>);

/// What `text` shows, the world fed; `None` where the device does not open.
fn image(text: &str) -> Option<Shown> {
    let g = Graph::parse(text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    let sources = recorded::Sources::default();
    let options = Options { builds: Builds::Wait, ..Options::default() };
    let p = match Program::compile_with(&g, &recorded::library(&sources), options) {
        Ok(p) => p,
        Err(e) if unopened(&e) => return None,
        Err(e) => panic!("{e:?}\n{text}"),
    };
    let mut p = Fed::with(p, world()).unwrap_or_else(|e| panic!("{e}"));
    mr_parts::set_size(&mut p, [SIDE, SIDE]).unwrap();
    let f = p.frame().unwrap_or_else(|e| panic!("{e}"));
    let words = f.into_iter().find(|o| o.name == "image").expect("image").words.to_vec();
    let built = std::mem::take(&mut *sources.lock().unwrap());
    Some((words.chunks(3).map(|c| [c[0], c[1], c[2]].map(f32::from_bits)).collect(), built))
}

/// The technique `shade` with `knobs` on CPU and GPU (where the device opens).
fn ways(eye: [f32; 3], at: [f32; 3], shade: &str, pictures: bool, knob: &str) -> Vec<(&'static str, Shown)> {
    let mut out = vec![];
    for (name, gpu) in [("cpu", false), ("gpu", true)] {
        match image(&scene(eye, at, Some(shade), gpu, pictures, knob)) {
            Some(s) => out.push((name, s)),
            None => eprintln!("{shade} {name}: no device, skipped"),
        }
    }
    out
}

/// The reference's image, pictures fed.
fn reference(eye: [f32; 3], at: [f32; 3]) -> Vec<[f32; 3]> {
    image(&scene(eye, at, None, false, true, "")).expect("the reference runs on the CPU").0
}

fn close(a: [f32; 3], b: [f32; 3]) -> bool {
    a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 1e-6)
}

/// Each block's -z side straight on at the point 0.25 across, 0.75 up of its cell (place [0.75,
/// 0.25]), lit by the -z light 0.6: material 1 the checker's texel (3, 1), white; material 2 the
/// quarters' top right, green; material 3 its flat colour; every pixel as the reference.
#[test]
fn each_technique_shows_the_texel_at_the_place_hit() {
    let _keep = mr_core::Keep::new();
    for (x, want) in [(0.25, [0.6, 0.6, 0.6]), (2.25, [0.0, 0.6, 0.0]), (4.25, [0.3 * 0.6, 0.4 * 0.6, 0.75 * 0.6])] {
        let (eye, at) = ([x, 0.75, -5.0], [x, 0.75, 0.5]);
        let r = reference(eye, at);
        for t in TECHNIQUES {
            let shade = named(t).0;
            for (name, (img, _)) in ways(eye, at, t, true, "") {
                let got = img[(MIDDLE * SIDE + MIDDLE) as usize];
                assert!(close(got, want), "{shade} {name} at x {x}: {got:?}, expected {want:?}");
                assert!(img.iter().zip(&r).all(|(a, b)| close(*a, *b)), "{shade} {name} differs from the reference at x {x}");
            }
        }
    }
}

/// Seen from above and aside, several sides of each block: every technique agrees with the
/// reference but for pixels on a texel's edge; at its knobs' defaults the pictures change what
/// it shows.
#[test]
fn each_technique_seen_aslant_agrees_with_the_reference() {
    let _keep = mr_core::Keep::new();
    let (eye, at) = ([-3.0, 4.0, -5.0], [2.5, 0.5, 0.5]);
    let r = reference(eye, at);
    for t in TECHNIQUES {
        let shade = named(t).0;
        for (name, (img, _)) in ways(eye, at, t, true, "") {
            let differ = img.iter().zip(&r).filter(|(a, b)| !close(**a, **b)).count();
            assert!(differ * 100 <= img.len(), "{shade} {name}: {differ} pixels differ from the reference");
        }
        let on = ways(eye, at, shade, true, "");
        let off = ways(eye, at, shade, true, " textures=0");
        for ((name, (a, _)), (_, (b, _))) in on.iter().zip(&off) {
            assert!(a != b, "{shade} {name}: textures change nothing");
        }
    }
}

/// What only code built with textures names: the pictures' WGSL type and texel function, the
/// scalar build's element functions made with them, the hits' place fields.
const TEXTURED: &[&str] = &["PictureWord", "texel", "textures::on", "Hit_orientation_place", "Place"];

/// Left out or unfed, each technique builds the same sources and shows the same image, and no
/// built source names the pictures or the place.
#[test]
fn without_textures_each_technique_is_as_before() {
    let _keep = mr_core::Keep::new();
    let (eye, at) = ([-3.0, 4.0, -5.0], [2.5, 0.5, 0.5]);
    for t in TECHNIQUES {
        let shade = named(t).0;
        let off = ways(eye, at, shade, true, " textures=0");
        let unfed = ways(eye, at, shade, false, "");
        for ((name, (a, ba)), (_, (b, bb))) in off.iter().zip(&unfed) {
            assert!(a == b, "{shade} {name}: left out and unfed differ");
            assert!(ba == bb, "{shade} {name}: left out builds other sources than unfed");
            assert!(!ba.is_empty(), "{shade} {name}: nothing built");
            let all = ba.join("\n");
            for trace in TEXTURED {
                assert!(!all.contains(trace), "{shade} {name}: `{trace}` in a built source:\n{all}");
            }
        }
    }
}

/// A technique lit by the sun taking pictures, beside its reference: names and knobs (the
/// reference given the technique's defaults of the knobs both declare, so it shows what the
/// technique shows), and whether it shows what the reference shows (not where lossy by design).
struct Sunlit {
    shade: String,
    knobs: String,
    reference: String,
    reference_knobs: String,
    agrees: bool,
}

/// Every technique of the library with a sun and pictures among its inputs, and the reference
/// of its kind of light (meta `light`).
fn techniques_lit_by_the_sun() -> Vec<Sunlit> {
    let lib = mr_parts::library();
    let all: Vec<(&str, mr_core::Component)> = lib.components().iter().map(|(n, make)| (*n, make())).collect();
    let meta = |c: &mr_core::Component, k: &str| c.meta.iter().find(|m| m.0 == k).map(|m| m.1);
    let has = |c: &mr_core::Component, port: &str| c.inputs.iter().any(|p| p.name == port);
    let mut out = vec![];
    for (name, c) in &all {
        if meta(c, "is") != Some("technique") || !has(c, "sun") || !has(c, "pictures") {
            continue;
        }
        let light = meta(c, "light").unwrap_or_else(|| panic!("{name}: lit by the sun, no meta `light`"));
        let (reference, r) = all
            .iter()
            .find(|(_, r)| meta(r, "is") == Some("reference") && meta(r, "light") == Some(light))
            .unwrap_or_else(|| panic!("{name}: no reference of light `{light}`"));
        assert!(has(r, "pictures"), "{reference}: the reference of {name} takes no pictures");
        let knobs = |of: &mr_core::Component| {
            let shared = c.knobs.iter().filter(|k| of.knobs.iter().any(|o| o.name == k.name));
            shared.map(|k| format!("{}={}", k.name, k.default)).collect::<Vec<_>>().join(" ")
        };
        out.push(Sunlit {
            shade: name.to_string(),
            knobs: knobs(c),
            reference: reference.to_string(),
            reference_knobs: knobs(r),
            agrees: c.loss != mr_core::Loss::Design,
        });
    }
    out
}

/// The sun's strength in each colour, shining towards -z.
const SUN: f32 = 0.4;

/// The world's inputs, a sun towards -z of strength [`SUN`] and the shading by `shade` with
/// `knobs`, on the GPU where `gpu`, pictures fed when `pictures`, the eye at `eye` looking at
/// `at`; the view requesting textures where pictures are fed and `knob` is not ` textures=0`.
fn sunlit(eye: [f32; 3], at: [f32; 3], shade: &str, knobs: &str, gpu: bool, pictures: bool, knob: &str) -> String {
    let [x, y, z] = eye;
    let [tx, ty, tz] = at;
    let on = if gpu { " in gpu" } else { "" };
    let kernel = if gpu { "kernel gpu = gpu\n" } else { "" };
    let pics = if pictures { "input pictures : Arc<Pictures>\nedge pictures -> shade.pictures\n" } else { "" };
    let asked = textures(pictures, knob);
    format!(
        "{kernel}input view : View w={SIDE} h={SIDE} x={x} y={y} z={z} tx={tx} ty={ty} tz={tz}{asked}\n\
         input cells : Arc<Vec<Change>>\ninput colours : Arc<Vec<Material>>\ninput lighting : Lights\n\
         input sun : Sunlight dx=0 dy=0 dz=-1 r={SUN} g={SUN} b={SUN}\n\
         node cam = pinhole_camera\nnode store = dense_grid\n\
         node walk = dda{on}\nnode prim = primary{on}\nnode shade = {shade}{on} {knobs}\n\
         edge view -> cam.view\nedge cells -> store.changes\nedge store.volume -> walk.volume\n\
         edge cam.camera -> prim.camera\nedge walk.query -> prim.query\nedge view -> prim.view\n\
         edge prim.hits -> shade.hits\nedge colours -> shade.materials\nedge lighting -> shade.lights\n\
         edge sun -> shade.sun\nedge cam.camera -> shade.camera\nedge walk.query -> shade.query\n\
         edge view -> shade.view\n{pics}output image = shade.colour\n"
    )
}

/// The sun-lit technique `shade` with `knobs` on CPU and GPU (where the device opens and it has
/// code for the GPU: refused as unfit there, skipped).
fn sunlit_ways(eye: [f32; 3], at: [f32; 3], shade: &str, knobs: &str, pictures: bool, knob: &str) -> Vec<(&'static str, Shown)> {
    let mut out = vec![];
    for (name, gpu) in [("cpu", false), ("gpu", true)] {
        let text = sunlit(eye, at, shade, knobs, gpu, pictures, knob);
        let compiled = Program::compile_with(&Graph::parse(&text).unwrap(), &mr_parts::library(), Options::default());
        if gpu && compiled.is_err_and(|e| e.iter().all(|i| i.unfit)) {
            eprintln!("{shade} {name}: no code for it, skipped");
            continue;
        }
        match image(&text) {
            Some(s) => out.push((name, s)),
            None => eprintln!("{shade} {name}: no device, skipped"),
        }
    }
    out
}

/// Each block's -z side straight on, facing the sun: the texel at the place hit times the side's
/// light 0.6 plus the sun's [`SUN`], by each sun-lit technique on CPU and GPU and by its
/// reference; seen aslant, every technique agrees with its reference but for pixels on a texel's
/// edge, and the pictures change what it shows.
#[test]
fn each_sunlit_technique_shows_the_texel_as_its_reference() {
    let _keep = mr_core::Keep::new();
    let all = techniques_lit_by_the_sun();
    assert!(all.len() >= 6, "{} techniques lit by the sun take pictures", all.len());
    let lit = 0.6 + SUN;
    let middle = (MIDDLE * SIDE + MIDDLE) as usize;
    let flat = [0.3f32, 0.4, 0.75].map(|c| c * lit);
    for (x, texel) in [(4.25, [0.3, 0.4, 0.75]), (0.25, [1.0, 1.0, 1.0]), (2.25, [0.0, 1.0, 0.0])] {
        let want = texel.map(|c| c * lit);
        let (eye, at) = ([x, 0.75, -5.0], [x, 0.75, 0.5]);
        for Sunlit { shade, knobs, reference, reference_knobs, agrees } in &all {
            let r = image(&sunlit(eye, at, reference, reference_knobs, false, true, "")).expect("the reference runs on the CPU").0;
            // Where the flat colour shows lit as the side's light plus the sun alone, so does the texel.
            let unfed = image(&sunlit([4.25, 0.75, -5.0], [4.25, 0.75, 0.5], reference, reference_knobs, false, false, "")).unwrap().0;
            let plain = close(unfed[middle], flat);
            assert!(!plain || close(r[middle], want), "{reference} at x {x}: {:?}, expected {want:?}", r[middle]);
            for (name, (img, _)) in sunlit_ways(eye, at, shade, knobs, true, "") {
                assert!(close(img[middle], r[middle]), "{shade} {name} at x {x}: {:?}, {reference} {:?}", img[middle], r[middle]);
                let same = img.iter().zip(&r).all(|(a, b)| close(*a, *b));
                assert!(same || !agrees, "{shade} {name} differs from {reference} at x {x}");
            }
        }
    }
    let (eye, at) = ([-3.0, 4.0, -5.0], [2.5, 0.5, 0.5]);
    for Sunlit { shade, knobs, reference, reference_knobs, agrees } in &all {
        let r = image(&sunlit(eye, at, reference, reference_knobs, false, true, "")).expect("the reference runs on the CPU").0;
        let on = sunlit_ways(eye, at, shade, knobs, true, "");
        let off = sunlit_ways(eye, at, shade, knobs, true, " textures=0");
        for ((name, (a, _)), (_, (b, _))) in on.iter().zip(&off) {
            let differ = a.iter().zip(&r).filter(|(a, b)| !close(**a, **b)).count();
            assert!(differ * 100 <= a.len() || !agrees, "{shade} {name}: {differ} pixels differ from {reference}");
            assert!(a != b, "{shade} {name}: textures change nothing");
        }
    }
}

/// Left out or unfed, each sun-lit technique and reference builds the same sources and shows the
/// same image, and no built source names the pictures or the place.
#[test]
fn without_textures_each_sunlit_technique_is_as_before() {
    let _keep = mr_core::Keep::new();
    let (eye, at) = ([-3.0, 4.0, -5.0], [2.5, 0.5, 0.5]);
    for Sunlit { shade, knobs, reference, reference_knobs, .. } in &techniques_lit_by_the_sun() {
        let off = sunlit_ways(eye, at, shade, knobs, true, " textures=0");
        let unfed = sunlit_ways(eye, at, shade, knobs, false, "");
        let roff = image(&sunlit(eye, at, reference, reference_knobs, false, true, " textures=0")).map(|s| ("reference", s));
        let runfed = image(&sunlit(eye, at, reference, reference_knobs, false, false, "")).map(|s| ("reference", s));
        for ((name, (a, ba)), (_, (b, bb))) in off.iter().chain(&roff).zip(unfed.iter().chain(&runfed)) {
            assert!(a == b, "{shade} {name}: left out and unfed differ");
            assert!(ba == bb, "{shade} {name}: left out builds other sources than unfed");
            assert!(!ba.is_empty(), "{shade} {name}: nothing built");
            let all = ba.join("\n");
            for trace in TEXTURED {
                assert!(!all.contains(trace), "{shade} {name}: `{trace}` in a built source:\n{all}");
            }
        }
    }
}
