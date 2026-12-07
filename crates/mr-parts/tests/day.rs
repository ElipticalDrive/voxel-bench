//! A day's light in a frame: the spine shaded by shadow rays under the sun and sky of the
//! generators of an hour (`day_sunlight`, `day_lights`) renders, and two hours give different
//! images.
use mr_core::{Graph, Program};
use mr_parts::image::Image;

const SCREEN: [u32; 2] = [64, 40];

/// The third frame's image of the spine shaded by shadow rays at `hour`, 45 degrees north.
fn at(hour: f64) -> Image {
    let text = format!(
        "input view : View w=320 h=200
node cam = pinhole_camera
edge view -> cam.view
input world : Arc<Vec<Change>>
node store = dense_grid
node walk = dda
node prim = primary
node shade = shadow_rays
node sun = day_sunlight hour={hour} latitude=45
node sky = day_lights hour={hour} latitude=45
edge world -> store.changes
edge store.volume -> walk.volume
edge cam.camera -> prim.camera
edge walk.query -> prim.query
edge prim.hits -> shade.hits
input colours : Arc<Vec<Material>>
edge colours -> shade.materials
edge sky.lights -> shade.lights
edge sun.sun -> shade.sun
edge cam.camera -> shade.camera
edge walk.query -> shade.query
edge view -> prim.view
edge view -> shade.view
output image = shade.colour
"
    );
    let g = Graph::parse(&text).unwrap();
    let mut p = Program::compile(&g, &mr_parts::library()).map(mr_testing::fed).unwrap_or_else(|e| panic!("{e:?}"));
    mr_parts::set_size(&mut p, SCREEN).unwrap();
    p.frame().unwrap();
    p.frame().unwrap();
    let out = p.frame().unwrap();
    mr_parts::images(&out, Some(SCREEN)).remove(0).1
}

#[test]
fn two_hours_of_a_day_give_two_images() {
    let _keep = mr_core::Keep::new();
    let (morning, noon) = (at(8.5), at(12.0));
    assert_eq!(morning.rgb.len(), (SCREEN[0] * SCREEN[1]) as usize);
    assert!(noon.rgb.iter().any(|&c| c != [0; 3]), "noon lights the frame");
    let changed = morning.rgb.iter().zip(&noon.rgb).filter(|(a, b)| a != b).count();
    eprintln!("changed {changed}/{} between hour 8.5 and noon", morning.rgb.len());
    assert!(changed > 0, "two hours give the same image");
}
