//! Textures on blocks' faces, through the real graphs. So far the place on the face, a part of
//! hits given by whoever casts the rays from the hit's orientation: one block seen straight on
//! its -z and its +x side, on CPU and GPU, through primary rays and their reference; the place
//! at the middle pixel is known, and across the face u grows to the right of the picture and v
//! downwards, as the side is seen from outside. Names no part: the graphs do.
//!
//! Then the feature `textures` itself, on the world of textured blocks: shaded on CPU and GPU
//! against the reference, known texels at chosen pixels; not requested by the view (or no
//! pictures fed), nothing holds the place or builds the pictures. Hits made by corner discovery (no ray of its own per
//! pixel cast) show the same texels. A graph whose hits come from a producer giving no place
//! asks textures in vain, and every shipped output of hits gives the place.
use mr_testing::unopened;

use mr_core::{Builds, Graph, Options, Program};
use mr_parts::Fed;
use mr_testing::recorded;

const SIDE: u32 = 33;
const MIDDLE: u32 = SIDE / 2;

/// The block at cell (0, 0, 0), the eye 5 away looking straight at the point `at` of a side.
fn scene(eye: [f32; 3], at: [f32; 3], body: &str, gpu: bool) -> String {
    let [x, y, z] = eye;
    let [tx, ty, tz] = at;
    let kernel = if gpu { "kernel gpu = gpu\n" } else { "" };
    let on = if gpu { " in gpu" } else { "" };
    format!(
        "{kernel}input view : camera data w={SIDE} h={SIDE} x={x} y={y} z={z} tx={tx} ty={ty} tz={tz}\n\
         input cells : world cx=0 cy=0 cz=0 material=1\n\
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

/// One pixel's hit: its words and the fields its stored form declares ([`mr_core::Field`]), so
/// a part is read by its name wherever the parts held put it.
struct Pixel(Vec<u32>, &'static [mr_core::Field]);

impl std::ops::Deref for Pixel {
    type Target = [u32];
    fn deref(&self) -> &[u32] {
        &self.0
    }
}

/// The hits per pixel (the output asks every part); `None` where the device does not open.
fn hits(text: &str) -> Option<Vec<Pixel>> {
    let g = Graph::parse(text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    let mut p = match Program::compile(&g, &mr_parts::library()) {
        Ok(p) => p,
        Err(e) if unopened(&e) => return None,
        Err(e) => panic!("{e:?}\n{text}"),
    };
    mr_parts::set_size(&mut p, [SIDE, SIDE]).unwrap();
    let f = p.frame_stored().unwrap_or_else(|e| panic!("{e}"));
    let (_, words, stored) = f.into_iter().find(|o| o.0 == "hits").expect("hits");
    let pixels = (SIDE * SIDE) as usize;
    Some(words.chunks(words.len() / pixels).map(|w| Pixel(w.to_vec(), stored.fields)).collect())
}

/// The word of field `name` of hit `h`.
fn field(h: &Pixel, name: &str) -> u32 {
    h.0[h.1.iter().find(|f| f.name == name).unwrap_or_else(|| panic!("no field {name}")).word]
}

fn material(h: &Pixel) -> u32 {
    field(h, "material")
}

fn orientation(h: &Pixel) -> [f32; 3] {
    ["nx", "ny", "nz"].map(|n| f32::from_bits(field(h, n)))
}

fn place(h: &Pixel) -> [f32; 2] {
    ["u", "v"].map(|n| f32::from_bits(field(h, n)))
}

fn at(hits: &[Pixel], x: u32, y: u32) -> &Pixel {
    &hits[(y * SIDE + x) as usize]
}

/// Seen from `eye` looking at `look` on the side of orientation `n`: on every way of building,
/// the middle pixel's place is `want`, u grows to the right and v downwards, a miss holds no
/// place, and every way gives the same places within rounding.
fn seen(eye: [f32; 3], look: [f32; 3], n: [f32; 3], want: [f32; 2]) {
    let mut ways: Vec<(&str, Vec<Pixel>)> = vec![];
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

// ---- The feature `textures`.

/// The world of textured blocks (blocks at x = 0, 2, 4 of materials 1, 2, 3), named by no
/// test: the one world whose pictures differ by side.
fn world() -> &'static str {
    mr_testing::pictured_by_side()
}

/// The world's inputs, its pictures fed when `pictures`, the eye at `eye` looking at `at`.
/// The view requests lighting, and textures where `textures`.
fn world_scene(eye: [f32; 3], at: [f32; 3], body: &str, gpu: bool, pictures: bool, textures: bool) -> String {
    let [x, y, z] = eye;
    let [tx, ty, tz] = at;
    let kernel = if gpu { "kernel gpu = gpu\n" } else { "" };
    let on = if gpu { " in gpu" } else { "" };
    let pics = if pictures { "edge cells -> shade.pictures\n" } else { "" };
    let asked = if textures { " lighting=1 textures=1" } else { " lighting=1" };
    format!(
        "{kernel}input view : camera data w={SIDE} h={SIDE} x={x} y={y} z={z} tx={tx} ty={ty} tz={tz}{asked}\n\
         input cells : world\n\
         node cam = pinhole_camera\nnode store = dense_grid\n\
         edge view -> cam.view\nedge cells -> store.changes\n{}\
         edge cells -> shade.materials\nedge cells -> shade.lights\nedge view -> shade.view\n{pics}",
        body.replace("ON", on)
    )
}

/// Shaded primary rays over the dda, or (`reference`) the reference rays, walk and shading.
fn shaded(reference: bool) -> String {
    let nodes = if reference {
        "node walk = brute_walk\nnode prim = pixel_rays\nnode shade = material_shade\n"
    } else {
        "node walk = dda ON\nnode prim = primary ON\nnode shade = face_shade ON\n"
    };
    format!(
        "{nodes}edge store.volume -> walk.volume\n\
         edge cam.camera -> prim.camera\nedge walk.query -> prim.query\nedge view -> prim.view\n\
         edge prim.hits -> shade.hits\noutput image = shade.colour\n"
    )
}

/// Shaded hits of corner discovery over the dda: the tiles of the screen, split where their
/// corners disagree.
fn cornered() -> String {
    "node walk = dda ON\nnode seed = screen_tiles\nnode prim = corner_discover ON\nnode shade = face_shade ON\n\
         edge store.volume -> walk.volume\nedge store.volume -> prim.volume\nedge cam.camera -> prim.camera\n\
         edge walk.query -> prim.query\nedge view -> seed.view\nedge seed.tiles -> prim.tiles\n\
         edge prim.children -> prim.tiles iterated\nedge view -> prim.view\n\
         edge prim.hits -> shade.hits\noutput image = shade.colour\n"
        .into()
}

/// An image's pixels (r, g, b), the edges' parts and the sources built.
type Shown = (Vec<[f32; 3]>, Vec<String>, Vec<String>);

/// What `text` shows, the world fed; `None` where the device does not open.
fn image(text: &str) -> Option<Shown> {
    image_among(text, &mr_parts::worlds())
}

/// [`image`], the world of that name taken from `all`.
fn image_among(text: &str, all: &[(&'static str, mr_parts::World)]) -> Option<Shown> {
    let g = Graph::parse(text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    let sources = recorded::Sources::default();
    let options = Options { builds: Builds::Wait, ..Options::default() };
    let p = match Program::compile_with(&g, &recorded::library(&sources), options) {
        Ok(p) => p,
        Err(e) if unopened(&e) => return None,
        Err(e) => panic!("{e:?}\n{text}"),
    };
    let edges = p.edges().iter().filter(|e| !e.parts.is_empty()).map(|e| format!("{} {:?}", e.edge, e.parts)).collect();
    let chosen: Vec<(String, String)> = p.inputs().iter().map(|i| (i.0.clone(), world().to_string())).collect();
    let feeder = mr_parts::feed::Feeder::among(all, &p.inputs(), &chosen).unwrap_or_else(|e| panic!("{e}"));
    let mut p = Fed::of(p, feeder);
    mr_parts::set_size(&mut p, [SIDE, SIDE]).unwrap();
    let f = p.frame().unwrap_or_else(|e| panic!("{e}"));
    let words = f.into_iter().find(|o| o.name == "image").expect("image").words.to_vec();
    let built = std::mem::take(&mut *sources.lock().unwrap());
    Some((words.chunks(3).map(|c| [c[0], c[1], c[2]].map(f32::from_bits)).collect(), edges, built))
}

/// What a way of building gives: its name, image, edges' parts and sources built.
type Way = (&'static str, Vec<[f32; 3]>, Vec<String>, Vec<String>);

/// Every way of building the shading (reference, CPU, GPU) of the scene seen from `eye` at
/// `at`, its view requesting textures where `textures`.
fn ways(eye: [f32; 3], at: [f32; 3], textures: bool, pictures: bool) -> Vec<Way> {
    ways_by(eye, at, pictures, textures, shaded)
}

/// [`ways`], the CPU's and GPU's graph (`body(false)`) and the reference's (`body(true)`) as
/// `body` gives them.
fn ways_by(eye: [f32; 3], at: [f32; 3], pictures: bool, textures: bool, body: impl Fn(bool) -> String) -> Vec<Way> {
    let mut out = vec![];
    for (name, reference, gpu) in [("reference", true, false), ("cpu", false, false), ("gpu", false, true)] {
        match image(&world_scene(eye, at, &body(reference), gpu, pictures, textures)) {
            Some((i, e, b)) => out.push((name, i, e, b)),
            None => eprintln!("{name}: no device, skipped"),
        }
    }
    out
}

fn close(a: [f32; 3], b: [f32; 3]) -> bool {
    a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 1e-6)
}

/// Each block's -z side straight on at the point 0.25 across, 0.75 up of its cell (place [0.75,
/// 0.25]), lit by the -z light 0.6: material 1 the checker's texel (3, 1), white; material 2 the
/// quarters' top right, green; material 3 its flat colour.
#[test]
fn textured_blocks_show_the_texel_at_the_place_hit_on_every_way() {
    for (x, want) in [(0.25, [0.6, 0.6, 0.6]), (2.25, [0.0, 0.6, 0.0]), (4.25, [0.3 * 0.6, 0.4 * 0.6, 0.75 * 0.6])] {
        let ways = ways([x, 0.75, -5.0], [x, 0.75, 0.5], true, true);
        for (name, img, edges, _) in &ways {
            let got = img[(MIDDLE * SIDE + MIDDLE) as usize];
            assert!(close(got, want), "{name} at x {x}: {got:?}, expected {want:?}");
            assert!(edges.iter().any(|e| e.contains("place")), "{name}: no edge holds the place: {edges:?}");
        }
        for (name, img, _, _) in &ways[1..] {
            assert!(img.iter().zip(&ways[0].1).all(|(a, b)| close(*a, *b)), "{name} differs from the reference at x {x}");
        }
    }
}

/// Seen from above and aside, several sides of each block: every way agrees with the reference
/// but for pixels on a texel's edge, and the picture differs from the flat colours left out.
#[test]
fn textured_blocks_seen_aslant_agree_with_the_reference() {
    let (eye, at) = ([-3.0, 4.0, -5.0], [2.5, 0.5, 0.5]);
    let on = ways(eye, at, true, true);
    for (name, img, _, _) in &on[1..] {
        let differ = img.iter().zip(&on[0].1).filter(|(a, b)| !close(**a, **b)).count();
        assert!(differ * 100 <= img.len(), "{name}: {differ} pixels differ from the reference");
    }
    let off = ways(eye, at, false, true);
    for ((name, a, _, _), (_, b, _, _)) in on.iter().zip(&off) {
        assert!(a != b, "{name}: textures change nothing");
    }
}

/// The planted textures: a map of seven rectangles of 3 by 3 texels side by side, rectangle `r`
/// at column 3r, its middle texel [`middle`] of r, the others white; materials 1 and 2 map
/// rectangle 0 on every face (one texture shared), material 3 rectangle 1 + s on face s (six
/// textures), in the stored form as the module of the type states it.
fn planted_textures(_: &[f64]) -> mr_parts::Feed {
    let mut words = vec![3];
    for m in 0..3u32 {
        for s in 0..6u32 {
            let r = if m < 2 { 0 } else { 1 + s };
            words.extend([r + 1, 3 * r, 0, 3, 3]);
        }
    }
    words.extend([21, 3]);
    for y in 0..3 {
        for x in 0..21u32 {
            let c = if y == 1 && x % 3 == 1 { middle(x / 3) } else { [1.0; 3] };
            words.extend(c.map(f32::to_bits));
        }
    }
    Box::new(move || words.clone())
}

/// The value of the world of [`world`] with [`planted_textures`] as its pictures (the member of
/// the type `pictures`), by members' paths.
fn with_planted_textures(path: &str) -> Option<mr_parts::NewFeed> {
    let ty = mr_core::input::stored_type(&mr_parts::library(), "pictures").expect("pictures").ty;
    let real = mr_parts::worlds().into_iter().find(|w| w.0 == world()).expect("the world").1;
    match real.members().iter().any(|m| m.0 == path && m.1.ty == ty) {
        true => Some(planted_textures),
        false => (real.feed)(path),
    }
}

/// The middle texel of the planted rectangle `r`.
fn middle(r: u32) -> [f32; 3] {
    [(r + 1) as f32 / 8.0, 0.5, 1.0 - (r + 1) as f32 / 8.0]
}

/// Each face looked at straight on at its middle shows its rectangle's middle texel, lit by the
/// face's light, on every way (reference, CPU, GPU) alike: the two materials sharing one
/// rectangle the same texel, the six faces of material 3 each its own.
#[test]
fn a_planted_map_is_read_through_each_face_s_mapping_on_every_way() {
    let mut all = mr_parts::worlds();
    all.retain(|w| w.0 == world());
    all[0].1.feed = with_planted_textures;
    // The world's lights per side (+x, -x, +y, -y, +z, -z).
    const LIGHT: [f32; 6] = [0.8, 0.7, 1.0, 0.4, 0.9, 0.6];
    let c = [4.5, 0.5, 0.5];
    let views = [
        ([0.5, 0.5, -5.0], [0.5, 0.5, 0.5], 5, middle(0)),
        ([2.5, 0.5, -5.0], [2.5, 0.5, 0.5], 5, middle(0)),
        ([8.0, 0.5, 0.5], c, 0, middle(1)),
        ([3.5, 0.5, 0.5], c, 1, middle(2)),
        ([4.5, 5.0, 0.45], c, 2, middle(3)),
        ([4.5, -4.0, 0.45], c, 3, middle(4)),
        ([4.5, 0.5, 5.0], c, 4, middle(5)),
        ([4.5, 0.5, -5.0], c, 5, middle(6)),
    ];
    for (eye, at, side, texel) in views {
        let want = texel.map(|t| t * LIGHT[side]);
        for (name, reference, gpu) in [("reference", true, false), ("cpu", false, false), ("gpu", false, true)] {
            let Some((img, _, _)) = image_among(&world_scene(eye, at, &shaded(reference), gpu, true, true), &all) else {
                eprintln!("{name}: no device, skipped");
                continue;
            };
            let got = img[(MIDDLE * SIDE + MIDDLE) as usize];
            assert!(close(got, want), "{name} on side {side} seen from {eye:?}: {got:?}, expected {want:?}");
        }
    }
}

/// What only code built with textures names: the pictures' WGSL type and texel function, the
/// scalar build's element functions made with them, the hits' place fields.
const TEXTURED: &[&str] = &["PictureWord", "texel", "textures::on", "Hit_orientation_place", "Place"];

/// Not requested by the view or no pictures fed (the graph as before textures), the shading is the
/// flat one on every way: the same image, the same sources built word for word, no edge holds the
/// place, no built source names the pictures or the place.
#[test]
fn without_textures_nothing_holds_the_place_or_reads_pictures() {
    let (eye, at) = ([-3.0, 4.0, -5.0], [2.5, 0.5, 0.5]);
    let off = ways(eye, at, false, true);
    let unfed = ways(eye, at, false, false);
    for ((name, a, ea, ba), (_, b, eb, bb)) in off.iter().zip(&unfed) {
        assert!(a == b, "{name}: left out and unfed differ");
        assert!(ba == bb, "{name}: left out builds other sources than unfed");
        assert!(*name == "reference" || !ba.is_empty(), "{name}: nothing built");
        for e in ea.iter().chain(eb) {
            assert!(!e.contains("place"), "{name}: {e}");
        }
        let all = ba.join("\n");
        for trace in TEXTURED {
            assert!(!all.contains(trace), "{name}: `{trace}` in a built source:\n{all}");
        }
    }
}

/// Through corner discovery, its hits made without a ray of its own cast per pixel: each block's
/// -z side straight on shows the texel at the place hit as primary rays do, and seen aslant
/// every way agrees with the reference but for pixels on a texel's edge or between agreeing
/// corners (lossy by design).
#[test]
fn corner_discovery_shows_the_texel_at_the_place_hit() {
    let body = |reference: bool| if reference { shaded(true) } else { cornered() };
    for (x, want) in [(0.25, [0.6, 0.6, 0.6]), (2.25, [0.0, 0.6, 0.0]), (4.25, [0.3 * 0.6, 0.4 * 0.6, 0.75 * 0.6])] {
        for (name, img, edges, _) in &ways_by([x, 0.75, -5.0], [x, 0.75, 0.5], true, true, body) {
            let got = img[(MIDDLE * SIDE + MIDDLE) as usize];
            assert!(close(got, want), "{name} at x {x}: {got:?}, expected {want:?}");
            assert!(edges.iter().any(|e| e.contains("place")), "{name}: no edge holds the place: {edges:?}");
        }
    }
    let on = ways_by([-3.0, 4.0, -5.0], [2.5, 0.5, 0.5], true, true, body);
    for (name, img, _, _) in &on[1..] {
        let differ = img.iter().zip(&on[0].1).filter(|(a, b)| !close(**a, **b)).count();
        assert!(differ * 100 <= img.len(), "{name}: {differ} pixels differ from the reference");
    }
}

/// The graph of corner rays rasterised, with pictures fed to its shading, and the library with
/// `planted`: the shipped component making the shaded hits, but its hits giving no place; with
/// `planted` in its place where `plant`.
fn planted(plant: bool) -> (String, mr_core::Library) {
    let shipped = include_str!("../../../graphs/discover-incremental.graph");
    let g = Graph::parse(shipped).unwrap_or_else(|e| panic!("{e}"));
    let edge = g.edges.iter().find(|e| e.to.node == "shade" && e.to.port == "hits").expect("shaded hits");
    let maker = g.nodes.iter().find(|n| n.id == edge.from.node).expect("its maker").component.clone();
    let text = format!("{}edge world -> shade.pictures\n", requesting_textures(shipped));
    let text = if plant { text.replace(&format!("= {maker}\n"), "= planted\n") } else { text };
    let mut lib = mr_parts::library();
    lib.components_mut().push((
        "planted",
        mr_core::component_maker(move || {
            let mut c = mr_parts::library().component(&maker).expect("shipped");
            for p in &mut c.outputs {
                p.gives.retain(|&g| g != "place");
            }
            c
        }),
    ));
    (text, lib)
}

/// A graph whose shaded hits come from corner rays, rasterised by a planted raster giving no
/// place, with pictures fed: textures are refused, the place being read of hits that do not
/// give it; not requested, it compiles; with the shipped raster, it compiles.
#[test]
fn textures_asked_of_hits_without_a_place_are_refused() {
    let (text, lib) = planted(true);
    assert!(text.contains("= planted\n"), "nothing planted:\n{text}");
    let g = Graph::parse(&text).unwrap_or_else(|e| panic!("{e}"));
    match Program::compile(&g, &lib) {
        Ok(_) => panic!("compiled"),
        Err(e) => {
            let said = e.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; ");
            assert!(said.contains("place"), "{said}");
        }
    }
    let off = text.replace(" textures=1", "");
    Program::compile(&Graph::parse(&off).unwrap(), &lib).unwrap_or_else(|e| panic!("{e:?}"));
    let (shipped, lib) = planted(false);
    Program::compile(&Graph::parse(&shipped).unwrap(), &lib).unwrap_or_else(|e| panic!("{e:?}"));
}

/// Components whose outputs of hits give no place, by what their metadata says they are
/// (`is`), each with why.
const PLACELESS: &[(&str, &str)] =
    &[("probe", "a probe of queries for the checks: its hits are a query's own answers, and a query never gives the place")];

/// Every shipped output of the type of hits some component reads the place of (what a shading
/// technique can take) gives it, carries an input of that type (passing on what it holds), or
/// is of a kind named in [`PLACELESS`] with its reason.
#[test]
fn every_output_of_hits_gives_the_place() {
    let lib = mr_parts::library();
    let made: Vec<_> = lib.components().iter().map(|(n, _)| (*n, lib.component(n).expect("made"))).collect();
    let read: Vec<_> = made.iter().flat_map(|(_, c)| &c.inputs).filter(|p| p.reads.iter().any(|r| r.0 == "place")).map(|p| p.ty).collect();
    assert!(!read.is_empty(), "no component reads the place");
    let mut missing = vec![];
    for (name, c) in &made {
        let states = |p: &mr_core::Port| read.contains(&p.ty);
        for out in c.outputs.iter().filter(|p| states(p)) {
            let passes = out.carries.iter().any(|i| c.inputs.iter().any(|p| p.name == *i && states(p)));
            let named = PLACELESS.iter().any(|&(is, _)| c.meta.contains(&("is", is)));
            if !out.gives.contains(&"place") && !passes && !named {
                missing.push(format!("{name}.{}", out.name));
            }
        }
    }
    assert!(missing.is_empty(), "outputs of hits giving no place: {missing:?}");
    assert!(PLACELESS.iter().all(|&(_, why)| !why.is_empty()));
}

/// Every shipped graph with pictures fed to each node reading the place builds on every device
/// it names, its shaders waited for: whatever makes its hits gives the place, in each language.
#[test]
fn every_shipped_graph_builds_with_textures() {
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let mut fed = 0;
    for entry in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs")).expect("graphs") {
        let path = entry.expect("entry").path();
        if path.extension().is_none_or(|e| e != "graph") {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("read");
        let g = Graph::parse(&text).unwrap_or_else(|e| panic!("{e}"));
        let mut more = String::new();
        for n in &g.nodes {
            let Some(c) = lib.component(&n.component) else { continue };
            let pictures = c.inputs.iter().find(|p| p.ty == mr_core::input::stored_type(&lib, "pictures").expect("pictures").ty);
            if let Some(p) = pictures.filter(|_| c.inputs.iter().any(|p| p.reads.iter().any(|r| r.0 == "place"))) {
                // A graph feeding the port itself is built as it stands.
                if !text.contains(&format!("-> {}.{}\n", n.id, p.name)) {
                    more.push_str(&format!("edge fed_pictures -> {}.{}\n", n.id, p.name));
                }
            }
        }
        let text = match more.is_empty() {
            true if text.contains(".pictures\n") => text,
            true => continue,
            false => format!("{}\ninput fed_pictures : world\n{more}", requesting_textures(&text)),
        };
        fed += 1;
        let g = Graph::parse(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
        let options = Options { builds: Builds::Wait, ..Options::default() };
        match Program::compile_with(&g, &lib, options) {
            Ok(_) => {}
            Err(e) if unopened(&e) => eprintln!("{}: no device, skipped", path.display()),
            Err(e) => panic!("{}: {e:?}", path.display()),
        }
    }
    assert!(fed > 0, "no graph shades with textures");
}

/// `text` with its view requesting textures (its input node `view` stating `textures=1`).
fn requesting_textures(text: &str) -> String {
    text.lines().map(|l| if l.starts_with("input view : camera data") { format!("{l} textures=1\n") } else { format!("{l}\n") }).collect()
}
