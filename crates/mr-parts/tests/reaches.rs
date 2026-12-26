//! How far the camera's ray goes, a light reaches a point and a ray gathers media, the view's knobs
//! `view_reach`, `light_reach` and `media_reach`: what stands beyond the first is not seen, behind
//! what lets light through either, beyond the second it shadows nothing, beyond the third no medium is
//! seen, in every technique as in its reference; at the upper end of the second every
//! storage and walk of cells still answers rightly and its rays end; and a change of one leaves
//! stale the nodes reading it alone.
use mr_core::{Builds, Options, Program};
use mr_testing::{all_on_gpu, built, compiled, frame_stored, link, on_gpu, set_field, structure, unopened};

const SCREEN: [u32; 2] = [64, 40];

/// The cells of a wall across the x axis, its lower half, and one behind the points asked, so the
/// bounds span both.
fn far_wall() -> Vec<([i32; 3], u16)> {
    let wall = (-8..0).flat_map(|y| (-8..8).map(move |z| ([1200, y, z], 1)));
    wall.chain([([-20, -1, 0], 1)]).collect()
}

/// What of the cells and lights of a world is fed: the far wall under one light along the x axis.
fn feed(path: &str) -> Option<mr_parts::NewFeed> {
    match path {
        "geometry" => Some(|_| {
            let mut cells = Some(far_wall());
            Box::new(move || cells.take().unwrap_or_default().into_iter().flat_map(|([x, y, z], m)| [x as u32, y as u32, z as u32, m.into()]).collect())
        }),
        "lighting.lights" => Some(|_| {
            let numbers = [1.0f32, 0.0, 0.0, 1.0, 1.0, 1.0].into_iter().chain([0.0; 7]);
            let words: Vec<u32> = std::iter::once(1).chain(numbers.map(f32::to_bits)).collect();
            Box::new(move || words.clone())
        }),
        _ => None,
    }
}

/// What makes the cells into what a query takes (none: the changes as they are), the port, the query.
type Way<'a> = (Option<&'a str>, &'static str, &'a str);

/// The share `technique` finds of the light at points up to 12 each side of the origin, its rays
/// going `way`, the light reaching as far as `reach`; none where no device opens or runs it.
fn shares(lib: &mr_core::Library, technique: &str, way: Way, reach: f64, gpu: bool) -> Option<Vec<f32>> {
    let (store, port, query) = way;
    let mut g = built(|s| {
        let view = s.input("camera data").named("view").field("w", 64).field("h", 40).field("light_reach", reach);
        let world = s.input("world").named("world");
        let [cam, walk, prim, share, read] =
            [("pinhole_camera", "cam"), (query, "walk"), ("primary", "prim"), (technique, "share"), ("share_probe", "read")].map(|(c, id)| s.node(c).named(id));
        cam.read("view", view);
        match store {
            Some(store) => {
                let store = s.node(store).named("store");
                store.read("changes", world);
                walk.read(port, store.out(port));
            }
            None => _ = walk.read(port, world),
        }
        prim.read("camera", cam.out("camera"));
        prim.read("query", walk.out("query"));
        prim.read("view", view);
        share.read("hits", prim.out("hits"));
        share.read("view", view);
        share.read("camera", cam.out("camera"));
        share.read("lights", world);
        share.read("query", walk.out("query"));
        read.read("share", share.out("share"));
        read.read("view", view);
        s.output(read.out("samples")).named("samples");
    });
    mr_testing::node_mut(&mut g, "read").knobs.push(("lights".into(), 1.0));
    if gpu {
        on_gpu(&mut g, |n| ["walk", "share", "read"].contains(&n.id.as_str()));
    }
    let mut all = mr_parts::worlds();
    all.retain(|w| w.0 == mr_testing::tests_world());
    all[0].1.feed = feed;
    let options = Options { builds: Builds::Wait, swap_checks: 0, ..Options::default() };
    let p = match Program::compile_with(&g, lib, options) {
        // A storage read by the CPU alone.
        Err(e) if unopened(&e) || gpu && e.iter().any(|e| e.reason.contains("has no `wgsl` code")) => return None,
        p => p.unwrap_or_else(|e| panic!("{technique} by {way:?}, gpu {gpu}: {e:?}")),
    };
    let chosen: Vec<_> = p.inputs().iter().map(|i| (i.0.clone(), all[0].0.to_string())).collect();
    let feeder = mr_parts::Feeder::among(&all, &p.inputs(), &chosen).unwrap_or_else(|e| panic!("{e}"));
    let mut p = mr_parts::Fed::of(p, feeder);
    let words = mr_testing::words::<Vec<(String, Vec<u32>)>>(frame_stored(&mut p, SCREEN).unwrap()).swap_remove(0).1;
    Some(words.as_chunks::<4>().0.iter().map(|w| f32::from_bits(w[0])).collect())
}

