//! Open functions compiled into native callers: in every structure of the library whose dynamic
//! form calls open functions through their values (per pixel, per step, per item), the built
//! form calls none so, every caller built with its providers in place, whatever its domain,
//! and both give the same images. And every native component offering or calling open
//! functions states the element function a build needs. With planted parts: open functions that
//! may be missing are compiled in where given, and where not (left unbound, or their feature off)
//! their caller, generic over them, is built too.
use mr_testing::shipped_and;

use mr_core::{Access, Builds, Component, Domain, Feature, FnDecl, BuiltStructure, Options, Out, Port, Program, Read, Write};
use mr_parts::image::Image;
use mr_parts::planted::{self, once};
use mr_testing::{built, edge_mut, end, link};

const SCREEN: [u32; 2] = [64, 40];

/// The images of the third frame of `g` (the world arrives on the first; the third runs after
/// any frame that checks a build), and the calls made through dynamic forms in it.
fn counted(g: &BuiltStructure, options: Options) -> (Vec<(String, Image)>, u64) {
    let mut p = mr_testing::compile_feeding(g, &mr_parts::library(), options)
        .map(mr_testing::fed)
        .unwrap_or_else(|e| panic!("{e:?}"));
    mr_parts::set_size(&mut p, SCREEN).unwrap();
    p.frame().unwrap();
    p.frame().unwrap();
    let open = p.program.open_calls();
    open.counting(true);
    let out = p.frame().unwrap();
    let calls = open.calls();
    open.counting(false);
    (mr_parts::images(&out, Some(SCREEN)), calls)
}

#[test]
fn native_callers_make_no_indirect_call_of_open_functions_compiled_in() {
    let _keep = mr_core::Keep::new();
    let mut seen = 0;
    // Beside the shipped programs, the native callers of open functions a setting chooses.
    for (name, g) in shipped_and(&["spine walk=brute_walk", "spine-lit view.extent=1"]) {
        let (dynamic, through) = counted(&g, Options { fuse: false, ..Options::default() });
        if through == 0 {
            // No open function called natively (on a device, or none at all).
            continue;
        }
        seen += 1;
        let built = Options { builds: Builds::Wait, swap_checks: 0, ..Options::default() };
        let (compiled, left) = counted(&g, built);
        eprintln!("{name}: {through} calls through dynamic forms unfused, {left} built");
        assert_eq!(left, 0, "{name}: calls through dynamic forms in the built form");
        assert!(dynamic == compiled, "{name}: the built form gives the dynamic form's image");
    }
    assert!(seen > 0, "some structure calls open functions natively");
}

/// The names each choice of `code` (`MODULE::{a, b}` between `$` lines, a name maybe a path
/// ending in it) names, per choice.
fn named(code: &str) -> Vec<Vec<String>> {
    let lines = code.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('$'));
    let text: String = lines.collect();
    let names = text.split("::{").skip(1).map(|c| c.split_once('}').map_or("", |(n, _)| n));
    let last = |n: &str| n.rsplit("::").next().unwrap_or("").trim().to_string();
    names.map(|n| n.split(',').map(last).collect()).collect()
}

#[test]
fn every_native_component_with_open_functions_states_its_element_functions() {
    let lib = mr_parts::library();
    // The native APIs that build code together, each component's code for them naming its
    // element functions (`MODULE::{a, b}`).
    let builds = |a: &&(&str, mr_core::ApiDecl)| a.1.facts.native && a.1.facts.fuses;
    let native: Vec<&str> = lib.apis().iter().filter(builds).map(|(n, _)| *n).collect();
    assert!(!native.is_empty(), "a native API builds code together");
    let mut lacking = vec![];
    let mut checked = 0;
    for (name, make) in lib.components() {
        let c = make();
        for f in &c.functions {
            let calls = f.reads.iter().any(|r| matches!(r, Read::Input { how: Access::Calls, .. }));
            let open = f.domain == Domain::Open || calls;
            for api in native.iter().filter(|a| open && f.apis.contains(a)) {
                checked += 1;
                let choices = c.code.iter().find(|(a, _)| a == api).map(|(_, code)| named(code));
                let names = |ch: Vec<Vec<String>>| {
                    !ch.is_empty() && ch.iter().all(|n| n.iter().any(|n| n == f.name))
                };
                if !choices.is_some_and(names) {
                    lacking.push(format!("{name}.{} ({api})", f.name));
                }
            }
        }
    }
    assert!(checked > 0, "no native component offers or calls open functions");
    assert!(lacking.is_empty(), "with open functions, no element function: {lacking:?}");
}

/// The spine shaded by shadow maps cast through its query `query` (`walk` the primary rays' own, its hits
/// holding the orientation the maps read; `plain` another, holding no part).
fn shadowed(query: &str) -> BuiltStructure {
    built(|s| {
        let view = s.input("camera data").named("view").field("w", 320).field("h", 200).field("lighting", 1);
        let cam = s.node("pinhole_camera").named("cam");
        cam.read("view", view);
        let world = s.input("world").named("world");
        let store = s.node("dense_grid").named("store");
        let walk = s.node("dda").named("walk");
        let plain = s.node("brute_walk").named("plain");
        let prim = s.node("primary").named("prim");
        let shade = s.node("lit_shade").named("shade");
        let light = s.node("random_direction_light").named("light");
        store.read("changes", world);
        walk.read("volume", store.out("volume"));
        plain.read("volume", store.out("volume"));
        prim.read("camera", cam.out("camera"));
        prim.read("query", walk.out("query"));
        shade.read("hits", prim.out("hits"));
        shade.read("materials", world);
        shade.read("sky", world);
        shade.read("lights", light.out("lights"));
        shade.read("camera", cam.out("camera"));
        let caster = if query == "walk" { walk } else { plain };
        mr_testing::shared(s, "shadow_map", None, view, light.out("lights"), [cam, caster, prim, shade]);
        prim.read("view", view);
        shade.read("view", view);
        s.output(shade.out("colour")).named("image");
    })
}



