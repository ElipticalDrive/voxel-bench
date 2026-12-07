//! Pictures from PNG files (the decoder's own forms are its unit tests). The world of textured blocks takes three pictures from files of its folder `pictures/`: this
//! file states them and makes them again (`MR_MAKE_PICTURES=1`); else it checks the files are
//! as stated. Their middles, seen straight on its block of material 3 through the real graphs,
//! show the files' texels on CPU and GPU as on the reference. Names no part: the graphs do.
use std::path::PathBuf;

use mr_core::{Builds, Graph, Options, Program};
use mr_parts::Fed;
use mr_testing::{recorded, unopened};

/// A file's colour type, bits per sample, palette (RGB triples, empty for none) and rows of
/// samples, packed as PNG packs them.
struct Made {
    ty: png::ColorType,
    depth: png::BitDepth,
    palette: Vec<u8>,
    size: [u32; 2],
    data: Vec<u8>,
}

impl Made {
    fn bytes(&self) -> Vec<u8> {
        let mut out = vec![];
        let mut e = png::Encoder::new(&mut out, self.size[0], self.size[1]);
        e.set_color(self.ty);
        e.set_depth(self.depth);
        if !self.palette.is_empty() {
            e.set_palette(self.palette.clone());
        }
        let mut w = e.write_header().expect("header");
        w.write_image_data(&self.data).expect("data");
        w.finish().expect("finished");
        out
    }
}

/// An 8-bit sRGB sample made linear, as the decoder states it.
fn linear(c: u8) -> f32 {
    let c = c as f32 / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn rgb(c: [u8; 3]) -> [f32; 3] {
    c.map(linear)
}

/// 16 by 16, `f(x, y)` per texel (its samples).
fn samples(f: impl Fn(usize, usize) -> Vec<u8>) -> Vec<u8> {
    (0..16).flat_map(|y| (0..16).map(move |x| (x, y))).flat_map(|(x, y)| f(x, y)).collect()
}

/// Within the middle 4 by 4 texels (whatever place near 0.5, 0.5 is hit, the same texel).
fn middle(x: usize, y: usize) -> bool {
    (6..10).contains(&x) && (6..10).contains(&y)
}

const TILE: [u8; 3] = [180, 90, 60];
const MORTAR: [u8; 3] = [200, 200, 200];
const TILES_MIDDLE: [u8; 3] = [40, 160, 220];
const GRAIN_MIDDLE: u8 = 240;
/// The bands' palette: four bands across, the fifth colour in the middle; packed 4 bits a texel.
const BANDS: [[u8; 3]; 5] = [[20, 20, 90], [60, 120, 40], [200, 180, 30], [150, 40, 40], [250, 120, 200]];

fn band(x: usize, y: usize) -> u8 {
    if middle(x, y) { 4 } else { (x / 4) as u8 }
}

/// The world's files: tiles (RGB), grain (grey), bands (a palette of 4 bits).
fn world_files() -> Vec<(&'static str, Made)> {
    let tiles = samples(|x, y| {
        let c = if middle(x, y) { TILES_MIDDLE } else if x % 4 == 0 || y % 4 == 0 { MORTAR } else { TILE };
        c.to_vec()
    });
    let grain = samples(|x, y| vec![if middle(x, y) { GRAIN_MIDDLE } else { 60 + 10 * ((x * 7 + y * 3) % 8) as u8 }]);
    let bands = (0..16).flat_map(|y| (0..8).map(move |p| band(2 * p, y) << 4 | band(2 * p + 1, y))).collect();
    let (ty, depth, size) = (png::ColorType::Rgb, png::BitDepth::Eight, [16, 16]);
    vec![
        ("tiles.png", Made { ty, depth, palette: vec![], size, data: tiles }),
        ("grain.png", Made { ty: png::ColorType::Grayscale, depth, palette: vec![], size, data: grain }),
        (
            "bands.png",
            Made { ty: png::ColorType::Indexed, depth: png::BitDepth::Four, palette: BANDS.concat(), size, data: bands },
        ),
    ]
}

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("worlds/textured/pictures")
}

#[test]
fn the_world_s_picture_files_are_as_stated_here() {
    let make = std::env::var_os("MR_MAKE_PICTURES").is_some();
    for (name, made) in world_files() {
        let path = folder().join(name);
        if make {
            std::fs::create_dir_all(folder()).unwrap();
            std::fs::write(&path, made.bytes()).unwrap();
        }
        let file = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert!(file == made.bytes(), "{name} is not as stated here; make it again with MR_MAKE_PICTURES=1");
    }
}

