//! Pictures through a shading lit by the world's lights, one technique for all: on the world of
//! textured blocks the texel at the place hit, known at chosen pixels, is what the lights light,
//! on the CPU, the GPU and by the type's reference; left out by the view or no pictures fed, the
//! same image and sources, none naming the pictures or the place. (Shading by the side's light
//! alone: textures.rs. That every technique reads its texels as its type's reference does is
//! the component checks', which run each with the feature `textures` and without.)
use mr_core::{BuiltStructure, Program};
use mr_parts::{Fed, Feeder};
use mr_testing::{built, placed, recorded, spine};

const SIDE: u32 = 33;
const MIDDLE: usize = (SIDE / 2 * SIDE + SIDE / 2) as usize;

/// The one light's strength in each colour, a direction light shining towards -z.
const SUN: f32 = 0.4;

/// The ways of showing it: name, walk, rays, shares of the light, shading, whether on the GPU.
const WAYS: [(&str, [&str; 4], bool); 3] = [
    ("reference", ["brute_walk", "pixel_rays", "share_reference", "lit_reference"], false),
    ("cpu", ["dda", "primary", "light_rays", "lit_shade"], false),
    ("gpu", ["dda", "primary", "light_rays", "lit_shade"], true),
];

/// The feed of the world whose pictures differ by side (blocks at x = 0, 2, 4 of materials 1, 2,
/// 3), its lights one direction light towards -z of strength [`SUN`], by members' paths.
fn lit(path: &str) -> Option<mr_parts::NewFeed> {
    if path == "lighting.lights" {
        // Kind, direction, strength, angular size, half-edges.
        return Some(|_| Box::new(|| {
            let numbers = [0.0, 0.0, -1.0, SUN, SUN, SUN].into_iter().chain([0.0; 7]);
            std::iter::once(1).chain(numbers.map(f32::to_bits)).collect()
        }));
    }
    let worlds = mr_parts::worlds();
    (worlds.iter().find(|w| w.0 == mr_testing::pictured_by_side()).expect("the world").1.feed)(path)
}

/// The world of [`lit`] seen from `eye` looking at `at` by `parts` (a way's walk, rays,
/// shares and shading), the view requesting textures where `textures`, pictures fed where `pictures`.
fn scene(eye: [f32; 3], at: [f32; 3], parts: [&str; 4], gpu: bool, textures: bool, pictures: bool) -> BuiltStructure {
    built(|s| {
        let unit = gpu.then(|| s.unit(&["gpu"]));
        let pose = ["x", "y", "z", "tx", "ty", "tz"].into_iter().zip(eye.into_iter().chain(at).map(f64::from));
        let side = f64::from(SIDE);
        let view = pose.fold(s.input("camera data").named("view").field("w", side).field("h", side), |v, (name, x)| v.field(name, x));
        if textures {
            view.field("textures", 1);
        }
        let cells = s.input("world").named("cells");
        let cam = s.node("pinhole_camera").named("cam");
        let store = s.node("dense_grid").named("store");
        let [walk, prim, shade] = [(parts[0], "walk"), (parts[1], "prim"), (parts[3], "shade")].map(|(c, id)| placed(s.node(c).named(id), unit));
        spine(s, view, cells, [cam, store, walk, prim, shade]);
        shade.read("lights", cells);
        shade.read("camera", cam.out("camera"));
        mr_testing::shared(s, parts[2], unit, view, cells, [cam, walk, prim, shade]);
        if pictures {
            shade.read("pictures", cells);
        }
    })
}

/// What a way shows: its name, the pixels (r, g, b), the sources built.
type Shown = (&'static str, Vec<[f32; 3]>, Vec<String>);

/// What each of [`WAYS`] whose device opens shows of [`scene`].
fn ways(eye: [f32; 3], at: [f32; 3], textures: bool, pictures: bool) -> Vec<Shown> {
    let mut all = mr_parts::worlds();
    all.retain(|w| w.0 == mr_testing::pictured_by_side());
    all[0].1.feed = lit;
    let fed = |p: Program| {
        let chosen: Vec<_> = p.inputs().iter().map(|i| (i.0.clone(), all[0].0.to_string())).collect();
        let feeder = Feeder::among(&all, &p.inputs(), &chosen).unwrap_or_else(|e| panic!("{e}"));
        Fed::of(p, feeder)
    };
    let shown = WAYS.into_iter().filter_map(|(name, parts, gpu)| {
        let shown = recorded::image(&scene(eye, at, parts, gpu, textures, pictures), [SIDE; 2], fed);
        if shown.is_none() {
            eprintln!("{name}: no device, skipped");
        }
        shown.map(|(pixels, _, built)| (name, pixels, built))
    });
    shown.collect()
}

fn close(a: [f32; 3], b: [f32; 3]) -> bool {
    a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 1e-6)
}

/// Each block's -z side straight on, facing the light: the texel at the place hit (the checker's
/// white, the quarters' green, a flat colour) times the side's light 0.6 plus [`SUN`], every
/// pixel as the reference. Seen aslant, every way agrees with the reference but for pixels on a
/// texel's edge, and the pictures change what it shows.
#[test]
fn the_lights_light_the_texel_at_the_place_hit() {
    let _keep = mr_core::Keep::new();
    for (x, texel) in [(0.25, [1.0, 1.0, 1.0]), (2.25, [0.0, 1.0, 0.0]), (4.25, [0.3, 0.4, 0.75])] {
        let want = texel.map(|c| c * (0.6 + SUN));
        let ways = ways([x, 0.75, -5.0], [x, 0.75, 0.5], true, true);
        for (name, img, _) in &ways {
            assert!(close(img[MIDDLE], want), "{name} at x {x}: {:?}, expected {want:?}", img[MIDDLE]);
            assert!(img.iter().zip(&ways[0].1).all(|(a, b)| close(*a, *b)), "{name} differs from the reference at x {x}");
        }
    }
    let (eye, at) = ([-3.0, 4.0, -5.0], [2.5, 0.5, 0.5]);
    let on = ways(eye, at, true, true);
    for ((name, a, _), (_, flat, _)) in on.iter().zip(&ways(eye, at, false, true)) {
        let differ = a.iter().zip(&on[0].1).filter(|(a, b)| !close(**a, **b)).count();
        assert!(differ * 100 <= a.len(), "{name}: {differ} pixels differ from the reference");
        assert!(a != flat, "{name}: textures change nothing");
    }
}

/// What only code built with textures names: the pictures' WGSL type and texel function, the
/// scalar build's element functions made with them, the hits' place fields.
const TEXTURED: &[&str] = &["PictureWord", "texel", "textures::on", "Hit_orientation_place", "Place"];

/// Left out or unfed, every way builds the same sources and shows the same image, and no built
/// source names the pictures or the place.
#[test]
fn without_textures_nothing_of_them_is_built() {
    let _keep = mr_core::Keep::new();
    let (eye, at) = ([-3.0, 4.0, -5.0], [2.5, 0.5, 0.5]);
    for ((name, a, off), (_, b, unfed)) in ways(eye, at, false, true).iter().zip(&ways(eye, at, false, false)) {
        assert!(a == b, "{name}: left out and unfed differ");
        assert!(off == unfed, "{name}: left out builds other sources than unfed");
        assert!(!off.is_empty(), "{name}: nothing built");
        let traces: Vec<_> = TEXTURED.iter().filter(|t| off.iter().any(|s| s.contains(**t))).collect();
        assert!(traces.is_empty(), "{name}: {traces:?} in the built sources");
    }
}
