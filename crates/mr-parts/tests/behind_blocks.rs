//! What touches a block letting all light through is seen through it as if the block were not there:
//! its face, its texel and the light on it, whatever query of cells answers the camera's rays and
//! those towards the light. On the CPU: no shader shades behind a surface. So of the bed of a water:
//! how open the sky is there and the light arriving from other surfaces go on through it, on the CPU
//! and on the GPU where a technique has code there.
use mr_core::{Builds, Options, Program};
use mr_testing::{built, on_gpu, recorded, unopened};

const SIDE: u32 = 48;

/// The material letting all light through.
const GLASS: u32 = 4;

/// A floor and a wall on it; the blocks fill the corner between them, 2 each side.
fn cells(blocks: bool) -> Vec<u32> {
    let floor = (-4..5).flat_map(|x| (-4..5).map(move |z| ([x, -1, z], 2)));
    let wall = (0..2).flat_map(|y| (0..2).map(move |z| ([2, y, z], 1)));
    let block = (0..8).map(|i| ([i & 1, i >> 1 & 1, i >> 2], GLASS)).filter(|_| blocks);
    floor.chain(wall).chain(block).flat_map(|(c, m): ([i32; 3], u32)| c.map(|x| x as u32).into_iter().chain([m])).collect()
}

/// The feed of the world whose pictures differ by side, its cells the floor and the wall, under the
/// blocks where `BLOCKS`; one light falling through them onto both.
fn feed<const BLOCKS: bool>(path: &str) -> Option<mr_parts::NewFeed> {
    match path {
        "geometry" => Some(|_| {
            let mut given = Some(cells(BLOCKS));
            Box::new(move || given.take().unwrap_or_default())
        }),
        "lighting.lights" => Some(|_| {
            let numbers = [-0.48f32, 0.8, -0.36, 0.5, 0.5, 0.5].into_iter().chain([0.0; 7]);
            let words: Vec<u32> = std::iter::once(1).chain(numbers.map(f32::to_bits)).collect();
            Box::new(move || words.clone())
        }),
        "materials.transmission" => Some(|_| Box::new(|| [0.0, 0.0, 0.0, 1.0f32].map(f32::to_bits).to_vec())),
        _ => {
            let worlds = mr_parts::worlds();
            (worlds.iter().find(|w| w.0 == mr_testing::pictured_by_side()).expect("the world").1.feed)(path)
        }
    }
}

/// The picture by the walk, shares and shading `parts`, the walk reading `port` of `store`'s (none:
/// the changes as they are).
fn picture(lib: &mr_core::Library, store: Option<&str>, port: &'static str, parts: [&str; 3], blocks: bool) -> Vec<f32> {
    let g = built(|s| {
        let pose = [("x", -4.0), ("y", 4.0), ("z", -3.0), ("tx", 1.25), ("ty", 0.25), ("tz", 0.75)];
        let side = f64::from(SIDE);
        let view = pose.into_iter().fold(s.input("camera data").named("view").field("w", side).field("h", side), |v, (name, x)| v.field(name, x));
        let view = view.field("lighting", 1).field("textures", 1).field("transparency", 1);
        let world = s.input("world").named("world");
        let ids = [("pinhole_camera", "cam"), (parts[0], "walk"), ("primary", "prim"), (parts[1], "share"), (parts[2], "shade")];
        let [cam, walk, prim, share, shade] = ids.map(|(c, id)| s.node(c).named(id));
        cam.read("view", view);
        match store {
            Some(store) => {
                let store = s.node(store).named("store");
                store.read("changes", world);
                walk.read(port, store.out(port));
            }
            None => _ = walk.read(port, world),
        }
        for node in [prim, share, shade] {
            node.read("camera", cam.out("camera"));
            node.read("query", walk.out("query"));
            node.read("view", view);
        }
        for node in [share, shade] {
            node.read("hits", prim.out("hits"));
            for of in ["lights", "pictures", "transmission"] {
                node.read(of, world);
            }
        }
        for of in ["materials", "sky"] {
            shade.read(of, world);
        }
        shade.read("share", share.out("share"));
        s.output(shade.out("colour")).named("image");
    });
    let mut all = mr_parts::worlds();
    all.retain(|w| w.0 == mr_testing::pictured_by_side());
    all[0].1.feed = if blocks { feed::<true> } else { feed::<false> };
    let options = Options { builds: Builds::Wait, swap_checks: 0, ..Options::default() };
    let p = Program::compile_with(&g, lib, options).unwrap_or_else(|e| panic!("{store:?} {parts:?}: {e:?}"));
    let chosen: Vec<_> = p.inputs().iter().map(|i| (i.0.clone(), all[0].0.to_string())).collect();
    let feeder = mr_parts::Feeder::among(&all, &p.inputs(), &chosen).unwrap_or_else(|e| panic!("{e}"));
    let mut p = mr_parts::Fed::of(p, feeder);
    let words = mr_testing::words::<Vec<(String, Vec<u32>)>>(mr_testing::frame_stored(&mut p, [SIDE; 2]).unwrap()).swap_remove(0).1;
    words.into_iter().map(f32::from_bits).collect()
}

