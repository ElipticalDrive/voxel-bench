//! Pictures through a shading lit by the world's lights, one technique for all: on the world of
//! textured blocks the texel at the place hit, known at chosen pixels, is what the lights light,
//! on the CPU, the GPU and by the type's reference; left out by the view or no pictures fed, the
//! same sources, none naming the pictures or the place. A mesh of triangles stating their coordinates
//! shows its texels beside the blocks, over copies of it too; without the feature `mesh_textures`
//! nothing of them is built. (Shading by the side's light
//! alone: textures.rs. That every technique reads its texels as its type's reference does is
//! the component checks', which run each with the feature `textures` and without.)
use mr_core::{BuiltStructure, Program};
use mr_parts::{Fed, Feeder};
use mr_testing::{built, placed, recorded, spine};

const SIDE: u32 = 33;
const MIDDLE: usize = (SIDE / 2 * SIDE + SIDE / 2) as usize;

/// The one light's strength in each colour, a direction light shining towards -z.
const STRENGTH: f32 = 0.4;

/// The ways of showing it: name, walk, rays, shares of the light, shading, whether on the GPU.
const WAYS: [(&str, [&str; 4], bool); 3] = [
    ("reference", ["brute_walk", "pixel_rays", "share_reference", "lit_reference"], false),
    ("cpu", ["dda", "primary", "light_rays", "lit_shade"], false),
    ("gpu", ["dda", "primary", "light_rays", "lit_shade"], true),
];

/// The feed of the world whose pictures differ by side (blocks at x = 0, 2, 4 of materials 1, 2,
/// 3), its lights one direction light towards -z of strength [`STRENGTH`], by members' paths.
fn lit(path: &str) -> Option<mr_parts::NewFeed> {
    if path == "lighting.lights" {
        // Kind, direction, strength, angular size, half-edges.
        return Some(|_| Box::new(|| {
            let numbers = [0.0, 0.0, -1.0, STRENGTH, STRENGTH, STRENGTH].into_iter().chain([0.0; 7]);
            std::iter::once(1).chain(numbers.map(f32::to_bits)).collect()
        }));
    }
    let worlds = mr_parts::worlds();
    (worlds.iter().find(|w| w.0 == mr_testing::pictured_by_side()).expect("the world").1.feed)(path)
}

/// The world of [`lit`] seen from `eye` looking at `at` by `parts` (a way's walk, rays,
/// shares and shading), the view requesting textures where `textures`, pictures fed where `pictures`.
fn scene(eye: [f32; 3], at: [f32; 3], parts: [&str; 4], gpu: bool, textures: bool, pictures: bool) -> BuiltStructure {
    built(|s| {
        let unit = gpu.then(|| s.unit(&["gpu"]));
        let pose = ["x", "y", "z", "tx", "ty", "tz"].into_iter().zip(eye.into_iter().chain(at).map(f64::from));
        let side = f64::from(SIDE);
        let view = pose.fold(s.input("camera data").named("view").field("w", side).field("h", side), |v, (name, x)| v.field(name, x));
        view.field("lighting", 1);
        if textures {
            view.field("textures", 1);
        }
        let cells = s.input("world").named("cells");
        let cam = s.node("pinhole_camera").named("cam");
        let store = s.node("dense_grid").named("store");
        let [walk, prim, shade] = [(parts[0], "walk"), (parts[1], "prim"), (parts[3], "shade")].map(|(c, id)| placed(s.node(c).named(id), unit));
        spine(s, view, cells, [cam, store, walk, prim, shade]);
        shade.read("lights", cells);
        shade.read("camera", cam.out("camera"));
        mr_testing::shared(s, parts[2], unit, view, cells, [cam, walk, prim, shade]);
        if pictures {
            shade.read("pictures", cells);
        }
    })
}

