//! The spine (camera and world, one voxel storage, a walk, primary rays, shading) against its
//! reference graph (the brute-force reference walk), judged by the image: a smoke run of the
//! graph as given, then the compiler's work on it (placements on devices, nodes split across
//! devices, APIs chosen, one-unit kernels, live knobs, fusion), each variant matching the
//! reference. Components themselves are checked against their types' references by the
//! component checks (`tests/references.rs`).
use std::fs;
use std::sync::{Mutex, OnceLock};

use mr_parts::{Fed, image::Image};
use mr_core::{ApiType, Builds, Component, Graph, Library, Options, Port, Program};

const GRAPHS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs");
const SCREEN: [u32; 2] = [160, 100];

fn graph(name: &str) -> Graph {
    Graph::parse(&fs::read_to_string(format!("{GRAPHS}/{name}")).unwrap()).unwrap()
}

/// Two frames of `g`'s image output (the world arrives on the first, nothing changes on the
/// second).
fn frames(g: &Graph) -> Vec<Image> {
    frames_with(g, Options::default())
}

fn frames_with(g: &Graph, options: Options) -> Vec<Image> {
    frames_in(&mr_parts::library(), g, options)
}

fn frames_in(lib: &Library, g: &Graph, options: Options) -> Vec<Image> {
    let mut p = Program::compile_with(g, lib, options).map(Fed::new).unwrap_or_else(|e| panic!("{e:?}"));
    (0..2)
        .map(|_| {
            frame(&mut p, SCREEN).unwrap()
                .into_iter()
                .find(|(n, _)| n == "image")
                .unwrap()
                .1
        })
        .collect()
}

/// The spine's views: the default camera and a low one looking across the floor.
fn views(g: &Graph) -> Vec<Graph> {
    let mut low = g.clone();
    let view = low.inputs.iter_mut().find(|i| i.name == "view").unwrap();
    view.fields.extend([
        ("x".into(), 30.0),
        ("y".into(), 2.5),
        ("z".into(), -6.0),
        ("ty".into(), 6.0),
    ]);
    vec![g.clone(), low]
}

fn assert_matches(g: &Graph, what: &str) {
    assert_matches_with(g, what, Options::default());
}

fn assert_matches_with(g: &Graph, what: &str, options: Options) {
    assert_matches_in(&mr_parts::library(), g, what, options);
}

fn assert_matches_in(lib: &Library, g: &Graph, what: &str, options: Options) {
    for (v, (view, reference)) in views(g)
        .iter()
        .zip(views(&graph("spine-reference.graph")))
        .enumerate()
    {
        let reference = frames(&reference);
        for (f, image) in frames_in(lib, view, options).iter().enumerate() {
            let share = image.matching(&reference[f]);
            assert_eq!(
                share,
                1.0,
                "{what}, view {v}, frame {f}: {:.3} % of pixels equal the reference",
                100.0 * share
            );
        }
    }
}

/// A smoke run: the graph as given, its default view.
#[test]
fn spine_matches_reference() {
    let (images, reference) = (frames(&graph("spine.graph")), frames(&graph("spine-reference.graph")));
    for (f, (a, b)) in images.iter().zip(&reference).enumerate() {
        assert_eq!(a.matching(b), 1.0, "spine.graph, frame {f}");
    }
}

/// Another shape with the spine's answer: the world's faces scattered into the screen, the
/// nearest winning per pixel, fused (as the rules decide) and with fusion off.
#[test]
fn scattered_faces_match_reference() {
    let g = graph("faces.graph");
    assert_matches(&g, "faces.graph");
    assert_matches_with(
        &g,
        "faces.graph unfused",
        Options {
            fuse: false,
            ..Options::default()
        },
    );
}

/// The same with the raster and shading on the GPU, by compute and by the hardware rasteriser
/// (skipped where `gpu` cannot be opened).
#[test]
fn scattered_faces_on_the_gpu_match_reference() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    for name in ["faces-gpu.graph", "faces-hardware.graph"] {
        let g = graph(name);
        if let Err(e) = Program::compile(&g, &mr_parts::library()).map(Fed::new) {
            assert!(
                e.iter().all(|e| e.reason.contains("cannot be opened")),
                "{e:?}"
            );
            eprintln!("SKIPPED: {e:?}");
            return;
        }
        assert_matches(&g, name);
        assert_matches_with(
            &g,
            &format!("{name} unfused"),
            Options {
                fuse: false,
                ..Options::default()
            },
        );
    }
}

/// Every placement of the nodes of the spine and of the faces graph in the default kernel and a
/// kernel on the device `gpu`, with every component that fits a node `store` or `raster` (in
/// either kernel): each valid one
/// matches the reference; an invalid one may only lack code for its back end, carry a type with
/// no stored form across back ends, or ask for what a back end does not run yet. Skipped,
/// saying so, where that device cannot be opened. The placements are listed ([`gpu_placements`])
/// and dealt out to [`PLACEMENT_CHUNKS`] tests (each running those at its index modulo that), so
/// they run in parallel and none is run twice.
const PLACEMENT_CHUNKS: usize = 8;