// ---- The world's pictures through the graphs.

const SIDE: u32 = 33;
const MIDDLE: u32 = SIDE / 2;

/// The world of textured blocks: the one world feeding pictures.
fn world() -> &'static str {
    let ty = mr_core::input::stored_type(&mr_parts::library(), "Arc<Pictures>").expect("pictures").ty;
    let feeds: Vec<&str> = mr_parts::worlds().into_iter().filter(|w| w.1.feeds.iter().any(|f| f.0 == ty)).map(|w| w.0).collect();
    match feeds[..] {
        [one] => one,
        _ => panic!("one world feeds pictures; these do: {feeds:?}"),
    }
}

/// The world seen from `eye` looking at `at`, shaded with its pictures: primary rays over the
/// dda, or (`reference`) the reference rays, walk and shading; on the GPU when `gpu`.
fn scene(eye: [f32; 3], at: [f32; 3], reference: bool, gpu: bool) -> String {
    let [x, y, z] = eye;
    let [tx, ty, tz] = at;
    let kernel = if gpu { "kernel gpu = gpu\n" } else { "" };
    let on = if gpu { " in gpu" } else { "" };
    let nodes = if reference {
        "node walk = brute_walk\nnode prim = pixel_rays\nnode shade = material_shade\n".to_string()
    } else {
        format!("node walk = dda{on}\nnode prim = primary{on}\nnode shade = face_shade{on}\n")
    };
    format!(
        "{kernel}input view : View w={SIDE} h={SIDE} x={x} y={y} z={z} tx={tx} ty={ty} tz={tz}\n\
         input cells : Arc<Vec<Change>>\ninput colours : Arc<Vec<Material>>\ninput lighting : Lights\n\
         input pictures : Arc<Pictures>\n\
         node cam = pinhole_camera\nnode store = dense_grid\n{nodes}\
         edge view -> cam.view\nedge cells -> store.changes\nedge store.volume -> walk.volume\n\
         edge cam.camera -> prim.camera\nedge walk.query -> prim.query\nedge view -> prim.view\n\
         edge prim.hits -> shade.hits\nedge colours -> shade.materials\nedge lighting -> shade.lights\n\
         edge view -> shade.view\nedge pictures -> shade.pictures\noutput image = shade.colour\n"
    )
}

/// The image `text` shows, the world fed; `None` where the device does not open.
fn image(text: &str) -> Option<Vec<[f32; 3]>> {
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
    Some(words.chunks(3).map(|c| [c[0], c[1], c[2]].map(f32::from_bits)).collect())
}

fn close(a: [f32; 3], b: [f32; 3]) -> bool {
    a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 1e-5)
}

/// The block of material 3 (cell (4, 0, 0)) seen aslant at the middle of its +x, +y and -y
/// sides: the middle texel of the bands, tiles and grain, times the side's light (0.8, 1, 0.4);
/// on the reference, the CPU and the GPU, which agree with the reference but for pixels on a
/// texel's edge.
#[test]
fn the_files_middles_show_on_every_way() {
    let grey = [linear(GRAIN_MIDDLE); 3];
    let sides = [
        ("+x", [8.0, 1.5, -1.0], [5.0, 0.5, 0.5], rgb(BANDS[4]), 0.8),
        ("+y", [4.5, 5.0, -1.0], [4.5, 1.0, 0.5], rgb(TILES_MIDDLE), 1.0),
        ("-y", [4.5, -4.0, -1.0], [4.5, 0.0, 0.5], grey, 0.4),
    ];
    for (side, eye, at, texel, light) in sides {
        let want = texel.map(|c| c * light);
        let mut reference = None;
        for (name, r, gpu) in [("reference", true, false), ("cpu", false, false), ("gpu", false, true)] {
            let Some(img) = image(&scene(eye, at, r, gpu)) else {
                eprintln!("{name}: no device, skipped");
                continue;
            };
            let got = img[(MIDDLE * SIDE + MIDDLE) as usize];
            assert!(close(got, want), "{name} on {side}: {got:?}, expected {want:?}");
            match &reference {
                None => reference = Some(img),
                Some(r) => {
                    let differ = img.iter().zip(r).filter(|(a, b)| !close(**a, **b)).count();
                    assert!(differ * 100 <= img.len(), "{name} on {side}: {differ} pixels differ from the reference");
                }
            }
        }
    }
}
