//! The spine (camera and world, one voxel storage, a walk, primary rays, shading) against its
//! reference graph (the brute-force reference walk), judged by the image: a smoke run of the
//! graph as given, then the compiler's work on it (placements on devices, nodes split across
//! devices, APIs chosen, one-unit kernels, live knobs, fusion), each variant matching the
//! reference. Components themselves are checked against their types' references by the
//! component checks (`tests/references.rs`).
use mr_testing::{unfed, edge_between, frame, graph, rays, shown, storage, unopened, walk};
use std::sync::OnceLock;

use mr_parts::image::Image;
use mr_core::{ApiType, Builds, Graph, Library, MakeComponent, Options, Port, Program};

const SCREEN: [u32; 2] = [160, 100];

/// The spine's nodes and edges as the graph's shape gives them: the node its output shows
/// (shading), the one feeding it (the rays), the feeder of the rays that is itself fed by a
/// node (the walk), the one feeding that (the storage), the feeder of the rays that nothing
/// feeds (the camera).
struct Spine {
    cam: String,
    store: String,
    walk: String,
    prim: String,
    shade: String,
    /// The rays' hits as the rays end it and as the shading does.
    hits_out: String,
    hits_in: String,
    /// The camera's edge into the rays, at the rays' end.
    camera_in: String,
    /// The graph's output, at the shading's end.
    colour: String,
}

