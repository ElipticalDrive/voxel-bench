//! How far a light reaches a point and how far a ray gathers media, the view's knobs
//! `light_reach` and `media_reach`: what stands beyond the one shadows nothing, beyond the other no
//! medium is seen, in every technique as in its reference; at the upper end of the one every
//! storage and walk of cells still answers rightly and its rays end; and a change of either leaves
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
}