/// What a way shows: its name, the pixels (r, g, b), the sources built.
type Shown = (&'static str, Vec<[f32; 3]>, Vec<String>);

/// What each of [`WAYS`] whose device opens shows of [`scene`].
fn ways(eye: [f32; 3], at: [f32; 3], textures: bool, pictures: bool) -> Vec<Shown> {
    let mut all = mr_parts::worlds();
    all.retain(|w| w.0 == mr_testing::pictured_by_side());
    all[0].1.feed = lit;
    let fed = |p: Program| {
        let chosen: Vec<_> = p.inputs().iter().map(|i| (i.0.clone(), all[0].0.to_string())).collect();
        let feeder = Feeder::among(&all, &p.inputs(), &chosen).unwrap_or_else(|e| panic!("{e}"));
        Fed::of(p, feeder)
    };
    let shown = WAYS.into_iter().filter_map(|(name, parts, gpu)| {
        let shown = recorded::image(&scene(eye, at, parts, gpu, textures, pictures), [SIDE; 2], fed);
        if shown.is_none() {
            eprintln!("{name}: no device, skipped");
        }
        shown.map(|(pixels, _, built)| (name, pixels, built))
    });
    shown.collect()
}

fn close(a: [f32; 3], b: [f32; 3]) -> bool {
    a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 1e-6)
}

/// Each block's -z side straight on, facing the light: the texel at the place hit (the checker's
/// white, the quarters' green, a flat colour) times the side's light 0.6 plus [`STRENGTH`].
#[test]
fn the_lights_light_the_texel_at_the_place_hit() {
    let _keep = mr_core::Keep::new();
    for (x, texel) in [(0.25, [1.0, 1.0, 1.0]), (2.25, [0.0, 1.0, 0.0]), (4.25, [0.3, 0.4, 0.75])] {
        let want = texel.map(|c| c * (0.6 + STRENGTH));
        for (name, img, _) in &ways([x, 0.75, -5.0], [x, 0.75, 0.5], true, true) {
            assert!(close(img[MIDDLE], want), "{name} at x {x}: {:?}, expected {want:?}", img[MIDDLE]);
        }
    }
}

/// What only code built with textures names: the pictures' WGSL type and texel function, the
/// scalar build's element functions made with them, the hits' place fields.
const TEXTURED: &[&str] = &["PictureWord", "texel", "textures::on", "Hit_orientation_place", "Place"];

/// Left out or unfed, every way builds the same sources, and no built source names the pictures or
/// the place.
#[test]
fn without_textures_nothing_of_them_is_built() {
    let _keep = mr_core::Keep::new();
    let (eye, at) = ([-3.0, 4.0, -5.0], [2.5, 0.5, 0.5]);
    for ((name, _, off), (_, _, unfed)) in ways(eye, at, false, true).iter().zip(&ways(eye, at, false, false)) {
        assert!(off == unfed, "{name}: left out builds other sources than unfed");
        assert!(!off.is_empty(), "{name}: nothing built");
        let traces: Vec<_> = TEXTURED.iter().filter(|t| off.iter().any(|s| s.contains(**t))).collect();
        assert!(traces.is_empty(), "{name}: {traces:?} in the built sources");
    }
}

/// The query over the mesh, the node giving its hits their place in the texture map, and the mesh's
/// copies placed or not: of the ways of [`WAYS`], in order.
const MESHED: [[&str; 2]; 3] = [["triangle_walk", "mapped_reference"], ["triangle_bvh", "mapped_by_weights"], ["triangle_bvh", "mapped_by_weights"]];

/// The feed of [`lit`] with one texture of 2 by 2 texels, red, green, blue and white from its top
/// left, on every side of material 3; the others show none. Material 1 lets half the light through.
fn quartered(path: &str) -> Option<mr_parts::NewFeed> {
    if path == "materials.transmission" {
        return Some(|_| Box::new(|| vec![0.5f32.to_bits()]));
    }
    if path == "materials.pictures" {
        return Some(|_| Box::new(|| {
            // Per side its texture's number plus one, how it lies and its corners' coordinates.
            let corners = [0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0f32].map(f32::to_bits);
            let side = [1, 0].into_iter().chain(corners);
            let mut words = vec![3];
            words.extend([0; 2 * 6 * 10]);
            words.extend(side.cycle().take(6 * 10));
            // One texture, the whole map; its texels; nothing used as data.
            words.extend([1, 0, 0, 2, 2, 2, 2]);
            words.extend([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0f32].map(f32::to_bits));
            words.push(0);
            words
        }));
    }
    lit(path)
}