impl Spine {
    fn of(g: &Graph) -> Spine {
        let (shade, prim, walk, cam, store) = (shown(g), rays(g), walk(g), unfed(g), storage(g));
        let hits = edge_between(g, &prim.id, &shade.id);
        Spine {
            cam: cam.id.clone(),
            store: store.id.clone(),
            walk: walk.id.clone(),
            prim: prim.id.clone(),
            shade: shade.id.clone(),
            hits_out: hits.from.to_string(),
            hits_in: hits.to.to_string(),
            camera_in: edge_between(g, &cam.id, &prim.id).to.to_string(),
            colour: g.outputs[0].1.to_string(),
        }
    }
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
    let mut p = Program::compile_with(g, lib, options).map(mr_testing::fed).unwrap_or_else(|e| panic!("{e:?}"));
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

/// Another shape with the spine's answer: the world's solid cells merged into blocks, asked as
/// an open ray query through a bounding volume hierarchy over them, by the spine's primary
/// rays and shading.
#[test]
fn blocks_through_a_tree_match_reference() {
    assert_matches(&graph("blocks.graph"), "blocks.graph");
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
        if let Err(e) = Program::compile(&g, &mr_parts::library()).map(mr_testing::fed) {
            assert!(
                unopened(&e),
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
/// kernel on the device `gpu`, with every component that fits its node of the most alternatives
/// ([`most_varied`]; in either kernel): each valid one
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
    /// Components of the type of the node of the most alternatives, per graph file, summed:
    /// those tried there.
    candidates: usize,
    /// Graphs compiled to find which of them compile.
    compiled: usize,
    /// Component declarations made on the way ([`mr_core::Library::components_made`]).
    made: usize,
}

static PLACEMENTS: OnceLock<Option<Placements>> = OnceLock::new();

/// Every graph to try on the GPU: per graph file (its name), each variant of its node of the
/// most alternatives ([`most_varied`]; a component of its node type) that compiles at all (one
/// refused in both kernels for more than what cannot be reached here fails), each set of nodes
/// in the `gpu` kernel.
/// `None` where `gpu` cannot be opened.
fn gpu_placements() -> Option<(Library, &'static [(&'static str, Graph)])> {
    let p = PLACEMENTS.get_or_init(find_placements).as_ref()?;
    Some((mr_parts::library(), &p.all))
}

fn find_placements() -> Option<Placements> {
    let lib = mr_parts::library();
    if let Err(e) = Program::compile(&graph("spine-gpu.graph"), &lib).map(mr_testing::fed) {
        assert!(
            unopened(&e),
            "{e:?}"
        );
        eprintln!("SKIPPED: {e:?}");
        return None;
    }
    let made_before = lib.components_made();
    let made = lib.made();
    let (mut candidates, mut compiled) = (0, 0);
    let (mut all, mut wrong) = (vec![], vec![]);
    for name in ["spine.graph", "faces.graph"] {
        let mut base = graph(name);
        base.kernels.push(("gpu".into(), vec!["gpu".into()]));
        let n = base.nodes.len();
        let at = most_varied(&made, &base);
        let variants: Vec<Graph> = alternatives(&made, &base.nodes[at].component)
            .into_iter()
            .map(|name| {
                candidates += 1;
                let mut g = base.clone();
                g.nodes[at].component = name.to_string();
                g
            })
            .filter(|g| {
                let mut on_gpu = g.clone();
                on_gpu.nodes[at].kernel = Some("gpu".into());
                compiled += 1;
                let Err(host) = Program::compile(g, &lib).map(mr_testing::fed) else { return true };
                compiled += 1;
                let Err(gpu) = Program::compile(&on_gpu, &lib).map(mr_testing::fed) else { return true };
                // Refused in both kernels: left out where one cannot be reached here, else wrong.
                if !unopened(&host) && !unopened(&gpu) {
                    wrong.push(format!("{name} with {}: {host:?}; in the gpu kernel: {gpu:?}", g.nodes[at].component));
                }
                false
            })
            .collect();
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
    assert!(wrong.is_empty(), "variants refused in both kernels for more than a device not reached:\n{}", wrong.join("\n"));
    let made = lib.components_made() - made_before;
    Some(Placements { all, candidates, compiled, made })
}

/// The node of `g` with the most alternatives ([`alternatives`]; the first among equals), so
/// that each of them in its place tries the most.
fn most_varied(made: &mr_core::meta::Made, g: &Graph) -> usize {
    (0..g.nodes.len()).rev().max_by_key(|&i| alternatives(made, &g.nodes[i].component).len()).expect("a node")
}

/// The components that may stand in the place of component `c`, which a node of a shipped graph
/// is, and give its answer: those of its node type stating its subtype
/// ([`mr_core::meta::subtype`]; another subtype, such as a camera of another projection, gives
/// another answer by design). `c` among them.
fn alternatives(made: &mr_core::meta::Made, c: &str) -> Vec<&'static str> {
    let p = made.part(c).unwrap_or_else(|| panic!("`{c}` in the library"));
    let ty = p.ty.unwrap_or_else(|| panic!("`{c}` has a node type"));
    let form = &made.types[ty].1;
    let own = mr_core::meta::subtype(form, p.component.meta);
    made.of_type(made.types[ty].0).filter(|q| mr_core::meta::subtype(form, q.component.meta) == own).map(|q| q.name).collect()
}

/// Only components of the slot's subtype stand in its place: a planted component of the
/// camera's node type stating another projection is of its type but not among the alternatives
/// of the camera of faces.graph, and one stating the camera's own projection is.
#[test]
fn alternatives_are_of_the_slot_s_subtype() {
    let mut lib = mr_parts::library();
    let cam = graph("faces.graph").nodes.iter().find(|n| n.id == "cam").expect("a camera node").component.clone();
    let of = |meta: &'static [(&'static str, &'static str)], c: &str| -> MakeComponent {
        let base = mr_parts::library().component(c).expect("the camera");
        mr_core::component_maker(move || mr_core::Component { meta, ..base.clone() })
    };
    lib.components_mut().push(("planted_other", of(&[("is", "technique"), ("projection", "panoramic")], &cam)));
    lib.components_mut().push(("planted_same", of(&[("is", "technique"), ("projection", "pinhole")], &cam)));
    let made = lib.made();
    let ty = made.type_name(made.part(&cam).expect("listed")).expect("typed");
    assert!(made.of_type(ty).any(|p| p.name == "planted_other"), "the planted component is of the camera's type");
    let alt = alternatives(&made, &cam);
    assert!(alt.contains(&"planted_same") && alt.contains(&cam.as_str()), "{alt:?}");
    assert!(!alt.contains(&"planted_other"), "{alt:?}");
}