macro_rules! placement_chunks {
    ($($name:ident = $k:literal),* $(,)?) => {
        const _: () = assert!(PLACEMENT_CHUNKS == [$($k),*].len(), "one test per chunk");
        $(
            #[test]
            fn $name() {
                every_placement_matches_reference($k);
            }
        )*
    };
}

placement_chunks!(
    placements_chunk_0 = 0,
    placements_chunk_1 = 1,
    placements_chunk_2 = 2,
    placements_chunk_3 = 3,
    placements_chunk_4 = 4,
    placements_chunk_5 = 5,
    placements_chunk_6 = 6,
    placements_chunk_7 = 7,
);

/// The graphs [`gpu_placements`] lists, found once for every test using them, with what
/// finding them cost.
struct Placements {
    all: Vec<(&'static str, Graph)>,
    /// Components of the storage node's type, per graph file, summed: those tried there.
    candidates: usize,
    /// Graphs compiled to find which of them compile.
    compiled: usize,
    /// Component declarations made on the way ([`mr_core::components_made`]).
    made: usize,
}

static PLACEMENTS: OnceLock<Option<Placements>> = OnceLock::new();

/// Every graph to try on the GPU: per graph file (its name), each variant of its storage node
/// (a component of its node type) that compiles at all, each set of nodes in the `gpu` kernel.
/// `None` where `gpu` cannot be opened.
fn gpu_placements() -> Option<(Library, &'static [(&'static str, Graph)])> {
    let p = PLACEMENTS.get_or_init(find_placements).as_ref()?;
    Some((mr_parts::library(), &p.all))
}

fn find_placements() -> Option<Placements> {
    let lib = mr_parts::library();
    if let Err(e) = Program::compile(&graph("spine-gpu.graph"), &lib).map(Fed::new) {
        assert!(
            e.iter().all(|e| e.reason.contains("cannot be opened")),
            "{e:?}"
        );
        eprintln!("SKIPPED: {e:?}");
        return None;
    }
    let made_before = mr_core::components_made();
    let made = lib.made();
    let (mut candidates, mut compiled) = (0, 0);
    let mut all = vec![];
    for name in ["spine.graph", "faces.graph"] {
        let mut base = graph(name);
        base.kernels.push(("gpu".into(), vec!["gpu".into()]));
        let n = base.nodes.len();
        let variants: Vec<Graph> = match base
            .nodes
            .iter()
            .position(|n| n.id == "store" || n.id == "raster")
        {
            Some(at) => made
                .of_type(slot_type(&made, &base.nodes[at].component))
                .map(|p| {
                    candidates += 1;
                    let mut g = base.clone();
                    g.nodes[at].component = p.name.to_string();
                    g
                })
                .filter(|g| {
                    let mut on_gpu = g.clone();
                    on_gpu.nodes[at].kernel = Some("gpu".into());
                    compiled += 1;
                    Program::compile(g, &lib).map(Fed::new).is_ok() || {
                        compiled += 1;
                        Program::compile(&on_gpu, &lib).map(Fed::new).is_ok()
                    }
                })
                .collect(),
            None => vec![base],
        };
        for variant in &variants {
            for mask in 0..1u32 << n {
                let mut g = variant.clone();
                for (i, node) in g.nodes.iter_mut().enumerate() {
                    node.kernel = (mask >> i & 1 == 1).then(|| "gpu".into());
                }
                all.push((name, g));
            }
        }
    }
    let made = mr_core::components_made() - made_before;
    Some(Placements { all, candidates, compiled, made })
}

/// The node type of component `c`, which a node of a shipped graph is.
fn slot_type(made: &mr_core::meta::Made, c: &str) -> &'static str {
    made.part(c).and_then(|p| made.type_name(p)).unwrap_or_else(|| panic!("`{c}` has a node type"))
}

/// The placements are found once and only components of the storage node's type are compiled
/// in its place: at most two compiles each (default kernel, then `gpu`), fewer than trying
/// every component of the library in each graph file.
#[test]
fn placements_are_found_once_from_components_of_the_slots_type() {
    let _keep = mr_core::Keep::new();
    let Some(p) = PLACEMENTS.get_or_init(find_placements) else { return };
    let n = mr_parts::library().components.len();
    println!(
        "{} placements from {} candidates ({n} components, 2 graph files): {} compiles, {} components made",
        p.all.len(),
        p.candidates,
        p.compiled,
        p.made
    );
    assert!(p.compiled <= 2 * p.candidates, "each candidate compiled at most twice");
    assert!(p.candidates < 2 * n, "only components of the slot's node type are tried");
}