/// The world of [`quartered`] and one triangle of material 7, its corners and their coordinates in
/// the texture of number plus one `picture`; under `copies` where some are given (twelve numbers each).
struct Meshed<'a> {
    eye: [f32; 3],
    at: [f32; 3],
    corners: [([f32; 3], [f32; 2]); 3],
    picture: u32,
    copies: &'a [f32],
    /// Whether the view requests textures on meshes.
    asked: bool,
    /// What else it requests, casting rays after the view's: `bounces`, brought by the node of
    /// [`BRINGING`] for each way, or `transparency`; or nothing.
    also: &'a str,
}

/// The triangle (0, 0, -2), (4, 0, -2), (0, 4, -2), its corners showing (0, 0), (1, 0), (0, 1).
const LEANT: [([f32; 3], [f32; 2]); 3] =
    [([0.0, 0.0, -2.0], [0.0, 0.0]), ([4.0, 0.0, -2.0], [1.0, 0.0]), ([0.0, 4.0, -2.0], [0.0, 1.0])];

/// What brings the light arriving from other surfaces in the ways of [`WAYS`] on the CPU, in order.
/// Light and rays going on behind a surface have no WGSL, so these ways alone show them.
const BRINGING: [&str; 2] = ["arriving_reference", "bounce_rays"];

impl Meshed<'_> {
    /// Built by way `way` of [`WAYS`]: the walk and the mapped mesh's query joined.
    fn scene(&self, way: usize) -> BuiltStructure {
        let ((_, parts, gpu), [tris, mapped]) = (WAYS[way], MESHED[way]);
        built(|s| {
            let unit = gpu.then(|| s.unit(&["gpu"]));
            let pose = ["x", "y", "z", "tx", "ty", "tz"].into_iter().zip(self.eye.into_iter().chain(self.at).map(f64::from));
            let side = f64::from(SIDE);
            let view = pose.fold(s.input("camera data").named("view").field("w", side).field("h", side), |v, (name, x)| v.field(name, x));
            view.field("lighting", 1).field("textures", 1).field("mesh_textures", i32::from(self.asked));
            if !self.also.is_empty() {
                view.field(self.also, 1);
            }
            let (cells, mesh) = (s.input("world").named("cells"), s.input("triangles").named("mesh"));
            let cam = s.node("pinhole_camera").named("cam");
            let store = s.node("dense_grid").named("store");
            let stage = |c: &str, id: &str| placed(s.node(c).named(id), unit);
            let (walk, map, join) = (stage(parts[0], "walk"), stage(mapped, "map"), stage("query_join", "join"));
            let tris = s.node(tris).named("tris");
            let (prim, shade) = (stage(parts[1], "prim"), stage(parts[3], "shade"));
            cam.read("view", view);
            store.read("changes", cells);
            walk.read("volume", store.out("volume"));
            tris.read("triangles", mesh);
            if !self.copies.is_empty() {
                tris.read("instances", s.input("instances").named("copies"));
            }
            map.read("inner", tris.out("query"));
            map.read("triangles", mesh);
            map.read("view", view);
            join.read("first", walk.out("query"));
            join.read("second", map.out("query"));
            prim.read("camera", cam.out("camera"));
            prim.read("query", join.out("query"));
            prim.read("view", view);
            shade.read("hits", prim.out("hits"));
            for port in ["materials", "sky", "lights", "pictures"] {
                shade.read(port, cells);
            }
            shade.read("view", view);
            shade.read("camera", cam.out("camera"));
            let share = mr_testing::shared(s, parts[2], unit, view, cells, [cam, join, prim, shade]);
            if self.also == "transparency" {
                share.read("transmission", cells);
                shade.read("transmission", cells);
                shade.read("query", join.out("query"));
            }
            if self.also == "bounces" {
                let brought = s.node(BRINGING[way]).named("brought");
                for port in ["materials", "sky", "lights", "pictures"] {
                    brought.read(port, cells);
                }
                brought.read("view", view);
                brought.read("query", join.out("query"));
                brought.read("share", share.out("share"));
                shade.read("arriving", brought.out("arriving"));
            }
            s.output(shade.out("colour")).named("image");
        })
    }

    /// What each of [`WAYS`] whose device opens shows.
    fn ways(&self) -> Vec<Shown> {
        let mut all = mr_parts::worlds();
        all.retain(|w| w.0 == mr_testing::pictured_by_side());
        all[0].1.feed = quartered;
        let mut mesh: Vec<u32> = self.corners.iter().flat_map(|c| c.0).map(f32::to_bits).chain([7]).collect();
        if self.asked {
            mesh.push(self.picture);
            mesh.extend(self.corners.iter().flat_map(|c| c.1).map(f32::to_bits));
        }
        let fed = |p: Program| {
            let own = |name: &str| ["mesh", "copies"].contains(&name);
            let inputs: Vec<_> = p.inputs().iter().filter(|i| !own(&i.0)).cloned().collect();
            let chosen: Vec<_> = inputs.iter().map(|i| (i.0.clone(), all[0].0.to_string())).collect();
            let feeder = Feeder::among(&all, &inputs, &chosen).unwrap_or_else(|e| panic!("{e}"));
            let mut p = Fed::of(p, feeder);
            let mut give = |name: &str, words: Vec<u32>| {
                let element = p.input_element(name).unwrap().clone();
                p.set_input(name, &element, words).unwrap();
            };
            give("mesh", mesh.clone());
            if !self.copies.is_empty() {
                give("copies", self.copies.iter().map(|x| x.to_bits()).collect());
            }
            p
        };
        let ways = if self.also.is_empty() { WAYS.len() } else { BRINGING.len() };
        let shown = (0..ways).filter_map(|way| {
            let shown = recorded::image(&self.scene(way), [SIDE; 2], fed);
            if shown.is_none() {
                eprintln!("{}: no device, skipped", WAYS[way].0);
            }
            shown.map(|(pixels, _, built)| (WAYS[way].0, pixels, built))
        });
        shown.collect()
    }
}

