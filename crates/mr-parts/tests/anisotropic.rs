//! The most samples a texture read takes along its footprint's long side, the view's knob
//! `anisotropy`: at 1 every shader's picture is the one of the knob left unsaid, at 4 another, alike
//! on the CPU, built apart and together, and on the GPU; and a change of it leaves stale the nodes reading
//! levels alone. (The filter against its meaning: `materials::levels`' own tests.)
use mr_core::{Builds, BuiltStructure, Options, Program};
use mr_parts::Fed;
use mr_testing::{built, placed, spine, unopened};

const SIDE: u32 = 33;

/// The size of the picture on every side.
const PICTURE: [u32; 2] = [64, 32];

/// The feed of the world with pictures per side, on every side of its three materials one picture of
/// [`PICTURE`]: channels changing along it, down it and both ways, in cells of 1, 3 and 7 texels. It lies
/// turned about its diagonal, its corners' coordinates going over it twice down.
fn grained(path: &str) -> Option<mr_parts::NewFeed> {
    if path == "materials.pictures" {
        return Some(|_| Box::new(|| {
            let corners = [0.0, 0.0, 0.0, 2.0, 1.0, 2.0, 1.0, 0.0f32].map(f32::to_bits);
            let mut words = vec![3];
            words.extend([1, 1].into_iter().chain(corners).cycle().take(3 * 6 * 10));
            let [w, h] = PICTURE;
            words.extend([1, 0, 0, w, h, w, h]);
            for (x, y) in (0..h).flat_map(|y| (0..w).map(move |x| (x, y))) {
                let cell = |n: u32| (x / n * 5 + y / n * 3) % 8;
                words.extend([cell(7), cell(3), cell(1)].map(|c| (c as f32 / 8.0).to_bits()));
            }
            words.push(0);
            words
        }));
    }
    (world().feed)(path)
}

/// The world with pictures per side.
fn world() -> mr_parts::World {
    let mut worlds = mr_parts::worlds();
    worlds.swap_remove(worlds.iter().position(|w| w.0 == mr_testing::pictured_by_side()).expect("the world")).1
}

/// `shader` on the world of [`grained`], its blocks' tops seen aslant with mip levels fed where
/// `levels`, the features `asked` requested too, a read taking at most `most` samples (none: unsaid),
/// all but the levels on the GPU where `gpu`.
fn scene(shader: &str, levels: bool, asked: &[&str], most: Option<i32>, gpu: bool) -> BuiltStructure {
    built(|s| {
        let unit = gpu.then(|| s.unit(&["gpu"]));
        let view = s.input("camera data").named("view").field("w", f64::from(SIDE)).field("h", f64::from(SIDE));
        let view = view.field("x", -1).field("y", 1.75).field("z", -1.5).field("tx", 2.5).field("ty", 0.5).field("tz", 0.5);
        let view = view.field("lighting", 1).field("textures", 1);
        let mut view = asked.iter().fold(view, |v, f| v.field(f, 1));
        if levels {
            view = view.field("mip_levels", 1).field("footprint", 1);
        }
        if let Some(most) = most {
            view = view.field("anisotropy", most);
        }
        let cells = s.input("world").named("cells");
        let cam = placed(s.node("pinhole_camera").named("cam"), unit);
        let store = placed(s.node("dense_grid").named("store"), unit);
        let walk = placed(s.node("dda").named("walk"), unit);
        let prim = placed(s.node("primary").named("prim"), unit);
        let shade = placed(s.node(shader).named("shade"), unit);
        spine(s, view, cells, [cam, store, walk, prim, shade]);
        shade.read("pictures", cells);
        if levels {
            let lv = s.node("picture_levels").named("lv");
            lv.read("pictures", cells);
            shade.read("levels", lv.out("levels"));
        }
    })
}

/// `g` compiled, its functions built together where `fuse`; `None` where its device does not open here.
fn program(g: &BuiltStructure, fuse: bool) -> Option<Program> {
    let options = Options { fuse, builds: Builds::Wait, ..Options::default() };
    match Program::compile_with(g, &mr_parts::library(), options) {
        Err(e) if unopened(&e) => None,
        p => Some(p.unwrap_or_else(|e| panic!("{e:?}\n{g}"))),
    }
}

/// The channels of the image of `g`.
fn image(g: &BuiltStructure, fuse: bool) -> Option<Vec<f32>> {
    let p = program(g, fuse)?;
    let worlds = [("grained", mr_parts::World { feed: grained, ..world() })];
    let chosen: Vec<(String, String)> = p.inputs().iter().map(|i| (i.0.clone(), "grained".to_string())).collect();
    let feeder = mr_parts::feed::Feeder::among(&worlds, &p.inputs(), &chosen);
    let mut p = Fed::of(p, feeder.unwrap_or_else(|e| panic!("{e}")));
    mr_parts::set_size(&mut p, [SIDE, SIDE]).unwrap();
    let f = p.frame().unwrap_or_else(|e| panic!("{e}"));
    Some(f.into_iter().find(|o| o.name == "image").expect("image").words.iter().map(|w| f32::from_bits(*w)).collect())
}

#[test]
fn a_read_of_more_samples_shows_alike_on_cpu_and_gpu() {
    let _keep = mr_core::Keep::new();
    let differ = |a: &[f32], b: &[f32], by: f32| a.chunks(3).zip(b.chunks(3)).filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| (a - b).abs() > by)).count();
    let ways = ["material_shade", "face_shade", "sky_shade"].iter().flat_map(|s| [(*s, &[][..]), (*s, &["fractional_coordinates"][..])]);
    for (shader, asked) in ways {
        let cpu = |most, fuse| image(&scene(shader, true, asked, most, false), fuse).expect("the CPU");
        let (one, four) = (cpu(Some(1), true), cpu(Some(4), true));
        assert_eq!(one, cpu(None, true), "{shader}: one sample is not the knob unsaid");
        assert_eq!((&one, &four), (&cpu(Some(1), false), &cpu(Some(4), false)), "{shader}: built together and apart differ");
        let changed = differ(&one, &four, 0.0);
        println!("{shader} {asked:?}: {changed} of {} pixels other by 4 samples", one.len() / 3);
        assert!(changed > 50, "{shader}: more samples change nothing aslant");
        if shader == "material_shade" {
            continue; // A reference: on the CPU alone.
        }
        for (most, want) in [(1, &one), (4, &four)] {
            let Some(got) = image(&scene(shader, true, asked, Some(most), true), true) else {
                eprintln!("{shader}: no device, skipped");
                continue;
            };
            let off = differ(&got, want, 1e-5);
            println!("{shader} {asked:?}, {most} samples: {off} pixels other on the GPU");
            assert!(off * 100 <= want.len() / 3, "{shader}, {most} samples: {off} pixels differ on the GPU");
        }
    }
}

#[test]
fn a_change_of_the_knob_leaves_stale_the_nodes_reading_levels_alone() {
    for (levels, stale) in [(true, vec!["shade"]), (false, vec![])] {
        let p = program(&scene("face_shade", levels, &[], None, false), true).expect("the CPU");
        assert_eq!(p.incomplete("anisotropy", 4.0), stale, "levels {levels}");
        assert!(p.incomplete("anisotropy", 1.0).is_empty(), "levels {levels}");
    }
}