fn every_placement_matches_reference(chunk: usize) {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let Some((lib, all)) = gpu_placements() else { return };
    let (mut valid, mut lacking) = (0, 0);
    for (name, g) in all.iter().skip(chunk).step_by(PLACEMENT_CHUNKS) {
        let on_gpu: Vec<String> = g
            .nodes
            .iter()
            .filter(|n| n.kernel.is_some())
            .map(|n| format!("{} ({})", n.id, n.component))
            .collect();
        match Program::compile(g, &lib).map(Fed::new) {
            Ok(_) => {
                valid += 1;
                assert_matches(g, &format!("{name} on the GPU: {on_gpu:?}"));
            }
            Err(errs) => {
                lacking += 1;
                for e in errs {
                    assert!(
                        (e.reason.contains("and has no `") && e.reason.ends_with("` code"))
                            || e.reason.contains("has no stored form to cross")
                            || e.reason.contains("no code to rebuild that state here"),
                        "{name} on the GPU: {on_gpu:?}: {e}"
                    );
                }
            }
        }
    }
    eprintln!("chunk {chunk}: {valid} placements valid and matching, {lacking} lacking code or a stored form");
}

/// At least two placements of each graph file compile (the chunks run each placement, this only
/// compiles them).
#[test]
fn at_least_two_placements_of_each_graph_are_valid() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let Some((lib, all)) = gpu_placements() else { return };
    for name in ["spine.graph", "faces.graph"] {
        let valid = all.iter().filter(|(n, g)| *n == name && Program::compile(g, &lib).map(Fed::new).is_ok()).count();
        assert!(valid >= 2, "{name}");
    }
}

/// Nodes split across both devices of a kernel of two (each device running a share of the
/// rows), every other node on one of them, with every storage that fits: each valid graph
/// matches the reference; an invalid one may only be split where its work is not per pixel,
/// lack code or a stored form, or ask for what is not run yet. Skipped where `gpu` cannot be
/// opened.
#[test]
fn nodes_split_across_devices_match_reference() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    if let Err(e) = Program::compile(&graph("spine-gpu.graph"), &lib).map(Fed::new) {
        assert!(
            e.iter().all(|e| e.reason.contains("cannot be opened")),
            "{e:?}"
        );
        eprintln!("SKIPPED: {e:?}");
        return;
    }
    let mut spine = graph("spine.graph");
    spine
        .kernels
        .push(("both".into(), vec!["cpu".into(), "gpu".into()]));
    let n = spine.nodes.len();
    let (mut valid, mut refused) = (0, 0);
    let made = lib.made();
    let store = &spine.nodes.iter().find(|n| n.id == "store").unwrap().component;
    for c in made.of_type(slot_type(&made, store)).map(|p| p.name) {
        let mut g = spine.clone();
        g.nodes
            .iter_mut()
            .find(|n| n.id == "store")
            .unwrap()
            .component = c.to_string();
        if Program::compile(&g, &lib).map(Fed::new).is_err() {
            continue;
        }
        for (split, rest) in (0..1u32 << n).flat_map(|m| [(m, "cpu"), (m, "gpu")]) {
            let mut g = g.clone();
            for (i, node) in g.nodes.iter_mut().enumerate() {
                node.kernel = Some("both".into());
                node.on = match split >> i & 1 {
                    1 => vec!["cpu".into(), "gpu".into()],
                    _ => vec![rest.into()],
                };
            }
            let what: Vec<String> = g
                .nodes
                .iter()
                .map(|n| format!("{} on {:?}", n.id, n.on))
                .collect();
            match Program::compile(&g, &lib).map(Fed::new) {
                Ok(_) => {
                    valid += 1;
                    assert_matches(&g, &format!("{c} as store: {what:?}"));
                }
                Err(errs) => {
                    refused += 1;
                    for e in errs {
                        assert!(
                            e.reason.starts_with("is split across devices, and")
                                || (e.reason.contains("and has no `")
                                    && e.reason.ends_with("` code"))
                                || e.reason.contains("has no stored form")
                                || e.reason.contains("no code to rebuild that state here"),
                            "{c} as store: {what:?}: {e}"
                        );
                    }
                }
            }
        }
    }
    eprintln!("{valid} split placements valid and matching, {refused} refused");
    assert!(valid >= 4);
}

/// The API given twice, and the components of the library given twice (see [`twice`]).
type MakeComponent = fn() -> Component;

static TWICE: OnceLock<(&'static str, &'static str, Vec<MakeComponent>)> = OnceLock::new();

/// Component `I` of the library, with the code it has for the API given twice as its code for
/// the other name too.
fn alias<const I: usize>() -> Component {
    let (from, to, made) = TWICE.get().expect("set by twice");
    let mut c = made[I]();
    if let Some(&(_, x)) = c.code.iter().find(|(a, _)| a == from) {
        c.code.push((to, x));
    }
    for f in &mut c.functions {
        if f.apis.contains(from) {
            f.apis.push(to);
        }
    }
    for p in c.inputs.iter_mut().chain(&mut c.outputs) {
        alias_port(p);
    }
    c
}

