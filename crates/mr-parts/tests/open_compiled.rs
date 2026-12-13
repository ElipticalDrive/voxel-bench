//! Open functions compiled into native callers: in every graph of the library whose dynamic
//! form calls open functions through their values (per pixel, per step, per item), the built
//! form calls none so, every caller built with its providers in place, whatever its domain,
//! and both give the same images. And every native component offering or calling open
//! functions states the element function a build needs.
use mr_testing::graph;
use std::fs;

use mr_core::{Access, Builds, Domain, Graph, Options, Read};
use mr_parts::image::Image;

const GRAPHS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs");
const SCREEN: [u32; 2] = [64, 40];

/// The images of the third frame of `g` (the world arrives on the first; the third runs after
/// any frame that checks a build), and the calls made through dynamic forms in it.
fn counted(g: &Graph, options: Options) -> (Vec<(String, Image)>, u64) {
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
    let files = fs::read_dir(GRAPHS).unwrap();
    let mut names: Vec<String> = files.map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    let mut seen = 0;
    for name in names.iter().filter(|n| n.ends_with(".graph")) {
        let g = graph(name);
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
    assert!(seen > 0, "some graph calls open functions natively");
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

/// The spine shaded by shadow rays, its query `query` (`walk` the primary rays' own, its hits
/// holding the orientation the shading reads; `plain` another, holding no part).
fn shadowed(query: &str) -> Graph {
    Graph::parse(&shadowed_text(query)).unwrap()
}

/// [`shadowed`]'s text.
fn shadowed_text(query: &str) -> String {
    format!(
        "input view : camera data w=320 h=200
node cam = pinhole_camera
edge view -> cam.view
input world : world
node store = dense_grid
node walk = dda
node plain = brute_walk
node prim = primary
node shade = shadow_rays
node sun = random_sunlight
edge world -> store.changes
edge store.volume -> walk.volume
edge store.volume -> plain.volume
edge cam.camera -> prim.camera
edge walk.query -> prim.query
edge prim.hits -> shade.hits
edge world -> shade.materials
edge world -> shade.sky
edge sun.lights -> shade.lights
edge cam.camera -> shade.camera
edge {query}.query -> shade.query
edge view -> prim.view
edge view -> shade.view
output image = shade.colour
"
    )
}

/// A caller reading hits apart from the query it calls is built for each holding of both: its
/// hits holding a part its query's do not (`widened`), and both holding it (`held`).
#[test]
fn a_caller_of_a_query_holding_fewer_parts_than_its_hits_is_built() {
    let _keep = mr_core::Keep::new();
    for query in ["plain", "walk"] {
        let g = shadowed(query);
        let (dynamic, through) = counted(&g, Options { fuse: false, ..Options::default() });
        assert!(through > 0, "{query}: the shading calls its query through its dynamic form");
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
    let text = shadowed_text("walk").replace(
        "edge walk.query -> prim.query\n",
        "node join = nearest_of\nedge walk.query -> join.first\nedge plain.query -> join.second\n\
         edge join.query -> prim.query observe joined\n",
    );
    let g = Graph::parse(&text).unwrap_or_else(|e| panic!("{e}"));
    let p = mr_testing::compile_feeding(&g, &mr_parts::library(), Options::default()).unwrap_or_else(|e| panic!("{e:?}"));
    let called: Vec<_> = p.edges().iter().filter(|e| matches!(e.how, mr_core::EdgeHow::Called(_))).collect();
    let joined = called.iter().find(|e| e.edge == "walk.query -> join.first").expect("the join's call of the walk at run time");
    assert!(joined.to_string().contains("made at run time"), "{joined}");
    for e in called {
        assert!(matches!(&e.how, mr_core::EdgeHow::Called(Some(_))), "called without its reason: {e}");
    }
}