#[test]
fn what_touches_a_block_is_lit_through_it_as_if_it_were_not_there() {
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let made = lib.made();
    let alike = |name: &str| {
        let ty = made.type_name(made.part(name).expect("listed")).expect("typed");
        let all = made.of_type(ty).filter(|p| matches!(p.meaning, Some(mr_core::Meaning::Compared | mr_core::Meaning::Reference)));
        all.filter(|p| p.component.functions.iter().any(|f| f.domain == mr_core::Domain::Open && f.apis.contains(&"scalar"))).map(|p| p.name).collect::<Vec<_>>()
    };
    let techniques = ["light_rays", "lit_shade"];
    let mut ways = vec![(Some("dense_grid"), "volume", "brute_walk", ["share_reference", "lit_reference"])];
    ways.extend(alike("dda").into_iter().map(|q| (Some("dense_grid"), "volume", q, techniques)));
    ways.extend(alike("box_bvh_query").into_iter().map(|q| (Some("box_list"), "blocks", q, techniques)));
    ways.extend(alike("cell_walk").into_iter().map(|q| (None, "changes", q, techniques)));
    let mut wrong = vec![];
    let mut seen = 0;
    for (store, port, query, [share, shade]) in ways {
        // One stepping blindly meets a face where its sample falls, not where the ray crosses it.
        if made.part(query).expect("listed").component.loss == mr_core::Loss::Design {
            continue;
        }
        seen += 1;
        let [bare, through] = [false, true].map(|blocks| picture(&lib, store, port, [query, share, shade], blocks));
        let off = bare.as_chunks::<3>().0.iter().zip(through.as_chunks::<3>().0).filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| (a - b).abs() > 1.0e-3)).count();
        // A few rays graze an edge.
        if off * 200 > (SIDE * SIDE) as usize {
            wrong.push(format!("{query}: {off} of {} pixels", SIDE * SIDE));
        }
    }
    assert!(seen > 3 && wrong.is_empty(), "{seen} seen, {wrong:#?}");
}

/// The ground, everything below 0, and over it cells of material `WATER` (0: none), farther than
/// any ray asked for goes; one step of the ground stands in it.
fn bed<const WATER: u32>(path: &str) -> Option<mr_parts::NewFeed> {
    match path {
        "geometry" => Some(|_| {
            let all = (-7..7).flat_map(|x| (-7..7).flat_map(move |y| (-7..7).map(move |z| [x, y, z])));
            let of = |c: [i32; 3]| if c[1] < 0 || c == [1, 0, 1] || c == [1, 1, 2] { 1 } else { WATER };
            let words: Vec<u32> = all.map(|c| (c, of(c))).filter(|(_, m)| *m > 0).flat_map(|(c, m)| c.map(|x| x as u32).into_iter().chain([m])).collect();
            let mut given = Some(words);
            Box::new(move || given.take().unwrap_or_default())
        }),
        "materials.transmission" => Some(|_| Box::new(|| [0.0, 0.0, 0.5, 1.0f32].map(f32::to_bits).to_vec())),
        _ => {
            let worlds = mr_parts::worlds();
            (worlds.iter().find(|w| w.0 == mr_testing::tests_world()).expect("the world").1.feed)(path)
        }
    }
}

