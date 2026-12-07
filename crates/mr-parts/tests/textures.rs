//! Textures on blocks' faces, through the real graphs. So far the place on the face, a part of
//! hits given by whoever casts the rays from the hit's orientation: one block seen straight on
//! its -z and its +x side, on CPU and GPU, through primary rays and their reference; the place
//! at the middle pixel is known, and across the face u grows to the right of the picture and v
//! downwards, as the side is seen from outside. Names no part: the graphs do.
use mr_testing::unopened;

use mr_core::{Graph, Program};

const SIDE: u32 = 33;
const MIDDLE: u32 = SIDE / 2;

/// The block at cell (0, 0, 0), the eye 5 away looking straight at the point `at` of a side.
fn scene(eye: [f32; 3], at: [f32; 3], body: &str, gpu: bool) -> String {
    let [x, y, z] = eye;
    let [tx, ty, tz] = at;
    let kernel = if gpu { "kernel gpu = gpu\n" } else { "" };
    let on = if gpu { " in gpu" } else { "" };
    format!(
        "{kernel}input view : View w={SIDE} h={SIDE} x={x} y={y} z={z} tx={tx} ty={ty} tz={tz}\n\
         input cells : Arc<Vec<Change>> cx=0 cy=0 cz=0 material=1\n\
         node cam = pinhole_camera\nnode store = dense_grid\n\
         edge view -> cam.view\nedge cells -> store.changes\n{}",
        body.replace("ON", on)
    )
}

/// Primary rays over the dda, or (`reference`) the reference rays over the reference walk.
fn rays(reference: bool) -> &'static str {
    if reference {
        "node walk = brute_walk\nnode prim = pixel_rays\nedge store.volume -> walk.volume\n\
         edge cam.camera -> prim.camera\nedge walk.query -> prim.query\nedge view -> prim.view\n\
         output hits = prim.hits\n"
    } else {
        "node walk = dda ON\nnode prim = primary ON\nedge store.volume -> walk.volume\n\
         edge cam.camera -> prim.camera\nedge walk.query -> prim.query\nedge view -> prim.view\n\
         output hits = prim.hits\n"
    }
}

/// The hits per pixel (the output asks every part: t, cell, the orientation first, the place
/// last, the material after it); `None` where the device does not open.
fn hits(text: &str) -> Option<Vec<Vec<u32>>> {
    let g = Graph::parse(text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    let mut p = match Program::compile(&g, &mr_parts::library()) {
        Ok(p) => p,
        Err(e) if unopened(&e) => return None,
        Err(e) => panic!("{e:?}\n{text}"),
    };
    mr_parts::set_size(&mut p, [SIDE, SIDE]).unwrap();
    let f = p.frame().unwrap_or_else(|e| panic!("{e}"));
    let words = f.into_iter().find(|o| o.name == "hits").expect("hits").words.to_vec();
    let pixels = (SIDE * SIDE) as usize;
    Some(words.chunks(words.len() / pixels).map(<[u32]>::to_vec).collect())
}

fn material(h: &[u32]) -> u32 {
    h[h.len() - 1]
}

fn orientation(h: &[u32]) -> [f32; 3] {
    [h[4], h[5], h[6]].map(f32::from_bits)
}

fn place(h: &[u32]) -> [f32; 2] {
    [h[h.len() - 3], h[h.len() - 2]].map(f32::from_bits)
}

fn at(hits: &[Vec<u32>], x: u32, y: u32) -> &[u32] {
    &hits[(y * SIDE + x) as usize]
}

/// Seen from `eye` looking at `look` on the side of orientation `n`: on every way of building,
/// the middle pixel's place is `want`, u grows to the right and v downwards, a miss holds no
/// place, and every way gives the same places within rounding.
fn seen(eye: [f32; 3], look: [f32; 3], n: [f32; 3], want: [f32; 2]) {
    let mut ways: Vec<(&str, Vec<Vec<u32>>)> = vec![];
    for (name, reference, gpu) in [("reference", true, false), ("cpu", false, false), ("gpu", false, true)] {
        match hits(&scene(eye, look, rays(reference), gpu)) {
            Some(h) => ways.push((name, h)),
            None => eprintln!("{name}: no device, skipped"),
        }
    }
    for (name, h) in &ways {
        let mid = at(h, MIDDLE, MIDDLE);
        assert_eq!(material(mid), 1, "{name}: the middle pixel misses");
        assert_eq!(orientation(mid), n, "{name}");
        let got = place(mid);
        assert!((got[0] - want[0]).abs() < 1e-4 && (got[1] - want[1]).abs() < 1e-4, "{name}: {got:?}, expected {want:?}");
        let (right, below) = (at(h, MIDDLE + 1, MIDDLE), at(h, MIDDLE, MIDDLE + 1));
        assert!(material(right) == 1 && material(below) == 1, "{name}: the block covers too few pixels");
        assert!(place(right)[0] > got[0] && (place(right)[1] - got[1]).abs() < 1e-4, "{name}: right {:?} of {got:?}", place(right));
        assert!(place(below)[1] > got[1] && (place(below)[0] - got[0]).abs() < 1e-4, "{name}: below {:?} of {got:?}", place(below));
        assert!(h.iter().filter(|h| material(h) == 0).all(|h| place(h) == [0.0; 2]), "{name}: a miss holds a place");
        assert!(h.iter().filter(|h| material(h) != 0).all(|h| place(h).iter().all(|c| (0.0..=1.0).contains(c))), "{name}");
    }
    for (name, h) in &ways[1..] {
        for (a, b) in h.iter().zip(&ways[0].1) {
            let (p, q) = (place(a), place(b));
            assert!(a[1..4] == b[1..4] && material(a) == material(b) && (p[0] - q[0]).abs() < 1e-4 && (p[1] - q[1]).abs() < 1e-4, "{name}: {p:?} against {q:?}");
        }
    }
}

#[test]
fn the_place_on_the_minus_z_side_as_seen_from_outside() {
    // The point (0.25, 0.75, 0) of the -z side: u = 1 - x, v = 1 - y.
    seen([0.25, 0.75, -5.0], [0.25, 0.75, 0.5], [0.0, 0.0, -1.0], [0.75, 0.25]);
}

#[test]
fn the_place_on_the_plus_x_side_as_seen_from_outside() {
    // The point (1, 0.75, 0.25) of the +x side: u = 1 - z, v = 1 - y.
    seen([6.0, 0.75, 0.25], [0.5, 0.75, 0.25], [1.0, 0.0, 0.0], [0.75, 0.25]);
}
