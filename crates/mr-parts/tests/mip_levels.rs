//! Mip levels: the reference shading, with the feature requested and the levels fed, shows a
//! far texture by its means, without the feature the same image as before; the feature
//! requested with no levels fed is not supported (refused).
use mr_core::{Builds, Graph, Options, Program};
use mr_parts::Fed;
use mr_testing::recorded;

const SIDE: u32 = 33;

/// The reference renderer with textures on the world with pictures per side, the view
/// requesting `asked`, the levels fed when `levels`, seen far away and aslant.
fn scene(asked: &str, levels: bool) -> String {
    let lv = if levels { "node lv = picture_levels\nedge cells -> lv.pictures\nedge lv.levels -> shade.levels\n" } else { "" };
    format!(
        "input view : camera data w={SIDE} h={SIDE} x=-30 y=12 z=-40 tx=2.5 ty=0.5 tz=0.5 lighting=1 textures=1{asked}\n\
         input cells : world\n\
         node cam = pinhole_camera\nnode store = dense_grid\nnode walk = brute_walk\nnode prim = pixel_rays\n\
         node shade = material_shade\n\
         edge view -> cam.view\nedge cells -> store.changes\nedge store.volume -> walk.volume\n\
         edge cam.camera -> prim.camera\nedge walk.query -> prim.query\nedge view -> prim.view\n\
         edge prim.hits -> shade.hits\nedge cells -> shade.materials\nedge cells -> shade.lights\n\
         edge view -> shade.view\nedge cells -> shade.pictures\n{lv}\
         output image = shade.colour\n"
    )
}

fn compiled(text: &str) -> Result<Program, String> {
    let g = Graph::parse(text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    let sources = recorded::Sources::default();
    let options = Options { builds: Builds::Wait, ..Options::default() };
    Program::compile_with(&g, &recorded::library(&sources), options).map_err(|e| format!("{e:?}"))
}

fn image(text: &str) -> Vec<u32> {
    let p = compiled(text).unwrap_or_else(|e| panic!("{e}\n{text}"));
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
    let plain = image(&scene("", false));
    let unfed = compiled(&scene(" mip_levels=1", false)).err().expect("requested, no levels fed");
    assert!(unfed.contains("mip_levels"), "{unfed}");
    let mipped = image(&scene(" mip_levels=1", true));
    assert_ne!(mipped, plain, "the levels change nothing far away");
}