/// Port `p` with its code and stored form for the API given twice given for the other name too;
/// the variants of a type stating parts ([`mr_core::Parts`]) alike.
fn alias_port(p: &mut Port) {
    let (from, to, _) = TWICE.get().expect("set by twice");
    if let Some(&(_, x)) = p.code.iter().find(|(a, _)| a == from) {
        p.code.push((to, x));
    }
    if let Some(stored) = &mut p.stored
        && let Some(t) = stored.types.iter().find(|t| t.api == *from)
    {
        let mut types = stored.types.to_vec();
        types.push(ApiType { api: to, ..*t });
        stored.types = Box::leak(types.into_boxed_slice());
    }
    // Only a type's own variants come here (an aliased variant aliases what its type gives):
    // each type's variant replaced by its alias, the type known by its declared form.
    if let Some(parts) = &mut p.parts {
        let ty = (parts.variant)(0).ty;
        let mut known = VARIANTS.lock().unwrap();
        let k = known.iter().position(|(t, _)| *t == ty).unwrap_or_else(|| {
            known.push((ty, parts.variant));
            known.len() - 1
        });
        assert!(k < VARIANT_ALIASES.len(), "more types with parts than variant aliases");
        parts.variant = VARIANT_ALIASES[k];
    }
}

type Variant = fn(u32) -> Port;

/// The variants (`Parts::variant`) of the library's types stating parts, by their declared
/// type, as met.
static VARIANTS: Mutex<Vec<(std::any::TypeId, Variant)>> = Mutex::new(vec![]);

/// Variant `K` of [`VARIANTS`], aliased.
fn variant_alias<const K: usize>(held: u32) -> Port {
    let variant = VARIANTS.lock().unwrap()[K].1;
    let mut p = variant(held);
    alias_port(&mut p);
    p
}

const VARIANT_ALIASES: [Variant; 8] =
    [variant_alias::<0>, variant_alias::<1>, variant_alias::<2>, variant_alias::<3>, variant_alias::<4>, variant_alias::<5>, variant_alias::<6>, variant_alias::<7>];

macro_rules! aliases {
    ($($i:literal)*) => { [$(alias::<$i> as MakeComponent),*] };
}
const ALIASES: [MakeComponent; 64] = aliases!(
    0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31
    32 33 34 35 36 37 38 39 40 41 42 43 44 45 46 47 48 49 50 51 52 53 54 55 56 57 58 59 60 61
    62 63
);

/// The library with its first API holding words given a second time under another name, every
/// part's code for the one being its code for the other: a device it reaches then has two
/// engines holding words. With that name.
fn twice() -> (Library, &'static str) {
    let mut lib = mr_parts::library();
    let (from, decl) = lib
        .apis
        .iter()
        .find(|(_, d)| !d.facts.native)
        .map(|(n, d)| (*n, d.clone()))
        .expect("an API holding words");
    let to: &'static str = Box::leak(format!("{from}-again").into_boxed_str());
    let (_, _, made) = TWICE.get_or_init(|| (from, to, lib.components.iter().map(|c| c.1).collect()));
    assert!(made.len() <= ALIASES.len(), "more components than aliases");
    for (i, c) in lib.components.iter_mut().enumerate() {
        c.1 = ALIASES[i];
    }
    lib.apis.push((TWICE.get().unwrap().1, decl));
    (lib, TWICE.get().unwrap().1)
}

/// The spine in a kernel on `gpu` with its API holding words given twice (two engines on that
/// device), every node having code for it placed in either, the others in the default kernel,
/// with every storage that fits: each valid placement matches the reference, an open function
/// called in one engine reading its node's state written in the other (copied across through
/// the host whenever it changed) among them; an invalid one may only lack code or a stored
/// form. Skipped where `gpu` cannot be opened. The placements are listed ([`two_engines`]) and
/// dealt out to [`CHUNKS`] tests, each running every one at its index modulo the number of
/// chunks, so they run in parallel and none is run twice.
const CHUNKS: usize = 8;

macro_rules! chunks {
    ($($name:ident = $k:literal),* $(,)?) => {
        const _: () = assert!(CHUNKS == [$($k),*].len(), "one test per chunk");
        $(
            #[test]
            fn $name() {
                every_placement_over_two_engines_holding_words_matches_reference($k);
            }
        )*
    };
}

chunks!(
    two_engines_chunk_0 = 0,
    two_engines_chunk_1 = 1,
    two_engines_chunk_2 = 2,
    two_engines_chunk_3 = 3,
    two_engines_chunk_4 = 4,
    two_engines_chunk_5 = 5,
    two_engines_chunk_6 = 6,
    two_engines_chunk_7 = 7,
);