/// A caller reading hits apart from the query it calls is built for each holding of both: its
/// hits holding a part its query's do not (`widened`), and both holding it (`held`).
#[test]
fn a_caller_of_a_query_holding_fewer_parts_than_its_hits_is_built() {
    let _keep = mr_core::Keep::new();
    for query in ["plain", "walk"] {
        let g = shadowed(query);
        let (dynamic, through) = counted(&g, Options { fuse: false, ..Options::default() });
        assert!(through > 0, "{query}: the maps call their query through its dynamic form");
        let built = Options { builds: Builds::Wait, swap_checks: 0, ..Options::default() };
        let (compiled, left) = counted(&g, built);
        assert_eq!(left, 0, "{query}: calls through dynamic forms in the built form");
        assert!(dynamic == compiled, "{query}: the built form gives the dynamic form's image");
    }
}

/// Every open read called at run time where its caller's API compiles code together says why it
/// is not compiled in: here a join of two queries observed on its way to the primary rays is made
/// at run time, so the queries it calls, though fit to be compiled into it, are called at run time too.
#[test]
fn an_open_read_called_at_run_time_by_a_fusing_caller_says_why() {
    let mut g = shadowed("walk");
    g.nodes.push(mr_testing::node_of("join", "nearest_of"));
    let into = edge_mut(&mut g, "walk.query", "prim.query");
    (into.from, into.observe) = (end("join.query"), Some("joined".into()));
    let at = g.edges.iter().position(|e| e.from == end("join.query")).unwrap();
    let joined = [link("walk.query", "join.first"), link("plain.query", "join.second")];
    g.edges.splice(at..at, joined);
    let p = mr_testing::compile_feeding(&g, &mr_parts::library(), Options::default()).unwrap_or_else(|e| panic!("{e:?}"));
    let called: Vec<_> = p.edges().iter().filter(|e| matches!(e.how, mr_core::EdgeHow::Called(_))).collect();
    let joined = called.iter().find(|e| e.edge == "walk.query -> join.first").expect("the join's call of the walk at run time");
    assert!(joined.to_string().contains("made at run time"), "{joined}");
    for e in called {
        assert!(matches!(&e.how, mr_core::EdgeHow::Called(Some(_))), "called without its reason: {e}");
    }
}

/// A planted caller of a table and of a second one, which may be left unbound and exists only
/// with a planted feature: bound, left unbound, and bound with its feature off, it is built, the
/// tables given compiled in, and gives what the dynamic form gives.
#[test]
fn a_caller_of_open_functions_that_may_be_missing_is_built_with_and_without_them() {
    const SHINE: Feature = Feature { name: "shine", doc: "planted", concerns: &[] };
    let _keep = mr_core::Keep::new();
    let mut lib = mr_parts::library();
    let apis = planted::apis(&lib);
    let table = move |name| Port::of::<once::Value>(name).code(apis.0, once::OPEN);
    let gives = move || Component {
        outputs: vec![table("table")],
        functions: vec![FnDecl { writes: vec![Write::Output { port: 0, how: Out::Callable }], apis: vec![apis.0], ..FnDecl::new("table", Domain::Open) }],
        code: vec![(apis.0, once::GIVE)],
        ..Component::new("A planted part.", mr_core::node_maker(|_| Box::new(once::Giver)))
    };
    let maybe = move || Component {
        inputs: vec![table("p"), table("q").only_with(SHINE).optional(), planted::sight::sight("view", apis.0, apis.1).reads("shine")],
        outputs: vec![planted::list("out", apis)],
        functions: vec![FnDecl {
            reads: [0, 1].map(|input| Read::Input { input, how: Access::Calls }).to_vec(),
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec![apis.0],
            ..FnDecl::new("maybe", Domain::Once)
        }],
        code: vec![(apis.0, once::MAYBE)],
        ..Component::new("A planted part.", mr_core::node_maker(|_| Box::new(once::Maybe)))
    };
    lib.components_mut().extend([("table", mr_core::component_maker(gives)), ("maybe", mr_core::component_maker(maybe))]);
    for (bound, shine, want) in [(true, 1, 38 + 52), (false, 1, 38 + 1), (true, 0, 38 + 1)] {
        let g = built(|s| {
            let view = s.input("Vec<Sight<0>>").named("v").field("shine", shine);
            let [p, q] = ["p", "q"].map(|n| s.node("table").named(n));
            let m = s.node("maybe").named("m");
            m.read("p", p.out("table"));
            if bound {
                m.read("q", q.out("table"));
            }
            m.read("view", view);
            s.output(m.out("out")).named("out");
        });
        for fuse in [false, true] {
            let options = Options { fuse, builds: Builds::Wait, swap_checks: 0, ..Options::default() };
            let mut p = Program::compile_with(&g, &lib, options).unwrap_or_else(|e| panic!("{e:?}"));
            let open = p.open_calls();
            open.counting(true);
            let out = p.next_values().unwrap();
            let calls = open.calls();
            open.counting(false);
            let what = format!("bound {bound}, shine {shine}, fuse {fuse}");
            assert_eq!(out[0].words[..], [want], "{what}");
            assert_eq!(calls == 0, fuse, "{what}: {calls} calls through dynamic forms");
        }
    }
}