/// The colour of a material past the world's last, its last's, which shows no picture.
const FLAT: [f32; 3] = [0.3, 0.4, 0.75];

/// The triangle's texel at the place met, worked by hand: at (1, 2) of its plane the corners weigh
/// 1/4, 1/4 and 1/2, so its place is (1/4, 1/2), column 0 and row 1, blue; at (2.5, 0.5) it is (5/8,
/// 1/8), column 1 and row 0, green. A second copy ten cells on shows what the first does; naming no
/// picture the triangle has its material's colour. The block beside it, at (4.25, 0.75) of its -z
/// side, shows the texel its own mapping says: (3/4, 1/4), green. Its side faces the light: 0.6 and
/// [`STRENGTH`], 1.
#[test]
fn a_free_triangle_shows_its_texel_beside_voxels() {
    let _keep = mr_core::Keep::new();
    let place = |x: f32| [1.0, 0.0, 0.0, x, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    let copies = [place(0.0), place(10.0)].concat();
    let (blue, green) = ([0.0, 0.0, 1.0], [0.0, 1.0, 0.0]);
    /// Where the ray meets, the picture named, the copies and the texel seen.
    type Case<'a> = ([f32; 2], u32, &'a [f32], [f32; 3]);
    let cases: [Case; 6] = [
        ([1.0, 2.0], 1, &[], blue),
        ([2.5, 0.5], 1, &[], green),
        ([11.0, 2.0], 1, &copies, blue),
        ([1.0, 2.0], 0, &[], FLAT),
        ([1.0, 2.0], 2, &[], FLAT),
        ([4.25, 0.75], 1, &[], green),
    ];
    for ([x, y], picture, copies, texel) in cases {
        let want = texel.map(|c| c * (0.6 + STRENGTH));
        for (name, img, _) in &(Meshed { eye: [x, y, -5.0], at: [x, y, 0.5], corners: LEANT, picture, copies, asked: true, also: "" }).ways() {
            assert!(close(img[MIDDLE], want), "{name} at ({x}, {y}), picture {picture}: {:?}, expected {want:?}", img[MIDDLE]);
        }
    }
}