/// The placements over two engines: the library with its API given twice, the name of the copy,
/// the API's own name, and every graph (store component, nodes in either engine) to try.
/// `None` where `gpu` cannot be opened.
fn two_engines() -> Option<(Library, &'static str, &'static str, Vec<Graph>)> {
    if let Err(e) = Program::compile(&graph("spine-gpu.graph"), &mr_parts::library()).map(Fed::new) {
        assert!(
            e.iter().all(|e| e.reason.contains("cannot be opened")),
            "{e:?}"
        );
        eprintln!("SKIPPED: {e:?}");
        return None;
    }
    let (lib, again) = twice();
    let from = TWICE.get().unwrap().0;
    let mut spine = graph("spine.graph");
    spine.kernels.push(("gpu".into(), vec!["gpu".into()]));
    let mut all = vec![];
    for (c, _) in &lib.components {
        let mut base = spine.clone();
        base.nodes.iter_mut().find(|n| n.id == "store").unwrap().component = c.to_string();
        if Program::compile(&base, &lib).map(Fed::new).is_err() {
            continue;
        }
        let held: Vec<bool> = base
            .nodes
            .iter()
            .map(|n| {
                let decl = lib.component(&n.component).unwrap();
                decl.functions.iter().all(|f| f.apis.contains(&from))
            })
            .collect();
        let movable: Vec<usize> = (0..held.len()).filter(|&i| held[i]).collect();
        for mask in 0..1u32 << movable.len() {
            let mut g = base.clone();
            for (j, &i) in movable.iter().enumerate() {
                let node = &mut g.nodes[i];
                node.kernel = Some("gpu".into());
                node.api = Some(if mask >> j & 1 == 1 { again } else { from }.into());
            }
            all.push(g);
        }
    }
    Some((lib, again, from, all))
}

/// Whether the rays and the store sit in different engines: the rays call the walk, which calls
/// the store's open function, so it runs where the rays run.
fn across_engines(g: &Graph) -> bool {
    let store = g.nodes.iter().find(|n| n.id == "store").unwrap();
    let prim = g.nodes.iter().find(|n| n.id == "prim").unwrap();
    store.api.is_some() && prim.api.is_some() && store.api != prim.api
}

fn every_placement_over_two_engines_holding_words_matches_reference(chunk: usize) {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let Some((lib, _, _, all)) = two_engines() else { return };
    let (mut valid, mut across) = (0, 0);
    for g in all.iter().skip(chunk).step_by(CHUNKS) {
        let what: Vec<String> = g
            .nodes
            .iter()
            .map(|n| format!("{} ({}) in {:?}", n.id, n.component, n.api))
            .collect();
        match Program::compile(g, &lib).map(Fed::new) {
            Ok(_) => {
                valid += 1;
                across += usize::from(across_engines(g));
                assert_matches_in(&lib, g, &format!("{what:?}"), Options::default());
            }
            Err(errs) => {
                for e in errs {
                    assert!(
                        (e.reason.contains("and has no `") && e.reason.ends_with("` code"))
                            || e.reason.contains("has no stored form"),
                        "{what:?}: {e}"
                    );
                }
            }
        }
    }
    eprintln!("chunk {chunk}: {valid} placements valid and matching, {across} with the store and the rays in different engines");
}

/// Some valid placement over two engines has the store and the rays in different engines (the
/// chunks run each placement, this only compiles them).
#[test]
fn some_placement_over_two_engines_has_the_store_and_the_rays_apart() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let Some((lib, _, _, all)) = two_engines() else { return };
    let across = all.iter().filter(|g| Program::compile(g, &lib).map(Fed::new).is_ok() && across_engines(g)).count();
    assert!(across >= 1);
}

/// The same with the world edited every frame after the first, the whole spine on `gpu` and the
/// rays in the other engine (so the store's open function, called by the walk they call, runs
/// there): the store's state, changed by each frame's edits, reaches them anew each frame, every frame matching the reference given the same edits. Skipped where
/// `gpu` cannot be opened.
#[test]
fn state_edited_each_frame_reaches_its_reader_in_another_engine() {
    if Program::compile(&graph("spine-all-gpu.graph"), &mr_parts::library()).map(Fed::new).is_err() {
        eprintln!("SKIPPED: `gpu` cannot be opened");
        return;
    }
    let (lib, again) = twice();
    let mut g = graph("spine-all-gpu.graph");
    let from = TWICE.get().unwrap().0;
    for n in &mut g.nodes {
        n.api = Some(if n.id == "prim" { again } else { from }.into());
    }
    let run = |g: &Graph, lib: &Library| {
        let mut p = Program::compile(g, lib).map(Fed::new).unwrap_or_else(|e| panic!("{e:?}"));
        p.feeder.set("world", "edits", 24.0).unwrap();
        (0..4)
            .map(|_| frame(&mut p, SCREEN).unwrap().into_iter().find(|(n, _)| n == "image").unwrap().1)
            .collect::<Vec<_>>()
    };
    let reference = run(&graph("spine-reference.graph"), &mr_parts::library());
    assert!(reference[1].matching(&reference[3]) < 0.99, "the edits left the image as it was");
    for (f, (a, b)) in run(&g, &lib).iter().zip(&reference).enumerate() {
        assert_eq!(a.matching(b), 1.0, "frame {f}");
    }
}

