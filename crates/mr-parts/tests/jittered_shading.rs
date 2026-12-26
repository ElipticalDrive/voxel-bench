//! Rays moved within their pixels, shaded at the points they meet: a floor lit evenly keeps its
//! light, whatever place of its pixels a frame's rays go through. The points lie along the rays
//! moved, whose camera the node casting them gives.
use mr_core::{BuiltStructure, Program};
use mr_testing::{built, fed, frame_stored, words};
use std::collections::BTreeMap;

const SCREEN: [u32; 2] = [256, 160];

/// The test world shaded by its hits along rays moved among `grid` x `grid` places of each
/// pixel, their points sought along the rays of the camera node `points` gives.
fn lit(grid: f64, points: &str) -> BuiltStructure {
    built(|s| {
        let view = s.input("camera data").named("view").field("w", 256).field("h", 160).field("lighting", 1);
        let world = s.input("world").named("world");
        let cam = s.node("pinhole_camera").named("cam");
        cam.read("view", view);
        let store = s.node("dense_grid").named("store");
        store.read("changes", world);
        let walk = s.node("dda").named("walk");
        walk.read("volume", store.out("volume"));
        let rays = s.node("jittered_rays").named("rays").knob("grid", grid);
        rays.read("camera", cam.out("camera"));
        rays.read("query", walk.out("query"));
        rays.read("view", view);
        let seen_by = || if points == "rays" { rays.out("camera") } else { cam.out("camera") };
        let share = s.node("light_rays").named("share");
        share.read("hits", rays.out("hits"));
        share.read("view", view);
        share.read("camera", seen_by());
        share.read("lights", world);
        share.read("query", walk.out("query"));
        let shade = s.node("lit_shade").named("shade");
        shade.read("hits", rays.out("hits"));
        shade.read("view", view);
        for p in ["materials", "sky", "lights"] { shade.read(p, world); }
        shade.read("camera", seen_by());
        shade.read("share", share.out("share"));
        s.output(shade.out("colour")).named("image");
    })
}

/// Each pixel's colour in each of `count` frames of [`lit`].
fn frames(grid: f64, points: &str, count: usize) -> Vec<Vec<[f32; 3]>> {
    let mut p = fed(Program::compile(&lit(grid, points), &mr_parts::library()).unwrap_or_else(|e| panic!("{e:?}")));
    let colours = |w: &[u32]| w.as_chunks::<3>().0.iter().map(|c| c.map(f32::from_bits)).collect();
    let mut frame = || colours(&words::<BTreeMap<_, _>>(frame_stored(&mut p, SCREEN).unwrap())["image"]);
    (0..count).map(|_| frame()).collect()
}

/// The floor's lighter cells in the open, by hand: their colour (0.45, 0.6, 0.3) times the light
/// on a side facing up, 1, and the sun's, of strength 1 at an equinox noon at 45 degrees north: the
/// cosine 0.70711 of its angle to the side; the output shows no channel above 1. A pixel seeing
/// them alone about it keeps that colour in every frame, the rays moved or not. Its points sought
/// along the rays through the pixels' centres instead, it does not: some lie below the floor.
#[test]
fn a_floor_lit_evenly_keeps_its_light_wherever_in_a_pixel_its_rays_go() {
    let floor = [0.45, 0.6, 0.3].map(|c: f64| (c * 1.70711).min(1.0));
    let is = |c: &[f32; 3]| (0..3).all(|k| (f64::from(c[k]) - floor[k]).abs() < 1e-5);
    let still = frames(1.0, "rays", 1).remove(0);
    let [w, h] = SCREEN.map(|s| s as usize);
    let about = |i: usize| [i - w, i, i + w].into_iter().flat_map(|n| n - 1..=n + 1);
    let inside = (w..w * (h - 1)).filter(|i| (1..w - 1).contains(&(i % w)));
    let open: Vec<usize> = inside.filter(|i| about(*i).all(|n| is(&still[n]))).collect();
    assert!(open.len() > 200, "{} pixels see the open floor", open.len());
    let changed = |moved: &Vec<[f32; 3]>| open.iter().filter(|&&i| !is(&moved[i])).count();
    let along = |points| frames(4.0, points, 40).iter().map(changed).collect::<Vec<_>>();
    let (right, wrong) = (along("rays"), along("cam"));
    assert!(right.iter().all(|&n| n == 0), "of {} pixels changed in each frame: {right:?}", open.len());
    assert!(wrong.iter().any(|&n| n > open.len() / 2), "of {} pixels changed in each frame: {wrong:?}", open.len());
}