/// A copy drawn out to a line has no area, so a place on it goes nowhere per unit of the world:
/// the triangle (0, 0, -2), (4, 0, -2), (4, 4, -2) under an instance taking x to four times itself
/// along a slanted line and y to nothing has two equal edges, whose products of components f32
/// rounds: a device fusing one of two equal products into their difference gave an area of
/// rounding alone, and hundreds of millions per unit.
#[test]
fn a_copy_drawn_out_to_a_line_goes_nowhere_per_unit() {
    let [x, y, z] = [0.630_993_84, -0.876_678_65, -1.534_108_4f32].map(|v| v / 4.0);
    let copy = [x, 0.0, 0.0, 0.0, y, 0.0, 0.0, 0.0, z, 0.0, 1.0, 0.0f32];
    let corners = [0.0, 0.0, -2.0, 4.0, 0.0, -2.0, 4.0, 4.0, -2.0f32].map(f32::to_bits);
    let coordinates = [0.0, 0.0, 1.0, 0.0, 0.0, 1.0f32].map(f32::to_bits);
    let mesh: Vec<u32> = corners.into_iter().chain([7, 1]).chain(coordinates).collect();
    for (name, gpu) in [("mapped_reference", false), ("mapped_by_weights", false), ("mapped_by_weights", true)] {
        let g = built(|s| {
            let unit = gpu.then(|| s.unit(&["gpu"]));
            let pose = [("x", 3.0), ("y", 1.0), ("z", -5.0), ("tx", 3.0), ("ty", 1.0), ("tz", 0.5)];
            let view = s.input("camera data").named("view").field("w", 1).field("h", 1);
            let view = pose.into_iter().fold(view, |v, (name, x)| v.field(name, x));
            view.field("mesh_textures", 1);
            let mesh = s.input("triangles").named("mesh");
            let cam = s.node("pinhole_camera").named("cam");
            let tris = s.node("triangle_query").named("tris");
            let [map, prim] = [(name, "map"), ("primary", "prim")].map(|(c, id)| placed(s.node(c).named(id), unit));
            cam.read("view", view);
            tris.read("triangles", mesh);
            map.read("inner", tris.out("query"));
            map.read("triangles", mesh);
            map.read("instances", s.input("instances").named("copies"));
            map.read("view", view);
            prim.read("camera", cam.out("camera"));
            prim.read("query", map.out("query"));
            prim.read("view", view);
            s.output(prim.out("hits")).named("hits");
        });
        let Some(made) = mr_testing::compiled(&g, &mr_parts::library(), mr_core::Options::default()) else {
            eprintln!("{name}, gpu {gpu}: no device, skipped");
            continue;
        };
        let mut p = made.unwrap_or_else(|e| panic!("{}", mr_core::compile::said(&e)));
        for (input, words) in [("mesh", mesh.clone()), ("copies", copy.map(f32::to_bits).to_vec())] {
            let element = p.input_element(input).unwrap().clone();
            p.set_input(input, &element, words).unwrap();
        }
        let out = mr_testing::outputs_at(&mut p, [1, 1]).unwrap_or_else(|e| panic!("{e}"));
        let words = &out.iter().find(|o| o.name == "hits").unwrap().words;
        // The place in the map is the last part stated, the material after it.
        let [picture, _, _, u, v, material] = *words.last_chunk().unwrap();
        assert_eq!((picture, material), (2, 7), "{name}, gpu {gpu}: the triangle is met, its picture named");
        assert_eq!([u, v].map(f32::from_bits), [0.0; 2], "{name}, gpu {gpu}");
    }
}

/// Textures requested and textures on meshes not: a triangle shows its material's colour, and no
/// built source names a hit's place in the map, a read of one or a triangle's coordinates.
#[test]
fn without_textures_on_meshes_nothing_of_them_is_built() {
    let _keep = mr_core::Keep::new();
    for (name, img, built) in &(Meshed { eye: [1.0, 2.0, -5.0], at: [1.0, 2.0, 0.5], corners: LEANT, picture: 1, copies: &[], asked: false, also: "" }).ways() {
        assert!(close(img[MIDDLE], FLAT), "{name}: {:?}", img[MIDDLE]);
        assert!(!built.is_empty(), "{name}: nothing built");
        let traces: Vec<_> = ["_mapped", "parts::Mapped", "stated_texel", "Triangle_coordinates"].iter().filter(|t| built.iter().any(|s| s.contains(**t))).collect();
        assert!(traces.is_empty(), "{name}: {traces:?} in the built sources");
    }
}

/// The colour of material 1, which shows no picture, and the sky's light on a side facing +z.
const FIRST: [f32; 3] = [0.6, 0.55, 0.5];
const BACK: f32 = 0.9;