/// A node may choose its API; one no device of its kernel supports is refused for that alone.
/// Every API the library has is tried on the walk, in the default kernel.
#[test]
fn a_node_chooses_its_api_and_is_refused_only_for_want_of_a_device() {
    let lib = mr_parts::library();
    let spine = graph("spine.graph");
    for (api, _) in &lib.apis {
        let mut g = spine.clone();
        g.nodes.iter_mut().find(|n| n.id == "walk").unwrap().api = Some(api.to_string());
        match Program::compile(&g, &lib).map(Fed::new) {
            Ok(_) => assert_matches(&g, &format!("walk in {api}")),
            Err(e) => {
                assert_eq!(e.len(), 1, "{e:?}");
                assert_eq!(e[0].at, "walk");
                assert!(
                    e[0].reason
                        .starts_with(&format!("no device of its kernel supports API `{api}`")),
                    "{e:?}"
                );
            }
        }
    }
}

/// The whole spine in a kernel on `gpu`, with every storage that fits: its calls run as one
/// unit driven from the device, so a frame where nothing outgrows its room waits for the device
/// at most once, checking the unit's end and reading the image back together (growing costs
/// waits of its own; a frame in which nothing changed runs nothing and waits none); the images
/// match the reference. Skipped where `gpu` cannot be opened.
#[test]
fn a_kernel_on_one_device_drives_itself() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    if let Err(e) = Program::compile(&graph("spine-gpu.graph"), &lib).map(Fed::new) {
        assert!(
            e.iter().all(|e| e.reason.contains("cannot be opened")),
            "{e:?}"
        );
        eprintln!("SKIPPED: {e:?}");
        return;
    }
    let mut spine = graph("spine.graph");
    spine.kernels.push(("gpu".into(), vec!["gpu".into()]));
    spine
        .nodes
        .iter_mut()
        .for_each(|n| n.kernel = Some("gpu".into()));
    let mut tried = 0;
    for (c, _) in &lib.components {
        let mut g = spine.clone();
        g.nodes
            .iter_mut()
            .find(|n| n.id == "store")
            .unwrap()
            .component = c.to_string();
        // The fused form from the first frame: no frames of the dynamic form or checks.
        let wait = Options {
            builds: Builds::Wait,
            ..Options::default()
        };
        let Ok(mut p) = Program::compile_with(&g, &lib, wait).map(Fed::new) else {
            continue;
        };
        tried += 1;
        let waits: Vec<usize> = (0..3).map(|_| (frame(&mut p, SCREEN).unwrap(), p.waits()).1).collect();
        eprintln!("store {c}: waits per frame {waits:?}");
        assert!(
            waits[1..].iter().all(|&w| w <= 1),
            "store {c}: waits per frame {waits:?}"
        );
        assert_matches(&g, &format!("store {c}, all in one kernel on the GPU"));
    }
    assert!(tried >= 2, "{tried} storages fit");
}

#[test]
fn knobs_change_live() {
    let lib = mr_parts::library();
    let low = [("x", 30.0), ("y", 2.5), ("z", -6.0), ("ty", 6.0)];
    let reference = &frames(&views(&graph("spine-reference.graph"))[1])[1];
    let mut all_gpu = graph("spine.graph");
    all_gpu.kernels.push(("gpu".into(), vec!["gpu".into()]));
    all_gpu
        .nodes
        .iter_mut()
        .for_each(|n| n.kernel = Some("gpu".into()));
    for (what, g) in [
        ("spine.graph", graph("spine.graph")),
        ("all on the GPU", all_gpu),
    ] {
        let mut p = match Program::compile(&g, &lib).map(Fed::new) {
            Ok(p) => p,
            Err(e) if e.iter().all(|e| e.reason.contains("cannot be opened")) => {
                eprintln!("SKIPPED {what}: {e:?}");
                continue;
            }
            Err(e) => panic!("{what}: {e:?}"),
        };
        frame(&mut p, SCREEN).unwrap();
        for (k, v) in low {
            p.set_input_field("view", k, v).unwrap();
        }
        let image = frame(&mut p, SCREEN).unwrap()
            .into_iter()
            .find(|(n, _)| n == "image")
            .unwrap()
            .1;
        assert_eq!(image.matching(reference), 1.0, "{what}: camera moved live");
        // A knob whose value the rays' code holds: rebuilt, and the program still runs.
        p.set_knob("prim", "tmax", 500.0).unwrap();
        frame(&mut p, SCREEN).unwrap();
        assert!(p.set_knob("cam", "nope", 1.0).is_err() && p.set_knob("nobody", "x", 1.0).is_err());
    }
}

