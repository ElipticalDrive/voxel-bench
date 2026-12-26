//! Mip levels: the reference shading, with the feature requested and the levels fed, shows a
//! far texture by its means (the rays' footprint requested too), without the feature the same
//! image as before; the feature requested with no levels fed is not supported (refused). Every
//! shader reads them so, on the CPU and on the GPU, and a mesh as a block: by how far its
//! coordinates go per unit of the world, where a copy of it is placed.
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
    image_among(g, &mr_parts::worlds())
}

/// [`image`], the world with pictures per side taken from `all`.
fn image_among(g: &BuiltStructure, all: &[(&'static str, mr_parts::World)]) -> Option<Vec<u32>> {
    let p = match compiled(g) {
        Ok(p) => p,
        Err(None) => return None,
        Err(Some(e)) => panic!("{e}\n{g}"),
    };
    let world = mr_testing::pictured_by_side().to_string();
    let chosen: Vec<(String, String)> = p.inputs().iter().map(|i| (i.0.clone(), world.clone())).collect();
    let feeder = mr_parts::feed::Feeder::among(all, &p.inputs(), &chosen);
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

/// The feed of the world with pictures per side, its list of the materials' colours empty.
fn colourless(path: &str) -> Option<mr_parts::NewFeed> {
    if path == "materials.colours" {
        return Some(|_| Box::new(Vec::new));
    }
    let worlds = mr_parts::worlds();
    (worlds.iter().find(|w| w.0 == mr_testing::pictured_by_side()).expect("the world").1.feed)(path)
}

/// Where the list of the materials' colours is empty a surface with a picture shows it all the
/// same, and one of none is black, in a shader of each node type, on the CPU and on the GPU: against the
/// image with the colours, a pixel is the same or black, and some that are the same show no sky.
#[test]
fn a_picture_shows_where_no_material_has_a_colour() {
    let _keep = mr_core::Keep::new();
    let mut all = mr_parts::worlds();
    all.retain(|w| w.0 == mr_testing::pictured_by_side());
    all[0].1.feed = colourless;
    for shader in ["face_shade", "lit_shade"] {
        for gpu in [false, true] {
            let g = shaded(shader, false, gpu);
            let (Some(with), Some(without)) = (image(&g), image_among(&g, &all)) else {
                eprintln!("{shader} gpu {gpu}: its devices cannot be opened here, skipped");
                continue;
            };
            let (with, without) = (with.as_chunks::<3>().0, without.as_chunks::<3>().0);
            let changed: Vec<_> = with.iter().zip(without).filter(|(a, b)| a != b).map(|(_, b)| b.map(f32::from_bits)).collect();
            assert!(changed.iter().all(|c| *c == [0.0; 3]), "{shader}, gpu {gpu}: {changed:?}");
            // The first pixel, a corner's, sees the sky.
            let pictured = with.iter().zip(without).filter(|(a, b)| a == b && **a != with[0] && a.map(f32::from_bits) != [0.0; 3]).count();
            assert!(pictured > 0, "{shader}, gpu {gpu}: no picture shows, {} pixels turned black", changed.len());
        }
    }
}

/// The feed of the world with pictures per side, its pictures one texture of 4 by 4 texels, each its
/// own colour, on every side of material 3 (the block at (4, 0, 0)); the others show none.
fn sixteen(path: &str) -> Option<mr_parts::NewFeed> {
    if path == "materials.pictures" {
        return Some(|_| Box::new(|| {
            // Per side its texture's number plus one, how it lies and its corners' coordinates.
            let corners = [0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0f32].map(f32::to_bits);
            let side = [1, 0].into_iter().chain(corners);
            let mut words = vec![3];
            words.extend([0; 2 * 6 * 10]);
            words.extend(side.cycle().take(6 * 10));
            // One texture, the whole map; its texels; nothing used as data.
            words.extend([1, 0, 0, 4, 4, 4, 4]);
            words.extend((0..16u8).flat_map(texel).map(f32::to_bits));
            words.push(0);
            words
        }));
    }
    let worlds = mr_parts::worlds();
    (worlds.iter().find(|w| w.0 == mr_testing::pictured_by_side()).expect("the world").1.feed)(path)
}

/// Texel `i` of the texture of [`sixteen`], row by row from its top left.
fn texel(i: u8) -> [f32; 3] {
    [f32::from(i) / 16.0, f32::from(i * 7 % 16) / 16.0, 0.5]
}

/// The -z side of the block of [`sixteen`], or in its place a square of two triangles showing its
/// picture as it does, `copies` of it where some are given, seen straight on at (4.3, 0.6) from
/// `far` away with mip levels: the pixel in the middle. `None` where the device does not open here.
fn middle(far: f32, mesh: Option<&[f32]>, parts: [&str; 5], gpu: bool) -> Option<[f32; 3]> {
    let [rays, shader, walk, tris, mapped] = parts;
    let g = built(|s| {
        let unit = gpu.then(|| s.unit(&["gpu"]));
        let view = s.input("camera data").named("view").field("w", f64::from(SIDE)).field("h", f64::from(SIDE));
        let view = view.field("x", 4.3).field("y", 0.6).field("z", -f64::from(far)).field("tx", 4.3).field("ty", 0.6).field("tz", 0);
        let view = view.field("textures", 1).field("mip_levels", 1).field("footprint", 1).field("lighting", 0);
        view.field("mesh_textures", i32::from(mesh.is_some()));
        let cells = s.input("world").named("cells");
        let cam = s.node("pinhole_camera").named("cam");
        let stage = |c: &str, id: &str| placed(s.node(c).named(id), unit);
        let (prim, shade, lv) = (stage(rays, "prim"), stage(shader, "shade"), s.node("picture_levels").named("lv"));
        cam.read("view", view);
        prim.read("camera", cam.out("camera"));
        prim.read("view", view);
        if let Some(copies) = mesh {
            let (square, tris, map) = (s.input("triangles").named("mesh"), s.node(tris).named("tris"), stage(mapped, "map"));
            tris.read("triangles", square);
            map.read("inner", tris.out("query"));
            map.read("triangles", square);
            map.read("view", view);
            if !copies.is_empty() {
                let copies = s.input("instances").named("copies");
                tris.read("instances", copies);
                map.read("instances", copies);
            }
            prim.read("query", map.out("query"));
        } else {
            let (store, walk) = (s.node("dense_grid").named("store"), stage(walk, "walk"));
            store.read("changes", cells);
            walk.read("volume", store.out("volume"));
            prim.read("query", walk.out("query"));
        }
        shade.read("hits", prim.out("hits"));
        lv.read("pictures", cells);
        for port in ["materials", "sky", "pictures"] {
            shade.read(port, cells);
        }
        shade.read("levels", lv.out("levels"));
        shade.read("view", view);
        s.output(shade.out("colour")).named("image");
    });
    // The side as it is seen from -z: its picture's top left at the block's greatest x and y.
    let corner = |[x, y]: [f32; 2]| ([x, y, 0.0], [5.0 - x, 1.0 - y]);
    let [a, b, c, d] = [[5.0, 1.0], [4.0, 1.0], [4.0, 0.0], [5.0, 0.0]].map(corner);
    let words = |t: [([f32; 3], [f32; 2]); 3]| -> Vec<u32> {
        let places = t.iter().flat_map(|c| c.0).map(f32::to_bits);
        places.chain([3, 1]).chain(t.iter().flat_map(|c| c.1).map(f32::to_bits)).collect()
    };
    let square = [words([a, b, c]), words([a, c, d])].concat();
    let mut worlds = mr_parts::worlds();
    worlds.retain(|w| w.0 == mr_testing::pictured_by_side());
    worlds[0].1.feed = sixteen;
    let fed = |p: Program| {
        let own = |name: &str| ["mesh", "copies"].contains(&name);
        let inputs: Vec<_> = p.inputs().iter().filter(|i| !own(&i.0)).cloned().collect();
        let chosen: Vec<_> = inputs.iter().map(|i| (i.0.clone(), worlds[0].0.to_string())).collect();
        let feeder = mr_parts::feed::Feeder::among(&worlds, &inputs, &chosen).unwrap_or_else(|e| panic!("{e}"));
        let mut p = Fed::of(p, feeder);
        let mut give = |name: &str, words: Vec<u32>| {
            let element = p.input_element(name).unwrap().clone();
            p.set_input(name, &element, words).unwrap();
        };
        if let Some(copies) = mesh {
            give("mesh", square);
            if !copies.is_empty() {
                give("copies", copies.iter().map(|x| x.to_bits()).collect());
            }
        }
        p
    };
    let shown = recorded::image(&g, [SIDE; 2], fed)?;
    Some(shown.0[(SIDE / 2 * SIDE + SIDE / 2) as usize])
}

/// A square of two triangles in a block's side's place, showing its picture as the side does, shows
/// at every distance the level the side shows: of its 4 texels across, a pixel covering 2 tan 30 /
/// 33 of the distance, 0.7 from 5 away (the texel itself), 2.8 from 20, 5.6 from 40 (level 2, the
/// mean of all). A copy four times as large has a texel per unit, 1.4 from 40 away: the texel itself,
/// at (0.7, 0.4) of the picture, column 2 and row 1.
#[test]
fn a_mesh_shows_the_level_of_the_texels_it_holds_per_unit() {
    let _keep = mr_core::Keep::new();
    let ways = [
        (["pixel_rays", "material_shade", "brute_walk", "triangle_walk", "mapped_reference"], false),
        (["primary", "face_shade", "dda", "triangle_bvh", "mapped_by_weights"], false),
        (["primary", "face_shade", "dda", "triangle_bvh", "mapped_by_weights"], true),
    ];
    let alike = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5);
    for (parts, gpu) in ways {
        let name = format!("{} gpu {gpu}", parts[1]);
        let Some(near) = middle(5.0, None, parts, gpu) else {
            eprintln!("{name}: no device, skipped");
            continue;
        };
        let all = (0..16u8).map(texel).fold([0.0; 3], |s, t| [0, 1, 2].map(|c| s[c] + t[c] / 16.0));
        assert!(alike(near, texel(6)), "{name}: {near:?}");
        for far in [5.0, 20.0, 40.0] {
            let [side, square] = [None, Some(&[][..])].map(|mesh| middle(far, mesh, parts, gpu).expect("opened before"));
            assert!(alike(side, square), "{name}, {far} away: the block's side {side:?}, the triangles {square:?}");
            assert_eq!(alike(side, texel(6)), far == 5.0, "{name}, {far} away: {side:?}");
            assert_eq!(alike(side, all), far == 40.0, "{name}, {far} away: {side:?}");
        }
        // Scaled by 4 about the point looked at.
        let larger = [4.0, 0.0, 0.0, -12.9, 0.0, 4.0, 0.0, -1.8, 0.0, 0.0, 4.0, 0.0];
        let copy = middle(40.0, Some(&larger), parts, gpu).expect("opened before");
        assert!(alike(copy, texel(6)), "{name}: the larger copy shows {copy:?}");
        // z going up by 3 per x, 4 times as high: 4 / sqrt(10) texels per unit across it, 1 up it,
        // the ray wider on it by sqrt(10): 0.7 of them from 5 away, 2.2 were it not placed so.
        let slanted = [1.0, 0.0, 0.0, 0.0, 0.0, 4.0, 0.0, -1.8, 3.0, 0.0, 1.0, -12.9];
        let copy = middle(5.0, Some(&slanted), parts, gpu).expect("opened before");
        assert!(alike(copy, texel(6)), "{name}: the slanted copy shows {copy:?}");
    }
}
