//! Textures on blocks' faces, through the real structures. So far the place on the face, a part of
//! hits given by whoever casts the rays from the hit's orientation: one block seen straight on
//! its -z and its +x side, on CPU and GPU, through primary rays and their reference; the place
//! at the middle pixel is known, and across the face u grows to the right of the picture and v
//! downwards, as the side is seen from outside. Names no part: the structures do.
//!
//! Then the feature `textures` itself, on the world of textured blocks: known texels at
//! chosen pixels, on CPU, GPU and by the types' references; not requested by the view (or no
//! pictures fed), nothing holds the place or builds the pictures. Hits made by corner discovery (no ray of its own per
//! pixel cast) show the same texels. A structure whose hits come from a producer giving no place
//! asks textures in vain, and every shipped output of hits gives the place.
use mr_testing::unopened;

use mr_core::{Builds, BuiltStructure, Options, Program};
use mr_parts::Fed;
use mr_testing::recorded;
use mr_core::structure::{Input, InputSpec, Node, Structure, Unit};
use mr_testing::{built, link, placed, set_field};

const SIDE: u32 = 33;
const MIDDLE: u32 = SIDE / 2;

/// A scene's camera and storage, the inputs they read, and the unit the stages after them run
/// in.
#[derive(Clone, Copy)]
struct Scene<'s> {
    s: &'s Structure,
    view: Input<'s>,
    cells: Input<'s>,
    cam: Node<'s>,
    store: Node<'s>,
    unit: Option<Unit<'s>>,
}

impl<'s> Scene<'s> {
    /// The node `id` of `component`, in the scene's unit.
    fn stage(self, component: &str, id: &str) -> Node<'s> {
        placed(self.s.node(component).named(id), self.unit)
    }

    /// `prim` casting the camera's rays through the walk of the storage, `walk`.
    fn cast(self, walk: Node<'s>, prim: Node<'s>) {
        walk.read("volume", self.store.out("volume"));
        prim.read("camera", self.cam.out("camera"));
        prim.read("query", walk.out("query"));
        prim.read("view", self.view);
    }
}

/// The camera at `eye` looking at `at` over the storage of the world input `cells`; on the GPU
/// (`gpu`) the stages in unit `gpu`.
fn viewing(s: &Structure, eye: [f32; 3], at: [f32; 3], gpu: bool) -> Scene<'_> {
    let unit = gpu.then(|| s.unit(&["gpu"]));
    let [x, y, z] = eye.map(f64::from);
    let [tx, ty, tz] = at.map(f64::from);
    let side = f64::from(SIDE);
    let fields = [("w", side), ("h", side), ("x", x), ("y", y), ("z", z)];
    let view = fields
        .into_iter()
        .chain([("tx", tx), ("ty", ty), ("tz", tz)])
        .fold(s.input("camera data").named("view"), |view, (name, v)| view.field(name, v));
    let cells = s.input("world").named("cells");
    let cam = s.node("pinhole_camera").named("cam");
    let store = s.node("dense_grid").named("store");
    cam.read("view", view);
    store.read("changes", cells);
    Scene { s, view, cells, cam, store, unit }
}

