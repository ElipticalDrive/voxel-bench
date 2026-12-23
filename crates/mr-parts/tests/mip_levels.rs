//! Mip levels: the reference shading, with the feature requested and the levels fed, shows a
//! far texture by its means (the rays' footprint requested too), without the feature the same
//! image as before; the feature requested with no levels fed is not supported (refused).
use mr_core::{Builds, Graph, Options, Program};
use mr_parts::Fed;
use mr_testing::recorded;
use mr_testing::{built, spine};

const SIDE: u32 = 33;

/// The reference renderer with textures on the world with pictures per side, the view
/// requesting mip levels and the footprint when `asked`, the levels fed when `levels`, seen far
/// away and aslant.
fn scene(asked: bool, levels: bool) -> Graph {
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

fn compiled(g: &Graph) -> Result<Program, String> {
    let sources = recorded::Sources::default();
    let options = Options { builds: Builds::Wait, ..Options::default() };
    Program::compile_with(g, &recorded::library(&sources), options).map_err(|e| format!("{e:?}"))
}

fn image(g: &Graph) -> Vec<u32> {
    let p = compiled(g).unwrap_or_else(|e| panic!("{e}\n{g}"));
    let world = mr_testing::pictured_by_side().to_string();
    let chosen: Vec<(String, String)> = p.inputs().iter().map(|i| (i.0.clone(), world.clone())).collect();
    let feeder = mr_parts::feed::Feeder::among(&mr_parts::worlds(), &p.inputs(), &chosen);
    let mut p = Fed::of(p, feeder.unwrap_or_else(|e| panic!("{e}")));
    mr_parts::set_size(&mut p, [SIDE, SIDE]).unwrap();
    let f = p.frame().unwrap_or_else(|e| panic!("{e}"));
    f.into_iter().find(|o| o.name == "image").expect("image").words.to_vec()
}

/// Far away the levels change what the reference shows; the feature not requested, the image
/// is the one of textures alone; requested with no levels fed, refused as not supported.
#[test]
fn the_reference_shows_far_textures_by_their_means() {
    let _keep = mr_core::Keep::new();
    let plain = image(&scene(false, false));
    let unfed = compiled(&scene(true, false)).err().expect("requested, no levels fed");
    assert!(unfed.contains("mip_levels"), "{unfed}");
    let mipped = image(&scene(true, true));
    assert_ne!(mipped, plain, "the levels change nothing far away");
}