const PLAIN: Way = (Some("dense_grid"), "volume", "brute_walk");

/// The shares behind the wall by the plain search of the cells: of points within 12 each side,
/// those with y from -8 to 0 and z from -8 to 8 hidden, 2 in 9.
fn hidden(lib: &mr_core::Library, reach: f64) -> Vec<f32> {
    let want = shares(lib, "light_rays", PLAIN, reach, false).expect("the CPU");
    let part = want.iter().filter(|&&s| s == 0.0).count() as f64 / want.len() as f64;
    assert!((part - 2.0 / 9.0).abs() < 0.03, "{part} hidden at {reach}");
    want
}

/// Where `got` is not `want` but at a few rays grazing the wall's edge.
fn off(got: &[f32], want: &[f32]) -> bool {
    got.iter().zip(want).filter(|(a, b)| a == b).count() * 1000 < want.len() * 995
}

#[test]
fn a_wall_beyond_the_light_s_reach_shadows_nothing() {
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let want = hidden(&lib, 2000.0);
    for (technique, gpu) in [("light_rays", false), ("light_rays", true), ("shadow_map", false)] {
        let of = |reach| shares(&lib, technique, (Some("dense_grid"), "volume", "dda"), reach, gpu);
        let (Some(near), Some(far)) = (of(1000.0), of(2000.0)) else { continue };
        assert!(near.iter().all(|&s| s == 1.0), "{technique}, gpu {gpu}: shadowed from beyond the reach");
        assert!(!off(&far, &want), "{technique}, gpu {gpu}: not shadowed within the reach");
    }
}