/// Fusion off and on give the same images (here equal to the reference), and on a back end
/// whose API fuses (the CPU's, by a build of its own, and the GPU's), primary rays are computed
/// inside the shading call instead of being stored and read.
#[test]
fn fusion_off_and_on_agree() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let mut all_gpu = graph("spine.graph");
    all_gpu.kernels.push(("gpu".into(), vec!["gpu".into()]));
    all_gpu
        .nodes
        .iter_mut()
        .for_each(|n| n.kernel = Some("gpu".into()));
    // Per graph: whether prim.hits fuses, and how many functions the fused form does not run
    // (on the CPU the camera's, the store's and the walk's open functions are compiled into the
    // rays too).
    let cases = [
        ("spine.graph", graph("spine.graph"), true, 4),
        ("spine-gpu.graph", graph("spine-gpu.graph"), true, 1),
        ("all on the GPU", all_gpu, true, 1),
    ];
    for (what, g, fuses, not_run) in cases {
        let off = Options {
            fuse: false,
            ..Options::default()
        };
        let wait = Options {
            builds: Builds::Wait,
            ..Options::default()
        };
        let (fused, unfused) = match (
            Program::compile_with(&g, &lib, wait).map(Fed::new),
            Program::compile_with(&g, &lib, off).map(Fed::new),
        ) {
            (Ok(a), Ok(b)) => (a.calls(), b.calls()),
            (Err(e), _) if e.iter().all(|e| e.reason.contains("cannot be opened")) => {
                eprintln!("SKIPPED {what}: {e:?}");
                continue;
            }
            (a, b) => panic!("{what}: {:?} {:?}", a.err(), b.err()),
        };
        eprintln!("{what}: fused {fused:?}, unfused {unfused:?}");
        assert!(unfused.contains(&"prim.hits".to_string()), "{what}");
        assert_eq!(
            !fused.contains(&"prim.hits".to_string()),
            fuses,
            "{what}: {fused:?}"
        );
        assert_eq!(fused.len() + not_run, unfused.len(), "{what}");
        assert!(fused.iter().all(|c| unfused.contains(c)), "{what}");
        // Built in the background (the default): the dynamic form runs until the fused one is
        // built, compared with it on one frame (shown), and swapped in; a knob changed
        // meanwhile builds it again with the new value. With no check it swaps at once.
        let low = &views(&graph("spine-reference.graph"))[1];
        let low_reference = frames(low);
        let mut images = vec![];
        for checks in [1, 0] {
            let options = Options {
                swap_checks: checks,
                ..Options::default()
            };
            let mut p = Program::compile_with(&g, &lib, options).map(Fed::new).unwrap();
            assert_eq!(
                (p.calls(), !p.building().is_empty()),
                (unfused.clone(), fuses),
                "{what}"
            );
            for f in 0..2 {
                for (k, v) in &low.inputs.iter().find(|i| i.name == "view").unwrap().fields {
                    p.set_input_field("view", k, *v).unwrap();
                }
                // A knob changed meanwhile, and back: built again with the value it ends at.
                let knob = lib.component(&g.nodes.iter().find(|n| n.id == "prim").unwrap().component).unwrap().knobs[0].clone();
                p.set_knob("prim", knob.name, knob.default + 1.0).unwrap();
                p.set_knob("prim", knob.name, knob.default).unwrap();
                if f == 1 {
                    p.finish_builds();
                    let swapped = if checks == 0 {
                        fused.clone()
                    } else {
                        unfused.clone()
                    };
                    assert_eq!(p.calls(), swapped, "{what}, {checks} checks");
                    assert!(
                        p.build_failures().is_empty(),
                        "{what}: {:?}",
                        p.build_failures()
                    );
                }
                images.push(
                    frame(&mut p, SCREEN).unwrap()
                        .into_iter()
                        .find(|(n, _)| n == "image")
                        .unwrap()
                        .1,
                );
            }
            assert_eq!(
                (p.calls(), !p.building().is_empty()),
                (fused.clone(), false),
                "{what}, {checks} checks"
            );
            let shown: Vec<_> = p
                .swap_checks()
                .iter()
                .map(|c| (c.function.as_str(), c.frames, c.equal.clone()))
                .collect();
            let expected = if checks == 0 {
                vec![]
            } else {
                vec![("shade.colour", 1, Ok(1.0))]
            };
            assert_eq!(shown, expected, "{what}");
        }
        let low_reference = [low_reference.clone(), low_reference].concat();
        for (f, image) in images.iter().enumerate() {
            assert_eq!(
                image.matching(&low_reference[f]),
                1.0,
                "{what}, built in the background, frame {} of run {}",
                f % 2,
                f / 2
            );
        }
        for (view, reference) in views(&g).iter().zip(views(&graph("spine-reference.graph"))) {
            let reference = frames(&reference);
            let (a, b) = (frames(view), frames_with(view, off));
            for f in 0..2 {
                assert_eq!(
                    a[f].matching(&b[f]),
                    1.0,
                    "{what}, frame {f}: fused against unfused"
                );
                assert_eq!(
                    a[f].matching(&reference[f]),
                    1.0,
                    "{what}, frame {f}: against the reference"
                );
            }
        }
    }
}

