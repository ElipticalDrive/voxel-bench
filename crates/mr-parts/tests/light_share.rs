//! The share of a light given by a node of its own: a reader asking it has its provider compiled
//! in, natively and in a shader; only where coloured shadows are requested is a share more than
//! one number, and a technique not giving the colours' is refused there; what the provider's type
//! takes and the provider does not read is not made, nor what a shading reads with a feature left
//! out. So of how open the sky is and of the light arriving from other surfaces, asked of nodes of
//! their own too: a technique for one of the three goes with every one for the others, unchanged.
use mr_core::structure::BuiltStructure;
use mr_core::{Builds, Component, Library, Options};
use mr_testing::{built, frame_stored, on_gpu, unopened};

const SCREEN: [u32; 2] = [64, 40];
const COLOURED: (&str, i32) = ("coloured_shadows", 1);

/// The reader `read` asking `component` for the shares of lights among the test world's cells and
/// materials letting light through, the view requesting `features`.
fn asking(component: &str, features: &[(&'static str, i32)]) -> BuiltStructure {
    built(|s| {
        let view = features.iter().fold(s.input("camera data").named("view").field("w", 64).field("h", 40), |v, &(f, on)| v.field(f, on));
        let world = s.input("world").named("world");
        let cam = s.node("pinhole_camera").named("cam");
        cam.read("view", view);
        let store = s.node("dense_grid").named("store");
        store.read("changes", world);
        let walk = s.node("dda").named("walk");
        walk.read("volume", store.out("volume"));
        let prim = s.node("primary").named("prim");
        prim.read("camera", cam.out("camera"));
        prim.read("query", walk.out("query"));
        prim.read("view", view);
        let lights = s.node("light_mix").named("lights");
        let through = s.node("random_transmission").named("through");
        let share = s.node(component).named("share");
        share.read("hits", prim.out("hits"));
        share.read("view", view);
        share.read("camera", cam.out("camera"));
        share.read("lights", lights.out("lights"));
        share.read("query", walk.out("query"));
        share.read("transmission", through.out("transmission"));
        let read = s.node("share_probe").named("read");
        read.read("share", share.out("share"));
        read.read("view", view);
        s.output(read.out("samples")).named("samples");
    })
}

/// What a structure gives and how it came to: the samples of its second frame, the functions run for
/// it, the calls through dynamic forms, the WGSL type of a share as its provider declares it, and
/// the source built for the reader.
struct Said {
    words: Vec<u32>,
    ran: Vec<String>,
    calls: u64,
    share: String,
    source: String,
}

/// `g` compiled and run; none where a device it asks for cannot be opened here.
fn said(g: &BuiltStructure, lib: &Library, fuse: bool) -> Option<Said> {
    let options = Options { fuse, builds: Builds::Wait, swap_checks: 0, ..Options::default() };
    // Every function in every frame: nothing changes before the second.
    let g = &mr_testing::without(g, lib, mr_core::compile::SKIP_UNCHANGED.name);
    let p = match mr_testing::compile_feeding(g, lib, options) {
        Err(e) if unopened(&e) => return None,
        p => p.unwrap_or_else(|e| panic!("{e:?}")),
    };
    let backend = mr_testing::fusing_backend(lib).expect("a native API that fuses");
    let source = backend.sources_of(p.plan(), "read").0.into_iter().map(|(_, text)| text).collect();
    let provider = p.plan().nodes.iter().find(|n| n.id == "share").expect("the provider");
    let share = provider.decl.outputs[0].element.expect("an element").element("wgsl").expect("in WGSL").name.to_string();
    let mut p = mr_testing::fed(p);
    frame_stored(&mut p, SCREEN).unwrap();
    let open = p.program.open_calls();
    open.counting(true);
    let mut out = frame_stored(&mut p, SCREEN).unwrap();
    let calls = open.calls();
    open.counting(false);
    let words: Vec<u32> = mr_testing::words::<Vec<(String, Vec<u32>)>>(std::mem::take(&mut out)).swap_remove(0).1;
    assert_eq!(words.len(), 4 * 64 * 40);
    Some(Said { words, ran: p.program.ran(), calls, share, source })
}

/// The one number and the colours' of each sample.
fn samples(words: &[u32]) -> Vec<(f32, [f32; 3])> {
    words.as_chunks::<4>().0.iter().map(|w| w.map(f32::from_bits)).map(|[one, r, g, b]| (one, [r, g, b])).collect()
}

/// Natively the provider is compiled into its reader, with every set of features, and gives what
/// its dynamic form gives; without coloured shadows the code built asks one number and answers no
/// colour, that number the one a reader of the colours finds beside them.
#[test]
fn a_share_is_compiled_into_its_reader_in_the_form_it_asks() {
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    for features in [&[][..], &[("extent", 1)], &[("extent", 1), ("transparency", 1)]] {
        let both = [vec![], vec![COLOURED]].map(|more| {
            let g = asking("light_rays", &[features, &more].concat());
            let [dynamic, fused] = [false, true].map(|fuse| said(&g, &lib, fuse).expect("runs on the CPU"));
            assert!(dynamic.calls > 0 && fused.calls == 0, "{features:?} {more:?}: {} and {} calls", dynamic.calls, fused.calls);
            assert_eq!(dynamic.words, fused.words, "{features:?} {more:?}");
            fused
        });
        let [one, each] = &both;
        assert_eq!((one.share.as_str(), each.share.as_str()), ("f32", "vec4<f32>"));
        for (s, coloured) in [(one, false), (each, true)] {
            let code: String = s.source.split_whitespace().collect();
            assert!(code.contains(&format!("Asks::<{coloured}>::samples")), "{features:?}: {}", s.source);
            let made_with = code.split("Has<").skip(1).any(|t| t.split(['>', ',']).next().is_some_and(|f| f.ends_with("::features::coloured_shadows")));
            assert_eq!(made_with, coloured, "{}", s.source);
        }
        let (alone, beside) = (samples(&one.words), samples(&each.words));
        assert!(alone.iter().zip(&beside).all(|(a, b)| a.0.to_bits() == b.0.to_bits() && a.1 == [0.0; 3]), "{features:?}");
        // The materials' numbers alone let light through here: every colour alike.
        assert!(beside.iter().all(|(one, c)| c.iter().all(|x| x == one)), "{features:?}");
        assert!([0.0, 1.0].iter().all(|v| alone.iter().any(|s| s.0 == *v)), "{features:?}: both seen and hidden");
        let partly = alone.iter().any(|s| s.0 > 0.0 && s.0 < 1.0);
        assert_eq!(partly, !features.is_empty(), "{features:?}: a share between");
    }
}

/// In a shader the provider is compiled into its reader too: one number, and with coloured shadows
/// the colours' beside it, all but the few rays grazing an edge as on the CPU.
#[test]
fn a_share_is_compiled_into_a_shader() {
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    for more in [vec![], vec![COLOURED]] {
        let mut g = asking("light_rays", &more);
        let cpu = said(&g, &lib, true).expect("runs on the CPU");
        on_gpu(&mut g, |n| ["store", "walk", "share", "read"].contains(&n.id.as_str()));
        let Some(gpu) = said(&g, &lib, true) else { return };
        assert_eq!(gpu.share, if more.is_empty() { "f32" } else { "vec4<f32>" });
        let equal = samples(&cpu.words).iter().zip(&samples(&gpu.words)).filter(|(a, b)| a == b).count();
        println!("{more:?}: {equal} of {} as on the CPU", 64 * 40);
        assert!(equal * 100 >= 64 * 40 * 99, "{more:?}: {equal} equal");
        assert!(gpu.ran.iter().all(|f| !f.starts_with("prim.")), "{:?}", gpu.ran);
    }
}

/// The hits and the camera the type takes for techniques working on what is seen, which casting
/// rays reads none of, are not made for it.
#[test]
fn what_a_provider_does_not_read_is_not_made() {
    let lib = mr_parts::library();
    for fuse in [false, true] {
        let s = said(&asking("light_rays", &[]), &lib, fuse).expect("runs on the CPU");
        assert!(s.ran.iter().any(|f| f.starts_with("read.")), "{:?}", s.ran);
        assert!(s.ran.iter().all(|f| !f.starts_with("prim.")), "fuse {fuse}: {:?}", s.ran);
    }
}

/// What feeds an input of a shading that exists only with a feature is not made without it: here
/// the levels of pictures, on the CPU built together or not, the shading's shares found as before.
#[test]
fn what_feeds_a_shading_s_feature_is_not_made_without_it() {
    let lib = mr_parts::library();
    let shading = |on: i32| {
        built(|s| {
            let view = s.input("camera data").named("view").field("w", 64).field("h", 40).field("textures", 1);
            let view = view.field("mip_levels", on).field("footprint", on);
            let world = s.input("world").named("world");
            let of = [("pinhole_camera", "cam"), ("dense_grid", "store"), ("dda", "walk"), ("primary", "prim")];
            let [cam, store, walk, prim] = of.map(|(c, id)| s.node(c).named(id));
            let shade = s.node("lit_shade").named("shade");
            mr_testing::spine(s, view, world, [cam, store, walk, prim, shade]);
            shade.read("lights", world);
            shade.read("camera", cam.out("camera"));
            shade.read("pictures", world);
            mr_testing::shared(s, "light_rays", None, view, world, [cam, walk, prim, shade]);
            let levels = s.node("picture_levels").named("levels");
            levels.read("pictures", world);
            shade.read("levels", levels.out("levels"));
        })
    };
    for (on, fuse) in [(0, false), (0, true), (1, false), (1, true)] {
        let options = Options { fuse, builds: Builds::Wait, swap_checks: 0, ..Options::default() };
        let made = mr_testing::compile_feeding(&shading(on), &lib, options);
        let mut p = made.map(mr_testing::fed).unwrap_or_else(|e| panic!("{e:?}"));
        frame_stored(&mut p, SCREEN).unwrap();
        let ran = p.program.ran();
        let of = |id: &str| ran.iter().any(|f| f.starts_with(id));
        assert!(of("store.") && of("shade."), "{ran:?}");
        assert_eq!(of("levels."), on == 1, "mip levels {on}, fuse {fuse}: {ran:?}");
    }
}

/// A technique giving one number alone is refused where coloured shadows are requested, the edge
/// named; where they are not it is taken, and gives what one giving them gives.
#[test]
fn a_technique_without_the_colours_is_refused_where_they_are_requested() {
    let mut lib = mr_parts::library();
    let made = lib.component("light_rays").expect("in the library");
    let grey = move || {
        let mut c: Component = made.clone();
        c.outputs[0].gives.clear();
        c
    };
    lib.components_mut().push(("grey_rays", mr_core::component_maker(grey)));
    let [grey, both] = ["grey_rays", "light_rays"].map(|c| said(&asking(c, &[("transparency", 1)]), &lib, true).expect("runs on the CPU"));
    assert_eq!((grey.words, grey.share), (both.words, both.share));
    let e = mr_testing::compile_feeding(&asking("grey_rays", &[COLOURED]), &lib, Options::default()).err().expect("refused");
    let e: Vec<String> = e.iter().map(ToString::to_string).collect();
    assert!(e.len() == 1 && e[0].starts_with("read.share: ") && e[0].contains("colour") && e[0].contains("`share` does not give"), "{e:?}");
}

/// One technique planted for the shares of lights, for how open the sky is or for the light arriving
/// goes with every technique the library has for the other two: nothing is written per pair.
#[test]
fn a_technique_goes_with_every_technique_for_the_rest_of_the_light() {
    let _keep = mr_core::Keep::new();
    let mut lib = mr_parts::library();
    // Each a generator of its edge type made a node: written in a file of its own, naming none.
    let planted = [("planted_shares", "light_rays", "hard_shares"), ("planted_openness", "ambient_occlusion", "told_openness"), ("planted_light", "bounce_rays", "told_arriving")];
    for (name, _, from) in planted {
        let made = lib.component(from).expect("in the library");
        lib.components_mut().push((name, mr_core::component_maker(move || Component { meta: &[], ..made.clone() })));
    }
    // The techniques the library has of the type of `like`, the planted ones left out.
    let made = lib.made();
    let of = |like: &str| -> Vec<String> {
        let ty = made.type_name(made.part(like).expect("listed")).expect("typed");
        let own = made.of_type(ty).filter(|p| p.meaning == Some(mr_core::Meaning::Compared) && planted.iter().all(|t| t.0 != p.name));
        own.map(|p| p.name.to_string()).collect()
    };
    let [shares, opens, arrivings] = planted.map(|(_, like, _)| of(like));
    assert!(shares.len() > 1 && opens.len() > 1 && !arrivings.is_empty(), "{shares:?} {opens:?} {arrivings:?}");
    let own = |i: usize| vec![planted[i].0.to_string()];
    let mut tried = 0;
    for (shares, opens, arrivings) in [(own(0), opens.clone(), arrivings.clone()), (shares.clone(), own(1), arrivings), (shares, opens, own(2))] {
        let all = shares.len() * opens.len() * arrivings.len();
        for i in 0..all {
            let (s, o, a) = (&shares[i % shares.len()], &opens[i / shares.len() % opens.len()], &arrivings[i / shares.len() / opens.len()]);
            let picture = |feature: &str| {
                let mut g = mr_testing::structure(&format!("spine-sunlit {feature}"));
                for (id, component) in [("share", s), ("openness", o), ("arriving", a)] {
                    mr_testing::node_mut(&mut g, id).component = component.clone();
                }
                let made = mr_testing::compile_feeding(&g, &lib, Options { builds: Builds::Wait, swap_checks: 0, ..Options::default() });
                let mut p = made.map(mr_testing::fed).unwrap_or_else(|e| panic!("{s} {o} {a} {feature}: {e:?}"));
                let words = mr_testing::words::<Vec<(String, Vec<u32>)>>(frame_stored(&mut p, SCREEN).unwrap()).swap_remove(0).1;
                let ran = p.program.ran();
                (words, ran)
            };
            let [plain, open, lit] = ["", "view.occlusion=1", "view.bounces=1"].map(picture);
            assert!(plain.0 != open.0 && plain.0 != lit.0 && open.0 != lit.0, "{s} {o} {a}: each feature shows");
            assert!(plain.1.iter().all(|f| f != "arriving.arriving" && f != "openness.openness"), "{:?}", plain.1);
            assert!(open.1.iter().all(|f| f != "arriving.arriving"), "{:?}", open.1);
            tried += 1;
        }
    }
    println!("{tried} combinations");
}
