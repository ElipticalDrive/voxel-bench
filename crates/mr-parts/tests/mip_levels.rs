//! Mip levels: the reference shading, with the feature requested and the levels fed, shows a
//! far texture by its means (the rays' footprint requested too), without the feature the same
//! image as before; the feature requested with no levels fed is not supported (refused). Every
//! shader reads them so, on the CPU and on the GPU.
use mr_core::{Builds, BuiltStructure, Options, Program};
use mr_parts::Fed;
use mr_testing::recorded;
use mr_testing::{built, placed, spine, unopened};

const SIDE: u32 = 33;

/// A pipeline of the type references with textures on the world with pictures per side, the view
/// requesting mip levels and the footprint when `asked`, the levels fed when `levels`, seen far
/// away and aslant.
fn scene(asked: bool, levels: bool) -> BuiltStructure {
    built(|s| {
        let view = s.input("camera data").named("view").field("w", f64::from(SIDE)).field("h", f64::from(SIDE));
        let view = view.field("x", -30).field("y", 12).field("z", -40).field("tx", 2.5).field("ty", 0.5);
        let mut view = view.field("tz", 0.5).field("lighting", 1).field("textures", 1);
        if asked {
            view = view.field("mip_levels", 1).field("footprint", 1);
        }
        let cells = s.input("world").named("cells");
        let cam = s.node("pinhole_camera").named("cam");
        let store = s.node("dense_grid").named("store");
        let walk = s.node("brute_walk").named("walk");
        let prim = s.node("pixel_rays").named("prim");
        let shade = s.node("material_shade").named("shade");
        spine(s, view, cells, [cam, store, walk, prim, shade]);
        shade.read("pictures", cells);
        if levels {
            let lv = s.node("picture_levels").named("lv");
            lv.read("pictures", cells);
            shade.read("levels", lv.out("levels"));
        }
    })
}

/// `g` compiled; why it is refused, `None` where its devices cannot be opened here.
fn compiled(g: &BuiltStructure) -> Result<Program, Option<String>> {
    let sources = recorded::Sources::default();
    let options = Options { builds: Builds::Wait, ..Options::default() };
    Program::compile_with(g, &recorded::library(&sources), options).map_err(|e| (!unopened(&e)).then(|| format!("{e:?}")))
}

/// The image `g` gives; `None` where its devices cannot be opened here.
fn image(g: &BuiltStructure) -> Option<Vec<u32>> {
    let p = match compiled(g) {
        Ok(p) => p,
        Err(None) => return None,
        Err(Some(e)) => panic!("{e}\n{g}"),
    };
    let world = mr_testing::pictured_by_side().to_string();
    let chosen: Vec<(String, String)> = p.inputs().iter().map(|i| (i.0.clone(), world.clone())).collect();
    let feeder = mr_parts::feed::Feeder::among(&mr_parts::worlds(), &p.inputs(), &chosen);
    let mut p = Fed::of(p, feeder.unwrap_or_else(|e| panic!("{e}")));
    mr_parts::set_size(&mut p, [SIDE, SIDE]).unwrap();
    let f = p.frame().unwrap_or_else(|e| panic!("{e}"));
    Some(f.into_iter().find(|o| o.name == "image").expect("image").words.to_vec())
}

/// Far away the levels change what the reference shows; the feature not requested, the image
/// is the one of textures alone; requested with no levels fed, refused as not supported.
#[test]
fn the_reference_shows_far_textures_by_their_means() {
    let _keep = mr_core::Keep::new();
    let plain = image(&scene(false, false));
    let unfed = compiled(&scene(true, false)).err().flatten().expect("requested, no levels fed: refused");
    assert!(unfed.contains("mip_levels"), "{unfed}");
    let mipped = image(&scene(true, true));
    assert_ne!(mipped, plain, "the levels change nothing far away");
}

/// `shader` (a shader of either type) on the world with pictures per side, seen far away and
/// aslant, the view requesting mip levels and the footprint when `asked` (the levels fed), the
/// stages but the levels on the GPU when `gpu`. Its other inputs are wired by their names.
fn shaded(shader: &str, asked: bool, gpu: bool) -> BuiltStructure {
    let lib = mr_parts::library();
    let c = lib.component(shader).expect("a shader");
    let ports: Vec<&str> = c.inputs.iter().map(|p| p.name).collect();
    // Lighting requested where it is a feature of the shader (a shader always lit states none).
    let lit = c.inputs.iter().any(|p| p.only_with.iter().any(|f| f.name == "lighting"));
    built(|s| {
        let unit = gpu.then(|| s.unit(&["gpu"]));
        let view = s.input("camera data").named("view").field("w", f64::from(SIDE)).field("h", f64::from(SIDE));
        let view = view.field("x", -30).field("y", 12).field("z", -40).field("tx", 2.5).field("ty", 0.5);
        let mut view = view.field("tz", 0.5).field("lighting", i32::from(lit)).field("textures", 1);
        if asked {
            view = view.field("mip_levels", 1).field("footprint", 1);
        }
        let cells = s.input("world").named("cells");
        let cam = placed(s.node("pinhole_camera").named("cam"), unit);
        let store = placed(s.node("dense_grid").named("store"), unit);
        let walk = placed(s.node("dda").named("walk"), unit);
        let prim = placed(s.node("primary").named("prim"), unit);
        let shade = placed(s.node(shader).named("shade"), unit);
        spine(s, view, cells, [cam, store, walk, prim, shade]);
        shade.read("pictures", cells);
        if ports.contains(&"lights") {
            shade.read("lights", cells);
        }
        if ports.contains(&"camera") {
            shade.read("camera", cam.out("camera"));
        }
        if ports.contains(&"query") {
            shade.read("query", walk.out("query"));
        }
        if ports.contains(&"share") {
            mr_testing::shared(s, "light_rays", unit, view, cells, [cam, walk, prim, shade]);
        }
        if asked {
            let lv = s.node("picture_levels").named("lv");
            lv.read("pictures", cells);
            shade.read("levels", lv.out("levels"));
        }
    })
}

/// Every shader reads pictures through one statement, so a far texture shows its levels in any
/// shader: with the levels the image of a shader of each node type (`face_shade`;
/// `lit_shade`, its shadow rays reading no picture) differs from the one of textures alone, on
/// the CPU and on the GPU.
#[test]
fn every_shader_shows_far_textures_by_their_levels() {
    let _keep = mr_core::Keep::new();
    for shader in ["face_shade", "lit_shade"] {
        for gpu in [false, true] {
            let Some(levels) = image(&shaded(shader, true, gpu)) else {
                eprintln!("{shader} gpu {gpu}: its devices cannot be opened here, skipped");
                continue;
            };
            assert_ne!(Some(levels), image(&shaded(shader, false, gpu)), "{shader}, gpu {gpu}: the levels change nothing far away");
        }
    }
}
