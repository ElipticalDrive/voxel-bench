//! Textures on blocks' faces, through the real graphs. So far the place on the face, a part of
//! hits given by whoever casts the rays from the hit's orientation: one block seen straight on
//! its -z and its +x side, on CPU and GPU, through primary rays and their reference; the place
//! at the middle pixel is known, and across the face u grows to the right of the picture and v
//! downwards, as the side is seen from outside. Names no part: the graphs do.
//!
//! Then the feature `textures` itself, on the world of textured blocks: shaded on CPU and GPU
//! against the reference, known texels at chosen pixels; left out (or no pictures fed), nothing
//! holds the place or builds the pictures. Hits made by corner discovery (no ray of its own per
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

// ---- The feature `textures`.

/// The world of textured blocks (blocks at x = 0, 2, 4 of materials 1, 2, 3), named by no
/// test: the one world feeding pictures.
fn world() -> &'static str {
    let ty = mr_core::input::stored_type(&mr_parts::library(), "Arc<Pictures>").expect("pictures").ty;
    let feeds: Vec<&str> = mr_parts::worlds().into_iter().filter(|w| w.1.feeds.iter().any(|f| f.0 == ty)).map(|w| w.0).collect();
    match feeds[..] {
        [one] => one,
        _ => panic!("one world feeds pictures; these do: {feeds:?}"),
    }
}

/// The world's inputs, its pictures fed when `pictures`, the eye at `eye` looking at `at`.
fn world_scene(eye: [f32; 3], at: [f32; 3], body: &str, gpu: bool, pictures: bool) -> String {
    let [x, y, z] = eye;
    let [tx, ty, tz] = at;
    let kernel = if gpu { "kernel gpu = gpu\n" } else { "" };
    let on = if gpu { " in gpu" } else { "" };
    let pics = if pictures { "input pictures : Arc<Pictures>\nedge pictures -> shade.pictures\n" } else { "" };
    format!(
        "{kernel}input view : View w={SIDE} h={SIDE} x={x} y={y} z={z} tx={tx} ty={ty} tz={tz}\n\
         input cells : Arc<Vec<Change>>\ninput colours : Arc<Vec<Material>>\ninput lighting : Lights\n\
         node cam = pinhole_camera\nnode store = dense_grid\n\
         edge view -> cam.view\nedge cells -> store.changes\n{}\
         edge colours -> shade.materials\nedge lighting -> shade.lights\nedge view -> shade.view\n{pics}",
        body.replace("ON", on)
    )
}

/// Shaded primary rays over the dda, or (`reference`) the reference rays, walk and shading;
/// `knob` on the output (`""`, ` textures=0`).
fn shaded(reference: bool, knob: &str) -> String {
    let nodes = if reference {
        "node walk = brute_walk\nnode prim = pixel_rays\nnode shade = material_shade\n"
    } else {
        "node walk = dda ON\nnode prim = primary ON\nnode shade = face_shade ON\n"
    };
    format!(
        "{nodes}edge store.volume -> walk.volume\n\
         edge cam.camera -> prim.camera\nedge walk.query -> prim.query\nedge view -> prim.view\n\
         edge prim.hits -> shade.hits\noutput image = shade.colour{knob}\n"
    )
}

/// Shaded hits of corner discovery over the dda: the tiles of the screen, split where their
/// corners disagree; `knob` on the output.
fn cornered(knob: &str) -> String {
    format!(
        "node walk = dda ON\nnode seed = screen_tiles\nnode prim = corner_discover ON\nnode shade = face_shade ON\n\
         edge store.volume -> walk.volume\nedge store.volume -> prim.volume\nedge cam.camera -> prim.camera\n\
         edge walk.query -> prim.query\nedge view -> seed.view\nedge seed.tiles -> prim.tiles\n\
         edge prim.children -> prim.tiles iterated\nedge view -> prim.view\n\
         edge prim.hits -> shade.hits\noutput image = shade.colour{knob}\n"
    )
}

/// An image's pixels (r, g, b), the edges' parts and the sources built.
type Shown = (Vec<[f32; 3]>, Vec<String>, Vec<String>);