/// The placements are found once and only components of the type of the node of the most
/// alternatives are compiled in its place: at most two compiles each (default kernel, then
/// `gpu`), fewer than trying every component of the library in each graph file.
#[test]
fn placements_are_found_once_from_components_of_the_slots_type() {
    let _keep = mr_core::Keep::new();
    let Some(p) = PLACEMENTS.get_or_init(find_placements) else { return };
    let n = mr_parts::library().components().len();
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
    let mine: Vec<_> = all.iter().skip(chunk).step_by(PLACEMENT_CHUNKS).collect();
    // Tried at once on all cores.
    let valid_each = mr_core::check::each_at_once(&mine, |(name, g)| {
        let on_gpu: Vec<String> = g
            .nodes
            .iter()
            .filter(|n| n.kernel.is_some())
            .map(|n| format!("{} ({})", n.id, n.component))
            .collect();
        match Program::compile(g, &lib).map(mr_testing::fed) {
            Ok(_) => {
                assert_matches(g, &format!("{name} on the GPU: {on_gpu:?}"));
                true
            }
            Err(errs) => {
                for e in errs {
                    assert!(
                        (e.reason.contains("and has no `") && e.reason.ends_with("` code"))
                            || e.reason.contains("has no stored form to cross")
                            || e.reason.contains("no code to rebuild that state here"),
                        "{name} on the GPU: {on_gpu:?}: {e}"
                    );
                }
                false
            }
        }
    });
    let valid = valid_each.iter().filter(|v| **v).count();
    let lacking = valid_each.len() - valid;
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
        let valid = all.iter().filter(|(n, g)| *n == name && Program::compile(g, &lib).map(mr_testing::fed).is_ok()).count();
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
    if let Err(e) = Program::compile(&graph("spine-gpu.graph"), &lib).map(mr_testing::fed) {
        assert!(
            unopened(&e),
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
    let made = lib.made();
    let store = most_varied(&made, &spine);
    // Every split of every store, then each tried at once on all cores.
    let mut splits = vec![];
    for c in alternatives(&made, &spine.nodes[store].component) {
        let mut g = spine.clone();
        g.nodes[store].component = c.to_string();
        if Program::compile(&g, &lib).map(mr_testing::fed).is_err() {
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
            splits.push((c, g));
        }
    }
    let valid_each = mr_core::check::each_at_once(&splits, |(c, g)| {
        let what: Vec<String> = g
            .nodes
            .iter()
            .map(|n| format!("{} on {:?}", n.id, n.on))
            .collect();
        match Program::compile(g, &lib).map(mr_testing::fed) {
            Ok(_) => {
                assert_matches(g, &format!("{c} as store: {what:?}"));
                true
            }
            Err(errs) => {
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
                false
            }
        }
    });
    let valid = valid_each.iter().filter(|v| **v).count();
    let refused = valid_each.len() - valid;
    eprintln!("{valid} split placements valid and matching, {refused} refused");
    assert!(valid >= 4);
}

/// Component `make` with the code it has for API `from` as its code for `to` too.
fn alias(make: MakeComponent, from: &'static str, to: &'static str) -> MakeComponent {
    mr_core::component_maker(move || {
        let mut c = make();
        if let Some(&(_, x)) = c.code.iter().find(|(a, _)| *a == from) {
            c.code.push((to, x));
        }
        for f in &mut c.functions {
            if f.apis.contains(&from) {
                f.apis.push(to);
            }
        }
        for p in c.inputs.iter_mut().chain(&mut c.outputs) {
            alias_port(p, from, to);
        }
        c
    })
}

/// Port `p` with its code and stored form for API `from` given for `to` too; the variants of a
/// type stating parts ([`mr_core::Parts`]) alike.
fn alias_port(p: &mut Port, from: &'static str, to: &'static str) {
    if let Some(&(_, x)) = p.code.iter().find(|(a, _)| *a == from) {
        p.code.push((to, x));
    }
    if let Some(stored) = &mut p.stored
        && let Some(t) = stored.types.iter().find(|t| t.api == from)
    {
        let mut types = stored.types.to_vec();
        types.push(ApiType { api: to, ..*t });
        stored.types = Box::leak(types.into_boxed_slice());
    }
    if let Some(parts) = &mut p.parts {
        let variant = parts.variant.clone();
        parts.variant = mr_core::variant(move |held| {
            let mut p = variant(held);
            alias_port(&mut p, from, to);
            p
        });
    }
}

/// The library with its first API holding words given a second time under another name, every
/// part's code for the one being its code for the other: a device it reaches then has two
/// engines holding words. With the API's own name and that of the copy.
fn twice() -> (Library, &'static str, &'static str) {
    let mut lib = mr_parts::library();
    let (from, decl) = lib
        .apis()
        .iter()
        .find(|(_, d)| !d.facts.native)
        .map(|(n, d)| (*n, d.clone()))
        .expect("an API holding words");
    let to: &'static str = Box::leak(format!("{from}-again").into_boxed_str());
    for c in lib.components_mut().iter_mut() {
        c.1 = alias(c.1.clone(), from, to);
    }
    lib.apis_mut().push((to, decl));
    (lib, from, to)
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

/// [`find_two_engines`]'s graphs, found once for every test trying them.
static TWO_ENGINES: OnceLock<Option<Vec<Graph>>> = OnceLock::new();

/// The placements over two engines: the library with its API given twice, the name of the copy,
/// the API's own name, and every graph (store component, nodes in either engine) to try.
/// `None` where `gpu` cannot be opened.
fn two_engines() -> Option<(Library, &'static str, &'static str, &'static [Graph])> {
    let all = TWO_ENGINES.get_or_init(find_two_engines).as_ref()?;
    let (lib, from, again) = twice();
    Some((lib, again, from, all))
}

/// Every graph [`two_engines`] gives; `None` where `gpu` cannot be opened.
fn find_two_engines() -> Option<Vec<Graph>> {
    if let Err(e) = Program::compile(&graph("spine-gpu.graph"), &mr_parts::library()).map(mr_testing::fed) {
        assert!(
            unopened(&e),
            "{e:?}"
        );
        eprintln!("SKIPPED: {e:?}");
        return None;
    }
    let (lib, from, again) = twice();
    let mut spine = graph("spine.graph");
    spine.kernels.push(("gpu".into(), vec!["gpu".into()]));
    let mut all = vec![];
    let store = most_varied(&lib.made(), &spine);
    for (c, _) in lib.components() {
        let mut base = spine.clone();
        base.nodes[store].component = c.to_string();
        if Program::compile(&base, &lib).map(mr_testing::fed).is_err() {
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
    Some(all)
}

/// Whether the rays and the store sit in different engines: the rays call the walk, which calls
/// the store's open function, so it runs where the rays run.
fn across_engines(g: &Graph) -> bool {
    let s = Spine::of(g);
    let store = g.nodes.iter().find(|n| n.id == s.store).unwrap();
    let prim = g.nodes.iter().find(|n| n.id == s.prim).unwrap();
    store.api.is_some() && prim.api.is_some() && store.api != prim.api
}

fn every_placement_over_two_engines_holding_words_matches_reference(chunk: usize) {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let Some((lib, _, _, all)) = two_engines() else { return };
    let mine: Vec<&Graph> = all.iter().skip(chunk).step_by(CHUNKS).collect();
    // Tried at once on all cores: whether each is valid and has the store and rays apart.
    let tried = mr_core::check::each_at_once(&mine, |g| {
        let what: Vec<String> = g
            .nodes
            .iter()
            .map(|n| format!("{} ({}) in {:?}", n.id, n.component, n.api))
            .collect();
        match Program::compile(g, &lib).map(mr_testing::fed) {
            Ok(_) => {
                assert_matches_in(&lib, g, &format!("{what:?}"), Options::default());
                (true, across_engines(g))
            }
            Err(errs) => {
                for e in errs {
                    assert!(
                        (e.reason.contains("and has no `") && e.reason.ends_with("` code"))
                            || e.reason.contains("has no stored form"),
                        "{what:?}: {e}"
                    );
                }
                (false, false)
            }
        }
    });
    let valid = tried.iter().filter(|t| t.0).count();
    let across = tried.iter().filter(|t| t.0 && t.1).count();
    eprintln!("chunk {chunk}: {valid} placements valid and matching, {across} with the store and the rays in different engines");
}

/// Some valid placement over two engines has the store and the rays in different engines (the
/// chunks run each placement, this only compiles them).
#[test]
fn some_placement_over_two_engines_has_the_store_and_the_rays_apart() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let Some((lib, _, _, all)) = two_engines() else { return };
    let across = all.iter().filter(|g| Program::compile(g, &lib).map(mr_testing::fed).is_ok() && across_engines(g)).count();
    assert!(across >= 1);
}

/// The same with the world edited every frame after the first, the whole spine on `gpu` and the
/// rays in the other engine (so the store's open function, called by the walk they call, runs
/// there): the store's state, changed by each frame's edits, reaches them anew each frame, every frame matching the reference given the same edits. Skipped where
/// `gpu` cannot be opened.
#[test]
fn state_edited_each_frame_reaches_its_reader_in_another_engine() {
    if Program::compile(&graph("spine-all-gpu.graph"), &mr_parts::library()).map(mr_testing::fed).is_err() {
        eprintln!("SKIPPED: `gpu` cannot be opened");
        return;
    }
    let (lib, from, again) = twice();
    let mut g = graph("spine-all-gpu.graph");
    let prim = Spine::of(&g).prim;
    for n in &mut g.nodes {
        n.api = Some(if n.id == prim { again } else { from }.into());
    }
    let run = |g: &Graph, lib: &Library| {
        let mut p = Program::compile(g, lib).map(mr_testing::fed).unwrap_or_else(|e| panic!("{e:?}"));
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
    let walk = Spine::of(&spine).walk;
    for (api, _) in lib.apis() {
        let mut g = spine.clone();
        g.nodes.iter_mut().find(|n| n.id == walk).unwrap().api = Some(api.to_string());
        match Program::compile(&g, &lib).map(mr_testing::fed) {
            Ok(_) => assert_matches(&g, &format!("walk in {api}")),
            Err(e) => {
                assert_eq!(e.len(), 1, "{e:?}");
                assert_eq!(e[0].at, walk);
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
    if let Err(e) = Program::compile(&graph("spine-gpu.graph"), &lib).map(mr_testing::fed) {
        assert!(
            unopened(&e),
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
    let store = most_varied(&lib.made(), &spine);
    for (c, _) in lib.components() {
        let mut g = spine.clone();
        g.nodes[store].component = c.to_string();
        // The fused form from the first frame: no frames of the dynamic form or checks.
        let wait = Options {
            builds: Builds::Wait,
            ..Options::default()
        };
        let Ok(mut p) = Program::compile_with(&g, &lib, wait).map(mr_testing::fed) else {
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
        let mut p = match Program::compile(&g, &lib).map(mr_testing::fed) {
            Ok(p) => p,
            Err(e) if unopened(&e) => {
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
        let s = Spine::of(&g);
        let prim = g.nodes.iter().find(|n| n.id == s.prim).unwrap();
        let knob = lib.component(&prim.component).unwrap().knobs.iter().find(|k| k.name == "tmax").unwrap().clone();
        p.set_knob(&s.prim, knob.name, knob.default + 1.0).unwrap();
        frame(&mut p, SCREEN).unwrap();
        assert!(p.set_knob(&s.cam, "nope", 1.0).is_err() && p.set_knob("nobody", "x", 1.0).is_err());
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
    let s = Spine::of(&graph("spine.graph"));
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
            Program::compile_with(&g, &lib, wait).map(mr_testing::fed),
            Program::compile_with(&g, &lib, off).map(mr_testing::fed),
        ) {
            (Ok(a), Ok(b)) => (a.calls(), b.calls()),
            (Err(e), _) if unopened(&e) => {
                eprintln!("SKIPPED {what}: {e:?}");
                continue;
            }
            (a, b) => panic!("{what}: {:?} {:?}", a.err(), b.err()),
        };
        eprintln!("{what}: fused {fused:?}, unfused {unfused:?}");
        assert!(unfused.contains(&s.hits_out), "{what}");
        assert_eq!(
            !fused.contains(&s.hits_out),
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
            let mut p = Program::compile_with(&g, &lib, options).map(mr_testing::fed).unwrap();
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
                let knob = lib.component(&g.nodes.iter().find(|n| n.id == s.prim).unwrap().component).unwrap().knobs.iter().find(|k| k.name == "tmax").unwrap().clone();
                p.set_knob(&s.prim, knob.name, knob.default + 1.0).unwrap();
                p.set_knob(&s.prim, knob.name, knob.default).unwrap();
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
                vec![(s.colour.as_str(), 1, Ok(1.0))]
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
    let s = Spine::of(&graph("spine.graph"));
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
    let p = Program::compile(&graph("spine.graph"), &lib).map(mr_testing::fed).unwrap();
    assert_eq!(how(&p, &s.hits_in), EdgeHow::Fused);
    let p = Program::compile(&marked("spine.graph", &s.hits_in, false), &lib).map(mr_testing::fed).unwrap();
    assert_eq!(
        how(&p, &s.hits_in),
        EdgeHow::Stored("marked `apart`".into())
    );
    let refused = Program::compile(&marked("spine.graph", &s.camera_in, false), &lib).map(mr_testing::fed)
        .err()
        .unwrap();
    assert!(
        refused.iter().any(|e| e.reason.contains("open function")),
        "{refused:?}"
    );
    // On the CPU an open function is compiled into its caller where the build can hold both;
    // with fusion off it is called through its value.
    let p = Program::compile(&graph("spine.graph"), &lib).map(mr_testing::fed).unwrap();
    assert_eq!(how(&p, &s.camera_in), EdgeHow::CompiledIn);
    let off = Options {
        fuse: false,
        ..Options::default()
    };
    let p = Program::compile_with(&graph("spine.graph"), &lib, off).map(mr_testing::fed).unwrap();
    assert_eq!(how(&p, &s.camera_in), EdgeHow::Called(Some("fusion is off".into())));
    let p = Program::compile_with(&marked("spine.graph", &s.hits_in, true), &lib, off).map(mr_testing::fed).unwrap();
    assert_eq!(
        how(&p, &s.hits_in),
        EdgeHow::Stored("fusion is off".into())
    );
    // On the GPU the rule fuses; `apart` keeps it stored, `fuse` agrees.
    let p = match Program::compile(&graph("spine-gpu.graph"), &lib).map(mr_testing::fed) {
        Ok(p) => p,
        Err(e) if unopened(&e) => {
            return eprintln!("SKIPPED: {e:?}");
        }
        Err(e) => panic!("{e:?}"),
    };
    assert_eq!(
        (how(&p, &s.hits_in), how(&p, &s.camera_in)),
        (EdgeHow::Fused, EdgeHow::CompiledIn)
    );
    let p = Program::compile(&marked("spine-gpu.graph", &s.hits_in, true), &lib).map(mr_testing::fed).unwrap();
    assert_eq!(how(&p, &s.hits_in), EdgeHow::Fused);
    let p = Program::compile(&marked("spine-gpu.graph", &s.hits_in, false), &lib).map(mr_testing::fed).unwrap();
    assert_eq!(
        how(&p, &s.hits_in),
        EdgeHow::Stored("marked `apart`".into())
    );
    assert!(
        p.calls().contains(&s.hits_out),
        "{:?}",
        p.calls()
    );
    // Reader and writer on different back ends: `fuse` is refused with the rule's reason.
    let mut split = marked("spine-gpu.graph", &s.hits_in, true);
    split
        .nodes
        .iter_mut()
        .find(|n| n.id == s.shade)
        .unwrap()
        .kernel = None;
    let refused = Program::compile(&split, &lib).map(mr_testing::fed).err().unwrap();
    assert!(
        refused
            .iter()
            .any(|e| e.reason.contains("marked `fuse`") && e.reason.contains("same one back end")),
        "{refused:?}"
    );
}