/// Every storage, walk and query of cells, on the CPU and the GPU, answers rays as long as the knob
/// allows as the plain search of the cells does, and the rays past the wall end.
#[test]
fn the_longest_rays_meet_what_stands_far_and_end() {
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let made = lib.made();
    let alike = |name: &str| {
        let ty = made.type_name(made.part(name).expect("listed")).expect("typed");
        let all = made.of_type(ty).filter(|p| matches!(p.meaning, Some(mr_core::Meaning::Compared | mr_core::Meaning::Reference)));
        all.map(|p| p.name).collect::<Vec<_>>()
    };
    let mut ways: Vec<Way> = vec![];
    ways.extend(alike("dense_grid").into_iter().map(|s| (Some(s), "volume", "dda")));
    ways.extend(alike("dda").into_iter().map(|q| (Some("dense_grid"), "volume", q)));
    ways.extend(alike("box_list").into_iter().map(|s| (Some(s), "blocks", "box_bvh_query")));
    ways.extend(alike("box_bvh_query").into_iter().map(|q| (Some("box_list"), "blocks", q)));
    ways.extend(alike("height_march").into_iter().map(|q| (Some("top_surface"), "heightfield", q)));
    ways.extend(alike("cell_walk").into_iter().map(|q| (None, "changes", q)));
    let want = hidden(&lib, 65536.0);
    let mut wrong = vec![];
    for way in ways {
        let apis = &made.part(way.2).expect("listed").component.functions;
        for (api, gpu) in [("scalar", false), ("wgsl", true)] {
            if !apis.iter().any(|f| f.domain == mr_core::Domain::Open && f.apis.contains(&api)) {
                continue;
            }
            let Some(got) = shares(&lib, "light_rays", way, 65536.0, gpu) else { continue };
            if off(&got, &want) {
                wrong.push(format!("{way:?} {api}: {} of {} hidden", got.iter().filter(|&&s| s == 0.0).count(), got.len()));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The picture of the renderer of `name` with `fields` of its view set and `parts` in the place of
/// nodes', of world `world`.
fn picture(name: &str, fields: &[(&str, f64)], parts: &[(&str, &str)], world: &str, gpu: bool) -> Option<Vec<f32>> {
    let mut g = structure(name);
    fields.iter().for_each(|&(f, v)| set_field(&mut g, "view", f, Some(v)));
    if parts.iter().any(|p| p.0 == "shade") {
        g.edges.extend([link("walk.query", "shade.query"), link("world", "shade.transmission"), link("world", "share.transmission"), link("shafts.stretch", "shade.stretch")]);
    }
    parts.iter().for_each(|&(node, part)| mr_testing::node_mut(&mut g, node).component = part.into());
    if gpu {
        all_on_gpu(&mut g);
    }
    let options = Options { builds: Builds::Wait, swap_checks: 0, ..Options::default() };
    let p = compiled(&g, &mr_parts::library(), options)?.unwrap_or_else(|e| panic!("{name} {parts:?}: {e:?}"));
    let mut p = mr_parts::Fed::with(p, world).unwrap_or_else(|e| panic!("{e}"));
    let words = mr_testing::words::<Vec<(String, Vec<u32>)>>(frame_stored(&mut p, SCREEN).unwrap()).swap_remove(0).1;
    Some(words.into_iter().map(f32::from_bits).collect())
}

/// How far two pictures lie apart at most.
fn apart(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
}

/// Media end at the knob's distance for the walk before the first surface and the shading behind
/// it, each as its reference has it, on the CPU and the GPU.
#[test]
fn media_beyond_their_reach_are_not_seen() {
    let _keep = mr_core::Keep::new();
    for between in [0.0, 1.0] {
        let at = |reach: f64| {
            let fields = [("media", 1.0), ("transparency", 1.0), ("media_between_surfaces", between), ("media_reach", reach)];
            let of = |shade, seen| picture("spine-sunlit-medium", &fields, &[("shade", shade), ("seen", seen)], "lakes", false).expect("the CPU");
            let (technique, reference) = (of("lit_shade", "through_media"), of("lit_reference", "through_media_reference"));
            let off = apart(&technique, &reference);
            assert!(off < 1.0 / 4096.0, "between surfaces {between} at {reach}: {off} off the references");
            technique
        };
        let far = at(128.0);
        assert!(apart(&at(8.0), &far) > 1.0 / 64.0, "between surfaces {between}: the reach changes nothing");
        at(65536.0);
    }
    let of = |reach, gpu| picture("spine-fog", &[("media", 1.0), ("media_reach", reach)], &[], mr_testing::tests_world(), gpu);
    let near = of(8.0, false).expect("the CPU");
    assert!(apart(&near, &of(128.0, false).expect("the CPU")) > 1.0 / 64.0, "the reach changes nothing");
    if let Some(gpu) = of(8.0, true) {
        assert!(apart(&near, &gpu) < 1.0 / 4096.0, "the GPU {} off the CPU", apart(&near, &gpu));
    }
}

/// The cells of a wall across the x axis 1200 from the origin, and behind the eye a cell; with `PANE` a
/// pane right before the eye letting all light through.
fn wall_behind<const PANE: bool>(path: &str) -> Option<mr_parts::NewFeed> {
    match path {
        "geometry" => Some(|_| {
            let wall = (-16..16).flat_map(|y| (-24..24).map(move |z| ([1200, y, z], 1)));
            let pane = (-2..2).flat_map(|y| (-2..2).map(move |z| ([2, y, z], 2))).filter(|_| PANE);
            let mut cells = Some(wall.chain(pane).chain([([-20, 0, 0], 1)]).collect::<Vec<([i32; 3], u32)>>());
            Box::new(move || cells.take().unwrap_or_default().into_iter().flat_map(|([x, y, z], m)| [x as u32, y as u32, z as u32, m]).collect())
        }),
        "materials.transmission" => Some(|_| Box::new(|| [0.0, 1.0f32].map(f32::to_bits).to_vec())),
        _ => {
            let worlds = mr_parts::worlds();
            (worlds.iter().find(|w| w.0 == mr_testing::tests_world()).expect("the world").1.feed)(path)
        }
    }
}

/// The picture of the program `g`, the camera at the origin looking along x at the wall alone, its rays
/// reaching `reach`; none where no device opens.
fn along_x(g: &mr_core::BuiltStructure, reach: f64, feed: fn(&str) -> Option<mr_parts::NewFeed>) -> Option<Vec<[f32; 3]>> {
    let mut g = g.clone();
    for (field, value) in [("x", 0.0), ("y", 0.5), ("z", 0.5), ("tx", 1200.0), ("ty", 0.5), ("tz", 0.5), ("fov", 1.0), ("shift", 0.0), ("view_reach", reach)] {
        set_field(&mut g, "view", field, Some(value));
    }
    let options = Options { builds: Builds::Wait, swap_checks: 0, ..Options::default() };
    let p = compiled(&g, &mr_parts::library(), options)?.unwrap_or_else(|e| panic!("{e:?}"));
    let mut all = mr_parts::worlds();
    all.retain(|w| w.0 == mr_testing::tests_world());
    all[0].1.feed = feed;
    let chosen: Vec<_> = p.inputs().iter().map(|i| (i.0.clone(), all[0].0.to_string())).collect();
    let feeder = mr_parts::Feeder::among(&all, &p.inputs(), &chosen).unwrap_or_else(|e| panic!("{e}"));
    let mut p = mr_parts::Fed::of(p, feeder);
    let words = mr_testing::words::<Vec<(String, Vec<u32>)>>(frame_stored(&mut p, SCREEN).unwrap()).swap_remove(0).1;
    Some(words.as_chunks::<3>().0.iter().map(|c| c.map(f32::from_bits)).collect())
}

/// Behind a pane letting all light through a wall 1200 away is seen by rays reaching 2000 as with no
/// pane, and not by rays reaching 1000: the sky alone.
#[test]
fn a_wall_behind_a_pane_is_seen_as_far_as_the_view_reaches() {
    let _keep = mr_core::Keep::new();
    for shade in ["lit_reference", "lit_shade"] {
        let mut g = structure("spine-transparency view.transparency=1");
        mr_testing::node_mut(&mut g, "shade").component = shade.into();
        let of = |reach, feed| along_x(&g, reach, feed).expect("the CPU");
        let sky = of(1000.0, wall_behind::<false>);
        assert!(sky.iter().all(|c| *c == sky[0]), "{shade}: the sky alone");
        let near = of(1000.0, wall_behind::<true>);
        assert!(near == sky, "{shade}: seen from beyond the reach: {:?}, not {:?}", near[0], sky[0]);
        let (bare, through) = (of(2000.0, wall_behind::<false>), of(2000.0, wall_behind::<true>));
        assert!(bare.iter().all(|c| *c != sky[0]), "{shade}: the wall fills the picture");
        let off = bare.iter().zip(&through).filter(|(a, b)| (0..3).any(|k| (a[k] - b[k]).abs() > 1.0e-3)).count();
        assert_eq!(off, 0, "{shade}: not seen through the pane as without it");
    }
}

/// A structure whose `hits` meet what `made` makes of the world's cells one after another, each a
/// component and the port it gives (the port the next reads); on the GPU where `gpu`.
fn hits_of(made: &[(&str, &'static str)], hits: &str, gpu: bool) -> mr_core::BuiltStructure {
    let mut g = built(|s| {
        let view = s.input("camera data").named("view").field("w", 64).field("h", 40);
        let world = s.input("world").named("world");
        let [cam, hits, shade] = [("pinhole_camera", "cam"), (hits, "hits"), ("face_shade", "shade")].map(|(c, id)| s.node(c).named(id));
        cam.read("view", view);
        let mut last: Option<(mr_core::structure::Node, &'static str)> = None;
        for &(component, port) in made {
            let node = s.node(component).named(component);
            match last {
                Some((before, given)) => {
                    node.read(given, before.out(given));
                    node.read("view", view);
                }
                None => _ = node.read("changes", world),
            }
            last = Some((node, port));
        }
        let (of, port) = last.expect("made of something");
        hits.read(port, of.out(port));
        hits.read("camera", cam.out("camera"));
        hits.read("view", view);
        shade.read("hits", hits.out("hits"));
        shade.read("materials", world);
        shade.read("sky", world);
        shade.read("view", view);
        s.output(shade.out("colour")).named("image");
    });
    if gpu {
        on_gpu(&mut g, |n| n.id == "hits");
    }
    g
}

/// How far the camera's rays go is one knob for every way of finding what a pixel sees: a wall 1200
/// away is not there at 1000 and fills the picture at 2000.
#[test]
fn a_wall_is_seen_as_far_as_the_view_reaches_by_every_way_of_hits() {
    let _keep = mr_core::Keep::new();
    let mut ways: Vec<String> = ["reference", "faces", "blocks", "heights", "cells-hardware", "columns", "columns-filled-gpu", "discover"].map(String::from).to_vec();
    ways.extend(["half_rays", "checkerboard_rays", "jittered_rays", "last_distance_rays"].map(|c| format!("spine prim={c}")));
    ways.extend(["face_rays", "face_bvh", "face_grid", "tile_binned_faces", "hardware_face_raster raster.place=gpu", "face_raster raster.place=gpu"].map(|c| format!("faces raster={c}")));
    ways.push("spine cam.place=gpu store.place=gpu walk.place=gpu prim.place=gpu shade.place=gpu".into());
    ways.extend(["corner_discover", "quarter_rays"].map(|c| format!("discover disc={c}")));
    let mut all: Vec<_> = ways.iter().map(|way| (way.clone(), structure(way))).collect();
    let (points, blocks) = (&[("point_list", "points")][..], &[("box_list", "blocks")][..]);
    let triangles = &[("exposed_faces", "faces"), ("faces_to_triangles", "triangles")][..];
    let sets = [
        (points, &["pixel_points", "point_bvh", "point_splat"][..], &["point_splat"][..]),
        (blocks, &["box_rays", "box_bvh", "box_raster"], &["box_raster"]),
        (triangles, &["triangle_rays", "tile_binned_triangles", "triangle_raster"], &["triangle_raster", "hardware_triangle_raster"]),
    ];
    for (made, cpu, gpu) in sets {
        for (hits, on) in cpu.iter().map(|h| (h, false)).chain(gpu.iter().map(|h| (h, true))) {
            all.push((format!("{hits}, gpu {on}"), hits_of(made, hits, on)));
        }
    }
    let mut wrong = vec![];
    for (way, g) in &all {
        let [Some(near), Some(far)] = [1000.0, 2000.0].map(|reach| along_x(g, reach, wall_behind::<false>)) else { continue };
        let sky = near[0];
        // One casting half its rays a frame leaves the rest as they were.
        let found = far.iter().filter(|c| **c != sky).count();
        if near.iter().any(|c| *c != sky) || found * 3 < far.len() {
            wrong.push(format!("{way}: {} of {} seen at 1000, {found} at 2000", near.iter().filter(|c| **c != sky).count(), far.len()));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_change_of_a_reach_leaves_stale_the_nodes_reading_it_alone() {
    let stale = |name: &str, knob: &str| {
        let options = Options { builds: Builds::Wait, ..Options::default() };
        let p = compiled(&structure(name), &mr_parts::library(), options).expect("the CPU").unwrap_or_else(|e| panic!("{name}: {e:?}"));
        p.incomplete(knob, 512.0).into_iter().map(|n| n.to_string()).collect::<Vec<_>>()
    };
    assert_eq!(stale("spine-sunlit-medium view.media=1", "light_reach"), ["share"]);
    assert_eq!(stale("spine-sunlit-medium view.media=1", "media_reach"), ["seen"]);
    for knob in ["light_reach", "media_reach"] {
        assert!(stale("spine", knob).is_empty(), "{knob}");
    }
    for (name, reading) in [("spine", &["prim"][..]), ("spine-sunlit-medium view.media=1", &["prim"]), ("faces", &["raster"]), ("spine-transparency", &["rays"]), ("spine-transparency view.transparency=1", &["rays", "shade"])] {
        assert_eq!(stale(name, "view_reach"), reading, "{name}");
    }
}