/// What `text` shows, the world fed; `None` where the device does not open.
fn image(text: &str) -> Option<Shown> {
    let g = Graph::parse(text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    let sources = recorded::Sources::default();
    let options = Options { builds: Builds::Wait, ..Options::default() };
    let p = match Program::compile_with(&g, &recorded::library(&sources), options) {
        Ok(p) => p,
        Err(e) if unopened(&e) => return None,
        Err(e) => panic!("{e:?}\n{text}"),
    };
    let edges = p.edges().iter().filter(|e| !e.parts.is_empty()).map(|e| format!("{} {:?}", e.edge, e.parts)).collect();
    let mut p = Fed::with(p, world()).unwrap_or_else(|e| panic!("{e}"));
    mr_parts::set_size(&mut p, [SIDE, SIDE]).unwrap();
    let f = p.frame().unwrap_or_else(|e| panic!("{e}"));
    let words = f.into_iter().find(|o| o.name == "image").expect("image").words.to_vec();
    let built = std::mem::take(&mut *sources.lock().unwrap());
    Some((words.chunks(3).map(|c| [c[0], c[1], c[2]].map(f32::from_bits)).collect(), edges, built))
}

/// What a way of building gives: its name, image, edges' parts and sources built.
type Way = (&'static str, Vec<[f32; 3]>, Vec<String>, Vec<String>);

/// Every way of building the shading (reference, CPU, GPU) of the scene seen from `eye` at
/// `at`.
fn ways(eye: [f32; 3], at: [f32; 3], knob: &str, pictures: bool) -> Vec<Way> {
    ways_by(eye, at, pictures, |reference| shaded(reference, knob))
}

/// [`ways`], the CPU's and GPU's graph (`body(false)`) and the reference's (`body(true)`) as
/// `body` gives them.
fn ways_by(eye: [f32; 3], at: [f32; 3], pictures: bool, body: impl Fn(bool) -> String) -> Vec<Way> {
    let mut out = vec![];
    for (name, reference, gpu) in [("reference", true, false), ("cpu", false, false), ("gpu", false, true)] {
        match image(&world_scene(eye, at, &body(reference), gpu, pictures)) {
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
        let ways = ways([x, 0.75, -5.0], [x, 0.75, 0.5], "", true);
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
    let on = ways(eye, at, "", true);
    for (name, img, _, _) in &on[1..] {
        let differ = img.iter().zip(&on[0].1).filter(|(a, b)| !close(**a, **b)).count();
        assert!(differ * 100 <= img.len(), "{name}: {differ} pixels differ from the reference");
    }
    let off = ways(eye, at, " textures=0", true);
    for ((name, a, _, _), (_, b, _, _)) in on.iter().zip(&off) {
        assert!(a != b, "{name}: textures change nothing");
    }
}

/// What only code built with textures names: the pictures' WGSL type and texel function, the
/// scalar build's element functions made with them, the hits' place fields.
const TEXTURED: &[&str] = &["PictureWord", "texel", "textures::on", "Hit_orientation_place", "Place"];

/// Left out (`textures=0`) or no pictures fed (the graph as before textures), the shading is the
/// flat one on every way: the same image, the same sources built word for word, no edge holds the
/// place, no built source names the pictures or the place.
#[test]
fn without_textures_nothing_holds_the_place_or_reads_pictures() {
    let (eye, at) = ([-3.0, 4.0, -5.0], [2.5, 0.5, 0.5]);
    let off = ways(eye, at, " textures=0", true);
    let unfed = ways(eye, at, "", false);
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
    for pictures in [true, false] {
        let text = world_scene(eye, at, &shaded(false, if pictures { " textures=0" } else { "" }), false, pictures);
        let g = Graph::parse(&text).unwrap();
        let shown = mr_core::features::apply(&g, &mr_parts::library()).unwrap_or_else(|e| panic!("{e:?}"));
        let used = |s: &mr_core::features::Supported| s.supported.contains(&"textures") && !s.left_out.contains(&"textures");
        assert!(!shown.1.iter().any(used), "{pictures}: {:?}", shown.1);
        assert_eq!(shown.1.iter().any(|s| s.supported.contains(&"textures")), pictures, "{:?}", shown.1);
    }
}

/// Through corner discovery, its hits made without a ray of its own cast per pixel: each block's
/// -z side straight on shows the texel at the place hit as primary rays do, and seen aslant
/// every way agrees with the reference but for pixels on a texel's edge or between agreeing
/// corners (lossy by design).
#[test]
fn corner_discovery_shows_the_texel_at_the_place_hit() {
    let body = |reference: bool| if reference { shaded(true, "") } else { cornered("") };
    for (x, want) in [(0.25, [0.6, 0.6, 0.6]), (2.25, [0.0, 0.6, 0.0]), (4.25, [0.3 * 0.6, 0.4 * 0.6, 0.75 * 0.6])] {
        for (name, img, edges, _) in &ways_by([x, 0.75, -5.0], [x, 0.75, 0.5], true, body) {
            let got = img[(MIDDLE * SIDE + MIDDLE) as usize];
            assert!(close(got, want), "{name} at x {x}: {got:?}, expected {want:?}");
            assert!(edges.iter().any(|e| e.contains("place")), "{name}: no edge holds the place: {edges:?}");
        }
    }
    let on = ways_by([-3.0, 4.0, -5.0], [2.5, 0.5, 0.5], true, body);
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
    let text = format!("{shipped}input pictures : Arc<Pictures>\nedge pictures -> shade.pictures\n");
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
/// give it; left out, it compiles; with the shipped raster, it compiles.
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
    let off = text.replace("output image = shade.colour", "output image = shade.colour textures=0");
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
            let pictures = c.inputs.iter().find(|p| p.ty == mr_core::input::stored_type(&lib, "Arc<Pictures>").expect("pictures").ty);
            if let Some(p) = pictures.filter(|_| c.inputs.iter().any(|p| p.reads.iter().any(|r| r.0 == "place"))) {
                // A graph feeding the port itself is built as it stands.
                if !text.contains(&format!("-> {}.{}\n", n.id, p.name)) {
                    more.push_str(&format!("edge fed_pictures -> {}.{}\n", n.id, p.name));
                }
            }
        }
        let text = match more.is_empty() {
            true if text.contains(": Arc<Pictures>") => text,
            true => continue,
            false => format!("{text}\ninput fed_pictures : Arc<Pictures>\n{more}"),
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