/// What `technique` answers, asked through `probe` on `port` at points up to 2 each side of the
/// origin, among the cells `feed` gives, and the source built for it; with transparency where `through`. None
/// where no device opens.
fn asked(technique: &str, [probe, port]: [&'static str; 2], feed: fn(&str) -> Option<mr_parts::NewFeed>, through: bool, gpu: bool) -> Option<(Vec<f32>, String)> {
    let mut g = built(|s| {
        let view = s.input("camera data").named("view").field("w", 64).field("h", 40).field("transparency", i32::from(through));
        let world = s.input("world").named("world");
        let ids = [("pinhole_camera", "cam"), ("dense_grid", "store"), ("dda", "walk"), ("primary", "prim"), ("light_rays", "share"), (technique, "found"), (probe, "read")];
        let [cam, store, walk, prim, share, found, read] = ids.map(|(c, id)| s.node(c).named(id));
        cam.read("view", view);
        store.read("changes", world);
        walk.read("volume", store.out("volume"));
        for node in [prim, share] {
            node.read("camera", cam.out("camera"));
        }
        for node in [prim, share, found] {
            node.read("query", walk.out("query"));
            node.read("view", view);
        }
        share.read("hits", prim.out("hits"));
        share.read("lights", world);
        share.read("transmission", world);
        found.read("transmission", world);
        if port == "arriving" {
            for of in ["materials", "sky", "lights"] {
                found.read(of, world);
            }
            found.read("share", share.out("share"));
        }
        read.read(port, found.out(port));
        read.read("view", view);
        s.output(read.out("samples")).named("samples");
    });
    mr_testing::node_mut(&mut g, "read").knobs.push(("range".into(), 2.0));
    if gpu {
        on_gpu(&mut g, |n| ["walk", "found", "read"].contains(&n.id.as_str()));
    }
    let mut all = mr_parts::worlds();
    all.retain(|w| w.0 == mr_testing::tests_world());
    all[0].1.feed = feed;
    let options = Options { builds: Builds::Wait, swap_checks: 0, ..Options::default() };
    let sources = recorded::Sources::default();
    let p = match Program::compile_with(&g, &recorded::library(&sources), options) {
        Err(e) if gpu && unopened(&e) => return None,
        p => p.unwrap_or_else(|e| panic!("{technique}, gpu {gpu}: {e:?}")),
    };
    let chosen: Vec<_> = p.inputs().iter().map(|i| (i.0.clone(), all[0].0.to_string())).collect();
    let feeder = mr_parts::Feeder::among(&all, &p.inputs(), &chosen).unwrap_or_else(|e| panic!("{e}"));
    let mut p = mr_parts::Fed::of(p, feeder);
    let words = mr_testing::words::<Vec<(String, Vec<u32>)>>(mr_testing::frame_stored(&mut p, [64, 40]).unwrap()).swap_remove(0).1;
    let source = sources.lock().unwrap().concat();
    Some((words.into_iter().map(f32::from_bits).collect(), source))
}

/// How many of `got` lie off `want`.
fn off(got: &[f32], want: impl Iterator<Item = f32>) -> usize {
    got.iter().zip(want).filter(|(a, b)| (*a - b).abs() > 1.0e-4).count()
}

/// Under water letting all light through the bed is as open as with none, under water letting half
/// through half as open, no point's rays leaving the water; what looks nowhere is wholly open.
/// Where transparency is not asked for water stops every ray, and nothing of going on is built.
#[test]
fn the_sky_is_open_through_water() {
    let _keep = mr_core::Keep::new();
    let at = ["openness_probe", "openness"];
    for (technique, gpus) in [("openness_reference", &[false][..]), ("ambient_occlusion", &[false, true]), ("corner_ao", &[false, true])] {
        for &gpu in gpus {
            let Some((bare, _)) = asked(technique, at, bed::<0>, true, gpu) else { continue };
            let nowhere = asked(technique, at, bed::<1>, true, gpu).expect("opened").0;
            assert!(bare.iter().filter(|&&b| b > 0.0 && b < 1.0).count() > 100, "{technique}, gpu {gpu}: nothing hidden in part");
            let [clear, half] = [bed::<4>, bed::<3>].map(|feed| asked(technique, at, feed, true, gpu).expect("opened"));
            assert_eq!(off(&clear.0, bare.iter().copied()), 0, "{technique}, gpu {gpu}: under clear water");
            let want = bare.iter().zip(&nowhere).map(|(b, none)| if *none == 1.0 { 1.0 } else { 0.5 * b });
            assert_eq!(off(&half.0, want), 0, "{technique}, gpu {gpu}: under water letting half through");
            let (opaque, source) = asked(technique, at, bed::<3>, false, gpu).expect("opened");
            assert_eq!(opaque, nowhere, "{technique}, gpu {gpu}: water stopping light");
            let going_on = |s: &str| s.contains("let_through") || s.contains("Has<::mr_parts::") && s.contains("features::transparency");
            let [without, with] = [&source, &half.1].map(|s| going_on(&s.split_whitespace().collect::<String>()));
            assert!(!without && with, "{technique}, gpu {gpu}: {source}");
        }
    }
}

/// Under water letting all light through as much light arrives at the bed as with none.
#[test]
fn light_arrives_through_water() {
    let _keep = mr_core::Keep::new();
    for technique in ["arriving_reference", "bounce_rays"] {
        let [bare, clear, opaque] =
            [(bed::<0> as fn(&str) -> _, true), (bed::<4>, true), (bed::<4>, false)].map(|(feed, through)| asked(technique, ["arriving_probe", "arriving"], feed, through, false).expect("the CPU").0);
        let few = bare.len() / 200;
        assert!(off(&clear, bare.iter().copied()) <= few, "{technique}: {} of {} off", off(&clear, bare.iter().copied()), bare.len());
        assert!(off(&opaque, bare.iter().copied()) > bare.len() / 4, "{technique}: the water stops nothing without transparency");
    }
}