/// The block at cell (0, 0, 0), the eye looking at the point `at` of a side, its hits the output
/// `hits`: primary rays over the dda, or (`reference`) the reference rays over the reference
/// walk.
fn block(eye: [f32; 3], at: [f32; 3], reference: bool, gpu: bool) -> BuiltStructure {
    built(|s| {
        let scene = viewing(s, eye, at, gpu);
        for (field, v) in [("cx", 0), ("cy", 0), ("cz", 0), ("material", 1)] {
            scene.cells.field(field, v);
        }
        let (walk, prim) = match reference {
            true => ("brute_walk", "pixel_rays"),
            false => ("dda", "primary"),
        };
        let (walk, prim) = (scene.stage(walk, "walk"), scene.stage(prim, "prim"));
        scene.cast(walk, prim);
        s.output(prim.out("hits")).named("hits");
    })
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
fn hits(g: &BuiltStructure) -> Option<Vec<Pixel>> {
    let mut p = match Program::compile(g, &mr_parts::library()) {
        Ok(p) => p,
        Err(e) if unopened(&e) => return None,
        Err(e) => panic!("{e:?}\n{g}"),
    };
    mr_parts::set_size(&mut p, [SIDE, SIDE]).unwrap();
    let f = p.next_stored().unwrap_or_else(|e| panic!("{e}"));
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
/// the middle pixel's place is `want`, u grows to the right and v downwards, and a miss holds no
/// place.
fn seen(eye: [f32; 3], look: [f32; 3], n: [f32; 3], want: [f32; 2]) {
    let mut ways: Vec<(&str, Vec<Pixel>)> = vec![];
    for (name, reference, gpu) in [("reference", true, false), ("cpu", false, false), ("gpu", false, true)] {
        match hits(&block(eye, look, reference, gpu)) {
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

/// The world's scene seen from `eye` at `at`, its view lit and requesting textures where
/// `textures`, shaded by what `body` adds (the shading node it returns), pictures fed to it where
/// `pictures`; on the GPU (`gpu`) the stages in unit `gpu`.
fn world_scene(
    eye: [f32; 3],
    at: [f32; 3],
    body: impl for<'s> Fn(Scene<'s>) -> Node<'s>,
    gpu: bool,
    pictures: bool,
    textures: bool,
) -> BuiltStructure {
    built(|s| {
        let scene = viewing(s, eye, at, gpu);
        scene.view.field("lighting", 1);
        if textures {
            scene.view.field("textures", 1);
        }
        let shade = body(scene);
        shade.read("materials", scene.cells);
        shade.read("sky", scene.cells);
        shade.read("view", scene.view);
        if pictures {
            shade.read("pictures", scene.cells);
        }
    })
}

/// Shaded primary rays over the dda, or (`reference`) the reference rays, walk and shading: the
/// output `image`, and the shading.
fn shaded(scene: Scene<'_>, reference: bool) -> Node<'_> {
    let [walk, prim, shade] = match reference {
        true => ["brute_walk", "pixel_rays", "material_shade"],
        false => ["dda", "primary", "face_shade"],
    };
    let walk = scene.stage(walk, "walk");
    let prim = scene.stage(prim, "prim");
    let shade = scene.stage(shade, "shade");
    scene.cast(walk, prim);
    shade.read("hits", prim.out("hits"));
    scene.s.output(shade.out("colour")).named("image");
    shade
}

/// Shaded hits of corner discovery over the dda: the tiles of the screen, split where their
/// corners disagree.
fn cornered(scene: Scene<'_>) -> Node<'_> {
    let walk = scene.stage("dda", "walk");
    let seed = scene.s.node("screen_tiles").named("seed");
    let prim = scene.stage("corner_discover", "prim");
    let shade = scene.stage("face_shade", "shade");
    walk.read("volume", scene.store.out("volume"));
    prim.read("volume", scene.store.out("volume"));
    prim.read("camera", scene.cam.out("camera"));
    prim.read("query", walk.out("query"));
    seed.read("view", scene.view);
    prim.read("first", seed.out("tiles"));
    prim.read("tiles", prim.out("children")).iterated();
    prim.read("view", scene.view);
    shade.read("hits", prim.out("hits"));
    scene.s.output(shade.out("colour")).named("image");
    shade
}

/// An image's pixels (r, g, b), the edges' parts and the sources built.
type Shown = (Vec<[f32; 3]>, Vec<String>, Vec<String>);

/// What `g` shows, the world fed; `None` where the device does not open.
fn image(g: &BuiltStructure) -> Option<Shown> {
    image_among(g, &mr_parts::worlds())
}

/// [`image`], the world of that name taken from `all`.
fn image_among(g: &BuiltStructure, all: &[(&'static str, mr_parts::World)]) -> Option<Shown> {
    let fed = |p: Program| {
        let chosen: Vec<(String, String)> = p.inputs().iter().map(|i| (i.0.clone(), world().to_string())).collect();
        let feeder = mr_parts::feed::Feeder::among(all, &p.inputs(), &chosen).unwrap_or_else(|e| panic!("{e}"));
        Fed::of(p, feeder)
    };
    let (pixels, edges, built) = recorded::image(g, [SIDE, SIDE], fed)?;
    Some((pixels, edges.iter().map(|(edge, parts)| format!("{edge} {parts:?}")).collect(), built))
}

/// What a way of building gives: its name, image, edges' parts and sources built.
type Way = (&'static str, Vec<[f32; 3]>, Vec<String>, Vec<String>);

/// Every way of building the shading (reference, CPU, GPU) of the scene seen from `eye` at
/// `at`, its view requesting textures where `textures`.
fn ways(eye: [f32; 3], at: [f32; 3], textures: bool, pictures: bool) -> Vec<Way> {
    ways_by(eye, at, pictures, textures, shaded)
}

/// [`ways`], the CPU's and GPU's structure (`body(.., false)`) and the reference's
/// (`body(.., true)`) as `body` gives them.
fn ways_by(
    eye: [f32; 3],
    at: [f32; 3],
    pictures: bool,
    textures: bool,
    body: impl for<'s> Fn(Scene<'s>, bool) -> Node<'s>,
) -> Vec<Way> {
    let mut out = vec![];
    for (name, reference, gpu) in [("reference", true, false), ("cpu", false, false), ("gpu", false, true)] {
        let g = world_scene(eye, at, |scene| body(scene, reference), gpu, pictures, textures);
        match image(&g) {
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
    }
}

/// The words of a mapping, in the stored form as the module of the type states it: texture `id`
/// with the coordinates `corners`, its whole picture lying the way `turn`.
fn mapping(id: u32, turn: u32, corners: [[f32; 2]; 4]) -> Vec<u32> {
    [id + 1, turn].into_iter().chain(corners.as_flattened().iter().map(|c| c.to_bits())).collect()
}

/// The corners' coordinates of a face stating none.
const SQUARE: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];

/// The planted textures: a map of seven rectangles of 3 by 3 texels side by side, rectangle `r`
/// at column 3r, its middle texel [`middle`] of r, the others white; materials 1 and 2 map
/// rectangle 0 on every face (one texture shared), material 3 rectangle 1 + s on face s (six
/// textures), in the stored form.
fn planted_textures(_: &[f64]) -> mr_parts::Feed {
    let mut words = vec![3];
    for m in 0..3u32 {
        for s in 0..6u32 {
            words.extend(mapping(if m < 2 { 0 } else { 1 + s }, 0, SQUARE));
        }
    }
    words.push(7);
    words.extend((0..7).flat_map(|r| [3 * r, 0, 3, 3]));
    words.extend([21, 3]);
    for y in 0..3 {
        for x in 0..21u32 {
            let c = if y == 1 && x % 3 == 1 { middle(x / 3) } else { [1.0; 3] };
            words.extend(c.map(f32::to_bits));
        }
    }
    Box::new(move || words.clone())
}

/// The value of the world of [`world`] with [`planted_textures`] as its pictures, by members'
/// paths.
fn with_planted_textures(path: &str) -> Option<mr_parts::NewFeed> {
    with_pictures(planted_textures, path)
}

/// The value of the world of [`world`] with `planted` as its pictures (the member of the type
/// `pictures`), by members' paths.
fn with_pictures(planted: mr_parts::NewFeed, path: &str) -> Option<mr_parts::NewFeed> {
    let ty = mr_core::input::stored_type(&mr_parts::library(), "pictures").expect("pictures").ty;
    let real = mr_parts::worlds().into_iter().find(|w| w.0 == world()).expect("the world").1;
    match real.members().iter().any(|m| m.0 == path && m.1.ty == ty) {
        true => Some(planted),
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
            let Some((img, _, _)) = image_among(&world_scene(eye, at, |scene| shaded(scene, reference), gpu, true, true), &all) else {
                eprintln!("{name}: no device, skipped");
                continue;
            };
            let got = img[(MIDDLE * SIDE + MIDDLE) as usize];
            assert!(close(got, want), "{name} on side {side} seen from {eye:?}: {got:?}, expected {want:?}");
        }
    }
}

/// One texel of each quarter of the picture [`laid_textures`] plants: top left, top right, bottom
/// left, bottom right.
const QUARTERS: [[f32; 3]; 4] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 1.0, 0.0]];

/// The stored form of one picture of 2 by 2, [`QUARTERS`], at column 1 of row 1 of a map of 3 by 3,
/// the others white, its corners on the faces of materials 1 and 2 and on each side of material 3
/// the mappings `one`, `two` and `three`.
fn quartered(one: &[u32], two: &[u32], three: [&[u32]; 6]) -> mr_parts::Feed {
    let mut words = vec![3];
    words.extend(one.repeat(6));
    words.extend(two.repeat(6));
    words.extend(three.into_iter().flatten());
    words.extend([1, 1, 1, 2, 2, 3, 3]);
    for (x, y) in (0..3).flat_map(|y| (0..3).map(move |x| (x, y))) {
        let c = if x > 0 && y > 0 { QUARTERS[2 * (y - 1) + x - 1] } else { [1.0; 3] };
        words.extend(c.map(f32::to_bits));
    }
    words.push(0);
    Box::new(move || words.clone())
}

/// Planted textures ([`quartered`]), the picture's corners on the faces: material 1 turned by a quarter (the face's top left
/// shows the picture's top right), material 2 mirrored, material 3 from 0.2 to 0.4 on -z, the
/// same turned by half on +x, and from 0 to 2 on -x.
fn laid_textures(_: &[f64]) -> mr_parts::Feed {
    let quarter = mapping(0, 3, [[1.0, 0.0], [1.0, 1.0], [0.0, 1.0], [0.0, 0.0]]);
    let mirrored = mapping(0, 2, [[1.0, 0.0], [0.0, 0.0], [0.0, 1.0], [1.0, 1.0]]);
    let part = mapping(0, 0, [[0.2, 0.2], [0.4, 0.2], [0.4, 0.4], [0.2, 0.4]]);
    let half = mapping(0, 6, [[0.4, 0.4], [0.2, 0.4], [0.2, 0.2], [0.4, 0.2]]);
    let twice = mapping(0, 0, [[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]]);
    let plain = mapping(0, 0, SQUARE);
    quartered(&quarter, &mirrored, [&half, &twice, &plain, &plain, &plain, &part])
}

/// Each face looked at straight on at its place [0.75, 0.25] shows the texel its corners bring
/// there, the picture once and whole, on every way (reference, CPU, GPU): turned by a quarter the
/// bottom right, mirrored the top left, a part of the picture stated (0.2 to 0.4) the top right as
/// stating none, that part turned by half the bottom left, and coordinates past the picture's
/// edge (0 to 2) the top right, not a picture repeated.
#[test]
fn a_face_shows_its_whole_picture_as_its_corners_lie_on_every_way() {
    let mut all = mr_parts::worlds();
    all.retain(|w| w.0 == world());
    all[0].1.feed = |path| with_pictures(laid_textures, path);
    let views = [
        ("turned by a quarter", [0.25, 0.75, -5.0], [0.25, 0.75, 0.5], 0.6, 3),
        ("mirrored", [2.25, 0.75, -5.0], [2.25, 0.75, 0.5], 0.6, 0),
        ("from 0.2 to 0.4", [4.25, 0.75, -5.0], [4.25, 0.75, 0.5], 0.6, 1),
        ("from 0.2 to 0.4, turned by half", [8.0, 0.75, 0.25], [4.5, 0.75, 0.25], 0.8, 2),
        ("from 0 to 2", [3.5, 0.75, 0.75], [4.5, 0.75, 0.75], 0.7, 1),
    ];
    let mut wrong = vec![];
    for (how, eye, at, light, quarter) in views {
        let want = QUARTERS[quarter].map(|t| t * light);
        for (name, reference, gpu) in [("reference", true, false), ("cpu", false, false), ("gpu", false, true)] {
            let Some((img, _, _)) = image_among(&world_scene(eye, at, |scene| shaded(scene, reference), gpu, true, true), &all) else {
                eprintln!("{name}: no device, skipped");
                continue;
            };
            let got = img[(MIDDLE * SIDE + MIDDLE) as usize];
            if !close(got, want) {
                wrong.push(format!("{how}, {name}: {got:?}, expected {want:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Planted textures ([`quartered`]) whose corners on material 3 are, on -z from 0.2 to 0.4, on -x
/// from 0 to 2, on +x and +z a trapezoid, its bottom right at the middle of the picture's bottom.
fn stated_textures(_: &[f64]) -> mr_parts::Feed {
    let part = mapping(0, 0, [[0.2, 0.2], [0.4, 0.2], [0.4, 0.4], [0.2, 0.4]]);
    let twice = mapping(0, 0, [[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]]);
    let trapezoid = mapping(0, 0, [[0.0, 0.0], [1.0, 0.0], [0.5, 1.0], [0.0, 1.0]]);
    let plain = mapping(0, 0, SQUARE);
    quartered(&plain, &plain, [&trapezoid, &twice, &plain, &plain, &trapezoid, &part])
}

/// The coordinates its mesh gives a trapezoid of [`stated_textures`] at a place `[u, v]`: of the
/// two triangles of the face, cut from its top left to its bottom right or (`otherwise`) from its
/// top right to its bottom left, the corners' coordinates by the place's weights in the one it
/// lies in.
fn of_the_mesh([u, v]: [f32; 2], otherwise: bool) -> [f32; 2] {
    let [a, b, c, d] = [[0.0, 0.0], [1.0, 0.0], [0.5, 1.0], [0.0, 1.0f32]];
    let weighted = |p: [([f32; 2], f32); 3]| [0, 1].map(|i| p.iter().map(|(c, w)| c[i] * w).sum::<f32>());
    match (otherwise, if otherwise { u + v < 1.0 } else { u > v }) {
        (false, true) => weighted([(a, 1.0 - u), (b, u - v), (c, v)]),
        (false, false) => weighted([(a, 1.0 - v), (d, v - u), (c, u)]),
        (true, true) => weighted([(a, 1.0 - u - v), (b, u), (d, v)]),
        (true, false) => weighted([(c, u + v - 1.0), (b, 1.0 - v), (d, 1.0 - u)]),
    }
}

/// With `fractional_coordinates` requested a face shows its picture at the coordinates its corners
/// state, on every way (reference, CPU, GPU): from 0.2 to 0.4 that part alone, from 0 to 2 the
/// picture four times, a trapezoid what a mesh of the face's two triangles shows, on a side cut
/// along either diagonal, where one stretched evenly over the square would show another texel;
/// not requested, the picture once, whole. The shader built without the feature reads no corner.
#[test]
fn a_face_shows_its_picture_at_the_coordinates_stated_where_requested() {
    let _keep = mr_core::Keep::new();
    let mut all = mr_parts::worlds();
    all.retain(|w| w.0 == world());
    all[0].1.feed = |path| with_pictures(stated_textures, path);
    // Per side its light, and the eye and the point looked at for a place on it.
    type Looked = fn([f32; 2]) -> ([f32; 3], [f32; 3]);
    let sides: [(&str, f32, Looked); 4] = [
        ("from 0.2 to 0.4", 0.6, |[u, v]| ([5.0 - u, 1.0 - v, -5.0], [5.0 - u, 1.0 - v, 0.5])),
        ("from 0 to 2", 0.7, |[u, v]| ([3.5, 1.0 - v, u], [4.5, 1.0 - v, u])),
        ("a trapezoid on +x", 0.8, |[u, v]| ([8.0, 1.0 - v, 1.0 - u], [4.5, 1.0 - v, 1.0 - u])),
        ("a trapezoid on +z", 0.9, |[u, v]| ([4.0 + u, 1.0 - v, 5.0], [4.0 + u, 1.0 - v, 0.5])),
    ];
    let quarter = |[u, v]: [f32; 2]| usize::from(u > 0.5) + 2 * usize::from(v > 0.5);
    // Per side the place looked at and the quarter of the picture there with the feature.
    let mut views = vec![(0, [0.75, 0.25], 0), (0, [0.25, 0.75], 0), (0, [0.75, 0.75], 0)];
    views.extend([[0.1, 0.1], [0.6, 0.1], [0.1, 0.6], [0.6, 0.6]].map(|p| (1, p, 0)));
    views.extend([[0.8, 0.7], [0.7, 0.8], [0.3, 0.6]].map(|p| (2, p, quarter(of_the_mesh(p, false)))));
    views.extend([[0.8, 0.7], [0.9, 0.2], [0.3, 0.6]].map(|p| (3, p, quarter(of_the_mesh(p, true)))));
    // The two cuts tell apart, and from the square stretched evenly ([0.8 - 0.8 0.7 / 2, 0.7]).
    assert_eq!((quarter(of_the_mesh([0.8, 0.7], false)), quarter([0.52, 0.7])), (2, 3));
    assert!(of_the_mesh([0.8, 0.7], true)[0] > 0.54);
    let mut wrong = vec![];
    for (side, place, stated) in views {
        let (how, light, looked) = &sides[side];
        let (eye, at) = looked(place);
        for (fractional, quarter) in [(true, stated), (false, quarter(place))] {
            let want = QUARTERS[quarter].map(|t| t * light);
            for (name, reference, gpu) in [("reference", true, false), ("cpu", false, false), ("gpu", false, true)] {
                let mut g = world_scene(eye, at, |scene| shaded(scene, reference), gpu, true, true);
                set_field(&mut g, "view", "fractional_coordinates", fractional.then_some(1.0));
                let Some((img, _, built)) = image_among(&g, &all) else {
                    eprintln!("{name}: no device, skipped");
                    continue;
                };
                let got = img[(MIDDLE * SIDE + MIDDLE) as usize];
                if !close(got, want) {
                    wrong.push(format!("{how} at {place:?}, fractional {fractional}, {name}: {got:?}, expected {want:?}"));
                }
                if gpu {
                    assert_eq!(built.iter().any(|b| b.contains("stated_corner")), fractional, "{how}: the shader's read of the corners");
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// What only code built with textures names: the pictures' WGSL type and texel function, the
/// scalar build's element functions made with them, the hits' place fields.
const TEXTURED: &[&str] = &["PictureWord", "texel", "textures::on", "Hit_orientation_place", "Place"];

/// Not requested by the view or no pictures fed (the structure as before textures), every
/// way builds the same sources word for word, no edge holds the place, no built source names the
/// pictures or the place.
#[test]
fn without_textures_nothing_holds_the_place_or_reads_pictures() {
    let (eye, at) = ([-3.0, 4.0, -5.0], [2.5, 0.5, 0.5]);
    let off = ways(eye, at, false, true);
    let unfed = ways(eye, at, false, false);
    for ((name, _, ea, ba), (_, _, eb, bb)) in off.iter().zip(&unfed) {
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
/// -z side straight on shows the texel at the place hit.
#[test]
fn corner_discovery_shows_the_texel_at_the_place_hit() {
    fn body(scene: Scene<'_>, reference: bool) -> Node<'_> {
        if reference { shaded(scene, true) } else { cornered(scene) }
    }
    for (x, want) in [(0.25, [0.6, 0.6, 0.6]), (2.25, [0.0, 0.6, 0.0]), (4.25, [0.3 * 0.6, 0.4 * 0.6, 0.75 * 0.6])] {
        for (name, img, edges, _) in &ways_by([x, 0.75, -5.0], [x, 0.75, 0.5], true, true, body) {
            let got = img[(MIDDLE * SIDE + MIDDLE) as usize];
            assert!(close(got, want), "{name} at x {x}: {got:?}, expected {want:?}");
            assert!(edges.iter().any(|e| e.contains("place")), "{name}: no edge holds the place: {edges:?}");
        }
    }
}

/// The structure of corner rays rasterised, with pictures fed to its shading, and the library with
/// `planted`: the shipped component making the shaded hits, but its hits giving no place; with
/// `planted` in its place where `plant`.
fn planted(plant: bool) -> (BuiltStructure, mr_core::Library) {
    let mut g = mr_testing::structure("discover-incremental");
    let edge = g.edges.iter().find(|e| e.to.node == "shade" && e.to.port == "hits").expect("shaded hits");
    let maker = g.nodes.iter().find(|n| n.id == edge.from.node).expect("its maker").component.clone();
    set_field(&mut g, "view", "textures", Some(1.0));
    g.edges.push(link("world", "shade.pictures"));
    if plant {
        g.nodes.iter_mut().filter(|n| n.component == maker).for_each(|n| n.component = "planted".into());
    }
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
    (g, lib)
}

/// A structure whose shaded hits come from corner rays, rasterised by a planted raster giving no
/// place, with pictures fed: textures are refused, the place being read of hits that do not
/// give it; not requested, it compiles; with the shipped raster, it compiles.
#[test]
fn textures_asked_of_hits_without_a_place_are_refused() {
    let (g, lib) = planted(true);
    assert!(g.nodes.iter().any(|n| n.component == "planted"), "nothing planted:\n{g}");
    match Program::compile(&g, &lib) {
        Ok(_) => panic!("compiled"),
        Err(e) => {
            let said = mr_core::compile::said(&e);
            assert!(said.contains("place"), "{said}");
        }
    }
    let mut off = g.clone();
    set_field(&mut off, "view", "textures", None);
    Program::compile(&off, &lib).unwrap_or_else(|e| panic!("{e:?}"));
    let (shipped, lib) = planted(false);
    Program::compile(&shipped, &lib).unwrap_or_else(|e| panic!("{e:?}"));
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

/// Every shipped structure with pictures fed to each node reading the place builds on every device
/// it names, its shaders waited for: whatever makes its hits gives the place, in each language.
#[test]
fn every_shipped_structure_builds_with_textures() {
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let mut fed = 0;
    for (name, mut g) in mr_testing::shipped() {
        let mut more = vec![];
        for n in &g.nodes {
            let Some(c) = lib.component(&n.component) else { continue };
            let pictures = c.inputs.iter().find(|p| p.ty == mr_core::input::stored_type(&lib, "pictures").expect("pictures").ty);
            if let Some(p) = pictures.filter(|_| c.inputs.iter().any(|p| p.reads.iter().any(|r| r.0 == "place"))) {
                // A structure feeding the port itself is built as it stands.
                let port = format!("{}.{}", n.id, p.name);
                if !g.edges.iter().any(|e| e.to == mr_testing::end(&port)) {
                    more.push(link("fed_pictures", &port));
                }
            }
        }
        if !more.is_empty() {
            set_field(&mut g, "view", "textures", Some(1.0));
            let (name, ty) = ("fed_pictures".into(), "world".into());
            g.inputs.push(InputSpec { name, ty, fields: vec![], knobs: vec![], places: Default::default() });
            g.edges.extend(more);
        } else if !g.edges.iter().any(|e| e.to.port == "pictures") {
            continue;
        }
        fed += 1;
        let options = Options { builds: Builds::Wait, ..Options::default() };
        match Program::compile_with(&g, &lib, options) {
            Ok(_) => {}
            Err(e) if unopened(&e) => eprintln!("{name}: no device, skipped"),
            Err(e) => panic!("{name}: {e:?}"),
        }
    }
    assert!(fed > 0, "no structure shades with textures");
}