/// The light a triangle gives back is its texel's: the block of material 1, showing no picture, seen
/// at (0.5, 0.5) of its -z side from between it and a triangle one before it, wide enough that
/// every ray leaving the side towards it within 8 meets it, blue all over. The triangle holds the
/// light off the side, which has the sky's 0.6 there; what the ray of the pixel in the middle brings
/// from the triangle's back is blue in the sky's light on +z, so only blue is added, that times the
/// side's own. Without textures on meshes it brings the triangle's material's colour.
#[test]
fn the_light_a_free_triangle_gives_back_is_its_texels() {
    let _keep = mr_core::Keep::new();
    let wide = [[-100.0, -100.0, -1.0], [300.0, -100.0, -1.0], [-100.0f32, 300.0, -1.0]].map(|c| (c, [0.25, 0.75]));
    for (asked, back) in [(true, [0.0, 0.0, 1.0]), (false, FLAT)] {
        let seen = Meshed { eye: [0.5, 0.5, -0.5], at: [0.5, 0.5, 0.5], corners: wide, picture: 1, copies: &[], asked, also: "bounces" };
        for (name, img, _) in &seen.ways() {
            let want = [0, 1, 2].map(|c| FIRST[c] * (0.6 + BACK * back[c]));
            assert!(close(img[MIDDLE], want), "{name}, asked {asked}: {:?}, expected {want:?}", img[MIDDLE]);
        }
    }
}

/// The light a slanted triangle gives back is that on the side it looks most to, whatever cell it is
/// met in: as in [`the_light_a_free_triangle_gives_back_is_its_texels`], the triangle now in the
/// plane -0.8 (y - 0.5) + 0.6 (z + 1) = 0, looking towards the block along (0, -0.8, 0.6), so most to
/// -y, whose light is 0.4; the light, falling along +z, meets its back. The ray drawn for the middle
/// pixel, (0.13, 0.76, -0.64), meets it at t 0.61 at (0.58, 0.96, -0.39), nearest the +y bound of the
/// cell there, whose light is 1.
#[test]
fn a_slanted_triangle_gives_back_the_light_on_its_own_side() {
    let _keep = mr_core::Keep::new();
    let slanted = [[-5.0, 1.1, -0.2], [10.0, 1.1, -0.2], [-5.0, -1.3, -3.4]].map(|c| (c, [0.25, 0.75]));
    let seen = Meshed { eye: [0.5, 0.5, -0.5], at: [0.5, 0.5, 0.5], corners: slanted, picture: 1, copies: &[], asked: true, also: "bounces" };
    let ways = seen.ways();
    assert_eq!(ways.len(), BRINGING.len());
    for (name, img, _) in &ways {
        let want = [0, 1, 2].map(|c| FIRST[c] * (0.6 + 0.4 * [0.0, 0.0, 1.0][c]));
        assert!(close(img[MIDDLE], want), "{name}: {:?}, expected {want:?}", img[MIDDLE]);
    }
}

/// A triangle seen through the block of material 1 shows its texel, blue: half the block's own
/// colour, its side facing the light seen whole (0.6 and [`STRENGTH`], 1), and half the triangle's, half
/// the light held off it by the block.
#[test]
fn a_free_triangle_behind_a_pane_shows_its_texel() {
    let _keep = mr_core::Keep::new();
    let wide = [[-100.0, -100.0, 1.5], [300.0, -100.0, 1.5], [-100.0f32, 300.0, 1.5]].map(|c| (c, [0.25, 0.75]));
    let seen = Meshed { eye: [0.5, 0.5, -5.0], at: [0.5, 0.5, 0.5], corners: wide, picture: 1, copies: &[], asked: true, also: "transparency" };
    let ways = seen.ways();
    assert_eq!(ways.len(), BRINGING.len());
    for (name, img, _) in &ways {
        let want = [0, 1, 2].map(|c| 0.5 * FIRST[c] * (0.6 + STRENGTH) + 0.5 * [0.0, 0.0, 1.0][c] * (0.6 + 0.5 * STRENGTH));
        assert!(close(img[MIDDLE], want), "{name}: {:?}, expected {want:?}", img[MIDDLE]);
    }
}
