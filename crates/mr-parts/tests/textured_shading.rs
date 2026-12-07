//! Every shading technique takes pictures: on the world of textured blocks, each technique that
//! turns a hit's material into a surface colour shades with textures on CPU and GPU, its knobs
//! set so that it shows what the shading type's reference shows, and agrees with the reference
//! (known texels at chosen pixels, every pixel alike but on a texel's edge); with its own knobs
//! at their defaults the pictures still change what it shows. Left out (`textures=0`) or no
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
/// feeding pictures.
fn world() -> &'static str {
    let ty = mr_core::input::stored_type(&mr_parts::library(), "Arc<Pictures>").expect("pictures").ty;
    let feeds: Vec<&str> = mr_parts::worlds().into_iter().filter(|w| w.1.feeds.iter().any(|f| f.0 == ty)).map(|w| w.0).collect();
    match feeds[..] {
        [one] => one,
        _ => panic!("one world feeds pictures; these do: {feeds:?}"),
    }
}

/// The world's inputs and the shading by `shade` (or the reference's), pictures fed when
/// `pictures`, the eye at `eye` looking at `at`; `knob` on the output.
fn scene(eye: [f32; 3], at: [f32; 3], shade: Option<&str>, gpu: bool, pictures: bool, knob: &str) -> String {
    let [x, y, z] = eye;
    let [tx, ty, tz] = at;
    let on = if gpu { " in gpu" } else { "" };
    let kernel = if gpu { "kernel gpu = gpu\n" } else { "" };
    let pics = if pictures { "input pictures : Arc<Pictures>\nedge pictures -> shade.pictures\n" } else { "" };
    let nodes = match shade {
        None => "node walk = brute_walk\nnode prim = pixel_rays\nnode shade = material_shade\n".to_string(),
        Some(s) => {
            let (name, knobs) = named(s);
            format!("node walk = dda{on}\nnode prim = primary{on}\nnode shade = {name}{on} {knobs}\n")
        }
    };
    format!(
        "{kernel}input view : View w={SIDE} h={SIDE} x={x} y={y} z={z} tx={tx} ty={ty} tz={tz}\n\
         input cells : Arc<Vec<Change>>\ninput colours : Arc<Vec<Material>>\ninput lighting : Lights\n\
         node cam = pinhole_camera\nnode store = dense_grid\n{nodes}\
         edge view -> cam.view\nedge cells -> store.changes\nedge store.volume -> walk.volume\n\
         edge cam.camera -> prim.camera\nedge walk.query -> prim.query\nedge view -> prim.view\n\
         edge prim.hits -> shade.hits\nedge colours -> shade.materials\nedge lighting -> shade.lights\n\
         edge view -> shade.view\n{pics}output image = shade.colour{knob}\n"
    )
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