/// The graph decides fusion per edge: `apart` keeps an edge stored where the rule would fuse
/// it, `fuse` is refused with the rule's reason where it cannot be, and on an edge carrying an
/// open function; fusion off ignores the marks. Every edge's outcome is shown.
#[test]
fn the_graph_marks_fusion_per_edge() {
    use mr_core::EdgeHow;
    let lib = mr_parts::library();
    let marked = |name: &str, edge_to: &str, mark: bool| {
        let mut g = graph(name);
        g.edges
            .iter_mut()
            .find(|e| e.to.to_string() == edge_to)
            .unwrap()
            .fuse = Some(mark);
        g
    };
    let how = |p: &Program, edge_to: &str| {
        p.edges()
            .iter()
            .find(|e| e.edge.ends_with(edge_to))
            .unwrap()
            .how
            .clone()
    };
    // On the CPU the rule fuses (built together); `apart` keeps it stored.
    let p = Program::compile(&graph("spine.graph"), &lib).map(Fed::new).unwrap();
    assert_eq!(how(&p, "shade.hits"), EdgeHow::Fused);
    let p = Program::compile(&marked("spine.graph", "shade.hits", false), &lib).map(Fed::new).unwrap();
    assert_eq!(
        how(&p, "shade.hits"),
        EdgeHow::Stored("marked `apart`".into())
    );
    let refused = Program::compile(&marked("spine.graph", "prim.camera", false), &lib).map(Fed::new)
        .err()
        .unwrap();
    assert!(
        refused.iter().any(|e| e.reason.contains("open function")),
        "{refused:?}"
    );
    // On the CPU an open function is compiled into its caller where the build can hold both;
    // with fusion off it is called through its value.
    let p = Program::compile(&graph("spine.graph"), &lib).map(Fed::new).unwrap();
    assert_eq!(how(&p, "prim.camera"), EdgeHow::CompiledIn);
    let off = Options {
        fuse: false,
        ..Options::default()
    };
    let p = Program::compile_with(&graph("spine.graph"), &lib, off).map(Fed::new).unwrap();
    assert_eq!(how(&p, "prim.camera"), EdgeHow::Called);
    let p = Program::compile_with(&marked("spine.graph", "shade.hits", true), &lib, off).map(Fed::new).unwrap();
    assert_eq!(
        how(&p, "shade.hits"),
        EdgeHow::Stored("fusion is off".into())
    );
    // On the GPU the rule fuses; `apart` keeps it stored, `fuse` agrees.
    let p = match Program::compile(&graph("spine-gpu.graph"), &lib).map(Fed::new) {
        Ok(p) => p,
        Err(e) if e.iter().all(|e| e.reason.contains("cannot be opened")) => {
            return eprintln!("SKIPPED: {e:?}");
        }
        Err(e) => panic!("{e:?}"),
    };
    assert_eq!(
        (how(&p, "shade.hits"), how(&p, "prim.camera")),
        (EdgeHow::Fused, EdgeHow::CompiledIn)
    );
    let p = Program::compile(&marked("spine-gpu.graph", "shade.hits", true), &lib).map(Fed::new).unwrap();
    assert_eq!(how(&p, "shade.hits"), EdgeHow::Fused);
    let p = Program::compile(&marked("spine-gpu.graph", "shade.hits", false), &lib).map(Fed::new).unwrap();
    assert_eq!(
        how(&p, "shade.hits"),
        EdgeHow::Stored("marked `apart`".into())
    );
    assert!(
        p.calls().contains(&"prim.hits".to_string()),
        "{:?}",
        p.calls()
    );
    // Reader and writer on different back ends: `fuse` is refused with the rule's reason.
    let mut split = marked("spine-gpu.graph", "shade.hits", true);
    split
        .nodes
        .iter_mut()
        .find(|n| n.id == "shade")
        .unwrap()
        .kernel = None;
    let refused = Program::compile(&split, &lib).map(Fed::new).err().unwrap();
    assert!(
        refused
            .iter()
            .any(|e| e.reason.contains("marked `fuse`") && e.reason.contains("same one back end")),
        "{refused:?}"
    );
}

/// One frame of `p` at the frame size `s` (its size inputs set first): the outputs an observer
/// shows, as images.
#[allow(dead_code)]
fn frame(p: &mut Fed, s: [u32; 2]) -> Result<Vec<(String, Image)>, mr_core::Failure> {
    // A failed program refuses inputs; its frame says why.
    let _ = mr_parts::set_size(p, s);
    p.frame().map(|o| mr_parts::images(&o, Some(s)))
}

/// One frame of `p` at the frame size `s` (its size inputs set first): every output's words.
#[allow(dead_code)]
fn frame_stored(p: &mut Fed, s: [u32; 2]) -> Result<Vec<(String, Vec<u32>, mr_core::Stored)>, mr_core::Failure> {
    // A failed program refuses inputs; its frame says why.
    let _ = mr_parts::set_size(p, s);
    p.frame_stored()
}
