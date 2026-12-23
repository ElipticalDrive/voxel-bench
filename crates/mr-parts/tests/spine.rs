//! The spine (camera and world, one voxel storage, a walk, primary rays, shading) against its
//! reference graph (the brute-force reference walk), judged by the image: a smoke run of the
//! graph as given, then the compiler's work on it (placements on devices, nodes split across
//! devices, APIs chosen, one-unit units, live knobs, fusion), each variant matching the
//! reference. Components themselves are checked against their types' references by the
//! component checks (`tests/references.rs`).
use mr_testing::{unfed, edge_between, frame, graph, rays, shown, storage, unopened, walk};
use std::sync::OnceLock;

use mr_parts::image::Image;
use mr_core::{ApiType, Builds, Graph, Library, MakeComponent, Options, Port, Program, UnitSpec};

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
        .zip(views(&graph("spine-reference")))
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

/// Whether `g` compiles in `lib`; where it does not for want of a device only, `false`, said
/// as skipped.
fn opens(g: &Graph, lib: &Library) -> bool {
    let Err(e) = Program::compile(g, lib).map(mr_testing::fed) else { return true };
    assert!(unopened(&e), "{e:?}");
    eprintln!("SKIPPED: {e:?}");
    false
}

/// The spine, every node in a unit `gpu` of the device `gpu`.
fn all_on_the_gpu() -> Graph {
    let mut g = graph("spine");
    mr_testing::on_gpu(&mut g, |_| true);
    g
}

/// A smoke run: the graph as given, its default view.
#[test]
fn spine_matches_reference() {
    let (images, reference) = (frames(&graph("spine")), frames(&graph("spine-reference")));
    for (f, (a, b)) in images.iter().zip(&reference).enumerate() {
        assert_eq!(a.matching(b), 1.0, "spine, frame {f}");
    }
}

/// Another shape with the spine's answer: the world's solid cells merged into blocks, asked as
/// an open ray query through a bounding volume hierarchy over them, by the spine's primary
/// rays and shading.
#[test]
fn blocks_through_a_tree_match_reference() {
    assert_matches(&graph("blocks.rs"), "blocks.rs");
}

/// Another shape with the spine's answer: the world's faces scattered into the screen, the
/// nearest winning per pixel, fused (as the rules decide) and with fusion off.
#[test]
fn scattered_faces_match_reference() {
    let g = graph("faces.rs");
    assert_matches(&g, "faces.rs");
    assert_matches_with(
        &g,
        "faces unfused",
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
    for name in ["faces-gpu", "faces-hardware"] {
        let g = graph(name);
        if !opens(&g, &mr_parts::library()) {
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
/// The pieces placements are made of are tested, not every placement: a placement is right where
/// each of its nodes is right on its device and each edge crossing between devices is right.
/// Each component on each device its code offers is held to its type's reference by the
/// component checks (`tests/references.rs`, at every placement; `tests/swaps.rs`, in the place
/// of its type in the shipped graphs at every placement its code offers); here each edge type
/// crossing between devices (or engines) is tried once each way ([`crossings`]), and of the
/// rest a fixed number is drawn per run ([`DRAWN`], from [`seed`]), so the work grows with the
/// edge types and never with the product of nodes, components and places.
const DRAWN: usize = 12;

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
/// of the camera of faces, and one stating the camera's own projection is.
#[test]
fn alternatives_are_of_the_slot_s_subtype() {
    let mut lib = mr_parts::library();
    let cam = graph("faces.rs").nodes.iter().find(|n| n.id == "cam").expect("a camera node").component.clone();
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

/// A small deterministic generator (splitmix64), drawing placements.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    /// A number below `n` (0 when `n` is 0).
    fn below(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { (self.next() % n as u64) as usize }
    }
    fn heads(&mut self) -> bool {
        self.next() & 1 == 1
    }
}

/// The seed of this run's drawn placements: `MR_PLACEMENTS_SEED` where set (a failure's message
/// says its seed, so it replays), else one from the clock, so each run draws others; printed.
fn seed() -> u64 {
    static SEED: OnceLock<u64> = OnceLock::new();
    *SEED.get_or_init(|| {
        let s = match std::env::var("MR_PLACEMENTS_SEED") {
            Ok(s) => s.parse().expect("MR_PLACEMENTS_SEED: a number"),
            Err(_) => std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos() as u64,
        };
        eprintln!("placements drawn from seed {s} (MR_PLACEMENTS_SEED={s} draws them again)");
        s
    })
}

/// The index of node `id` in `g`; `None` for a graph input.
fn index(g: &Graph, id: &str) -> Option<usize> {
    g.nodes.iter().position(|n| n.id == id)
}

/// Per node of `g`, whether it is node `of` or feeds it, through any edges.
fn upstream(g: &Graph, of: usize) -> Vec<bool> {
    let mut side: Vec<bool> = (0..g.nodes.len()).map(|i| i == of).collect();
    loop {
        let mut grew = false;
        for e in &g.edges {
            if let (Some(f), Some(t)) = (index(g, &e.from.node), index(g, &e.to.node))
                && side[t]
                && !side[f]
            {
                side[f] = true;
                grew = true;
            }
        }
        if !grew {
            return side;
        }
    }
}

/// One edge per type of value crossing between nodes of `graphs` whose both ends `ends` admits
/// (the first such edge of its type, in the graphs' order; edges from graph inputs and those
/// closing a cycle passed over): the graph's name, the type, the graph and, per node, whether it
/// lies on the edge's output side (its output's node and every node feeding that). Placing that
/// side in one place and the rest in another crosses the edge.
fn crossings<'a>(
    lib: &Library,
    graphs: &'a [(&'static str, Graph)],
    ends: impl Fn(&Graph, usize) -> bool,
) -> Vec<(&'static str, &'static str, &'a Graph, Vec<bool>)> {
    let mut seen = std::collections::BTreeSet::new();
    let mut all = vec![];
    for (name, g) in graphs {
        for e in &g.edges {
            let (Some(f), Some(t)) = (index(g, &e.from.node), index(g, &e.to.node)) else { continue };
            if !ends(g, f) || !ends(g, t) {
                continue;
            }
            let c = lib.component(&g.nodes[f].component).expect("a component of the library");
            let ty = c
                .outputs
                .iter()
                .find(|p| p.name == e.from.port)
                .unwrap_or_else(|| panic!("{name}: `{}` has an output `{}`", g.nodes[f].component, e.from.port))
                .ty_name;
            let side = upstream(g, f);
            if side[t] || !seen.insert(ty) {
                continue;
            }
            all.push((*name, ty, g, side));
        }
    }
    all
}

/// Each graph of `tried` (what it is, the graph) compiled with `lib` and, where valid, matched
/// with the reference, at once on all cores; an invalid one may only be refused for reasons
/// `allowed` admits, or for a device not reached here. Whether each was valid.
fn valid_matching(lib: &Library, tried: &[(String, Graph)], allowed: fn(&str) -> bool) -> Vec<bool> {
    mr_core::check::each_at_once(tried, |(what, g)| match Program::compile(g, lib).map(mr_testing::fed) {
        Ok(_) => {
            assert_matches_in(lib, g, what, Options::default());
            true
        }
        Err(errs) => {
            if !unopened(&errs) {
                for e in errs {
                    assert!(allowed(&e.reason), "{what}: {e}");
                }
            }
            false
        }
    })
}

/// Refused for want of code for a back end, a stored form to cross, or code to rebuild state.
fn lacking(reason: &str) -> bool {
    (reason.contains("and has no `") && reason.ends_with("` code"))
        || reason.contains("has no stored form to cross")
        || reason.contains("no code to rebuild that state here")
}

/// Each node of `g`, its component and where it is: unit, devices and API.
fn placed(g: &Graph) -> String {
    let at: Vec<String> = g
        .nodes
        .iter()
        .map(|n| format!("{} ({}) in {:?} on {:?} at {:?}", n.id, n.component, n.unit, n.on, n.api))
        .collect();
    format!("{at:?}")
}

/// The spine and the faces graph with a unit `gpu` on the device `gpu`; `None` (said as
/// skipped) where that device cannot be opened.
fn with_gpu_unit() -> Option<Vec<(&'static str, Graph)>> {
    if !opens(&graph("spine-gpu"), &mr_parts::library()) {
        return None;
    }
    Some(
        ["spine", "faces.rs"]
            .into_iter()
            .map(|name| {
                let mut g = graph(name);
                g.topology.units.push(UnitSpec::on("gpu", &["gpu"]));
                (name, g)
            })
            .collect(),
    )
}

/// Each edge type crossing between nodes of the spine and the faces graph crosses between the
/// default unit and the unit on `gpu`, each way, once: its output side in one, the rest in the
/// other ([`crossings`]). Each valid placement matches the reference; an invalid one may only
/// lack code or a stored form ([`lacking`]); at least two are valid. Skipped where `gpu` cannot
/// be opened.
#[test]
fn each_edge_type_crossing_between_devices_matches_reference() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let Some(graphs) = with_gpu_unit() else { return };
    let lib = mr_parts::library();
    let mut tried = vec![];
    for (name, ty, g, side) in crossings(&lib, &graphs, |_, _| true) {
        for gpu_side in [true, false] {
            let mut g = g.clone();
            for (n, &s) in g.nodes.iter_mut().zip(&side) {
                n.unit = (s == gpu_side).then(|| "gpu".into());
            }
            let way = if gpu_side { "from the gpu" } else { "to the gpu" };
            tried.push((format!("{name}, `{ty}` crossing {way}: {}", placed(&g)), g));
        }
    }
    let valid = valid_matching(&lib, &tried, lacking).iter().filter(|v| **v).count();
    eprintln!("{} crossings tried, {valid} valid and matching", tried.len());
    assert!(valid >= 2, "{valid} of {} crossings valid", tried.len());
}

/// [`DRAWN`] placements of each of the spine and the faces graph drawn from [`seed`]: its node of
/// the most alternatives ([`most_varied`]) given one of them, each node in the default unit or
/// the unit on `gpu`. Each valid one matches the reference; an invalid one may only lack code or a
/// stored form. Skipped where `gpu` cannot be opened.
#[test]
fn drawn_placements_match_reference() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let Some(graphs) = with_gpu_unit() else { return };
    let lib = mr_parts::library();
    let made = lib.made();
    let s = seed();
    let mut rng = Rng(s);
    let mut tried = vec![];
    for (name, base) in &graphs {
        for k in 0..DRAWN {
            let mut g = base.clone();
            let at = most_varied(&made, &g);
            let alt = alternatives(&made, &g.nodes[at].component);
            g.nodes[at].component = alt[rng.below(alt.len())].to_string();
            for n in &mut g.nodes {
                n.unit = rng.heads().then(|| "gpu".into());
            }
            tried.push((format!("{name}, draw {k} of seed {s}: {}", placed(&g)), g));
        }
    }
    let valid = valid_matching(&lib, &tried, lacking).iter().filter(|v| **v).count();
    eprintln!("{} placements drawn from seed {s}, {valid} valid and matching", tried.len());
}

/// Nodes split across both devices of a unit of two (each device running a share of the rows),
/// every other node on one of them: each node split alone, the rest on either device, once; and
/// [`DRAWN`] more drawn from [`seed`] (the storage of its own subtype, each node split or on
/// either device). Each valid graph matches the reference; an invalid one may only be split
/// where its work is not per pixel, lack code or a stored form, or ask for what is not run yet;
/// at least four are valid. Skipped where `gpu` cannot be opened.
#[test]
fn nodes_split_across_devices_match_reference() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    if !opens(&graph("spine-gpu"), &lib) {
        return;
    }
    let mut spine = graph("spine");
    spine.topology.units.push(UnitSpec::on("both", &["cpu", "gpu"]));
    let n = spine.nodes.len();
    let made = lib.made();
    let store = most_varied(&made, &spine);
    let stores = alternatives(&made, &spine.nodes[store].component);
    let split = |base: &Graph, split: &[bool], rest: &[&str]| {
        let mut g = base.clone();
        for (i, node) in g.nodes.iter_mut().enumerate() {
            node.unit = Some("both".into());
            node.on = if split[i] { vec!["cpu".into(), "gpu".into()] } else { vec![rest[i].into()] };
        }
        let at: Vec<String> = g.nodes.iter().map(|n| format!("{} ({}) on {:?}", n.id, n.component, n.on)).collect();
        (at, g)
    };
    let mut tried = vec![];
    for i in 0..n {
        for rest in ["cpu", "gpu"] {
            let (at, g) = split(&spine, &(0..n).map(|j| j == i).collect::<Vec<_>>(), &[rest; 32][..n]);
            tried.push((format!("one split: {at:?}"), g));
        }
    }
    let s = seed();
    let mut rng = Rng(s);
    for k in 0..DRAWN {
        let mut base = spine.clone();
        base.nodes[store].component = stores[rng.below(stores.len())].to_string();
        let on: Vec<bool> = (0..n).map(|_| rng.heads()).collect();
        let rest: Vec<&str> = (0..n).map(|_| if rng.heads() { "gpu" } else { "cpu" }).collect();
        let (at, g) = split(&base, &on, &rest);
        tried.push((format!("draw {k} of seed {s}: {at:?}"), g));
    }
    let valid_each = valid_matching(&lib, &tried, |r| r.starts_with("is split across devices, and") || unstored(r) || lacking(r));
    let valid = valid_each.iter().filter(|v| **v).count();
    eprintln!("{} split placements tried, {valid} valid and matching", tried.len());
    assert!(valid >= 4, "{valid} of {} split placements valid", tried.len());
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

/// Per node of `g`, whether all its functions have code for API `from`: those placed in either
/// engine of the unit on `gpu`.
fn held_in(lib: &Library, from: &str, g: &Graph) -> Vec<bool> {
    g.nodes
        .iter()
        .map(|n| lib.component(&n.component).unwrap().functions.iter().all(|f| f.apis.contains(&from)))
        .collect()
}

/// `g` with each node `held` admits in the unit on `gpu`, at the API `api` gives it.
fn in_engines(g: &Graph, held: &[bool], mut api: impl FnMut(usize) -> &'static str) -> Graph {
    let mut g = g.clone();
    for (i, node) in g.nodes.iter_mut().enumerate() {
        if held[i] {
            node.unit = Some("gpu".into());
            node.api = Some(api(i).into());
        }
    }
    g
}

/// The spine in a unit on `gpu`, with the library holding its API twice ([`twice`]: two engines
/// on that device; the library, the API's name and the copy's). `None` where `gpu` cannot be
/// opened.
fn two_engines() -> Option<(Graph, Library, &'static str, &'static str)> {
    if !opens(&graph("spine-gpu"), &mr_parts::library()) {
        return None;
    }
    let (lib, from, again) = twice();
    let mut spine = graph("spine");
    spine.topology.units.push(UnitSpec::on("gpu", &["gpu"]));
    Some((spine, lib, from, again))
}

/// Whether the rays and the store sit in different engines: the rays call the walk, which calls
/// the store's open function, so it runs where the rays run.
fn across_engines(g: &Graph) -> bool {
    let s = Spine::of(g);
    let store = g.nodes.iter().find(|n| n.id == s.store).unwrap();
    let prim = g.nodes.iter().find(|n| n.id == s.prim).unwrap();
    store.api.is_some() && prim.api.is_some() && store.api != prim.api
}

/// Refused for want of code for a back end or a stored form.
fn unstored(reason: &str) -> bool {
    (reason.contains("and has no `") && reason.ends_with("` code")) || reason.contains("has no stored form")
}

/// The spine in a unit on `gpu` with its API holding words given twice (two engines on that
/// device), every node having code for it in the unit, the others in the default unit: each edge
/// type crossing between such nodes crosses between the engines, each way, once (its output side
/// in one, the rest in the other; [`crossings`]). Each valid placement matches the reference, an
/// open function called in one engine reading its node's state written in the other (copied
/// across through the host whenever it changed) among them: some valid one has the store and the
/// rays apart. An invalid one may only lack code or a stored form. Skipped where `gpu` cannot be
/// opened.
#[test]
fn each_edge_type_crossing_between_engines_matches_reference() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let Some((spine, lib, from, again)) = two_engines() else { return };
    let held = held_in(&lib, from, &spine);
    let graphs = [("spine", spine)];
    let mut tried = vec![];
    for (_, ty, g, side) in crossings(&lib, &graphs, |_, i| held[i]) {
        for (a, b) in [(from, again), (again, from)] {
            let g = in_engines(g, &held, |i| if side[i] { a } else { b });
            tried.push((format!("`{ty}` crossing from {a} to {b}: {}", placed(&g)), g));
        }
    }
    let valid_each = valid_matching(&lib, &tried, unstored);
    let valid = valid_each.iter().filter(|v| **v).count();
    let across = tried.iter().zip(&valid_each).filter(|((_, g), v)| **v && across_engines(g)).count();
    eprintln!("{} crossings tried, {valid} valid and matching, {across} with the store and the rays apart", tried.len());
    assert!(across >= 1, "no valid crossing has the store and the rays in different engines");
}

/// [`DRAWN`] placements of the same drawn from [`seed`]: the storage of its own subtype, each
/// node having code for the API in either engine. Each valid one matches the reference; an
/// invalid one may only lack code or a stored form. Skipped where `gpu` cannot be opened.
#[test]
fn drawn_placements_over_two_engines_match_reference() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let Some((spine, lib, from, again)) = two_engines() else { return };
    let made = lib.made();
    let store = most_varied(&made, &spine);
    let stores = alternatives(&made, &spine.nodes[store].component);
    let s = seed();
    let mut rng = Rng(s);
    let mut tried = vec![];
    for k in 0..DRAWN {
        let mut base = spine.clone();
        base.nodes[store].component = stores[rng.below(stores.len())].to_string();
        let held = held_in(&lib, from, &base);
        let g = in_engines(&base, &held, |_| if rng.heads() { again } else { from });
        tried.push((format!("draw {k} of seed {s}: {}", placed(&g)), g));
    }
    let valid_each = valid_matching(&lib, &tried, unstored);
    let valid = valid_each.iter().filter(|v| **v).count();
    eprintln!("{} placements over two engines drawn from seed {s}, {valid} valid and matching", tried.len());
}

/// The same with the world edited every frame after the first, the whole spine on `gpu` and the
/// rays in the other engine (so the store's open function, called by the walk they call, runs
/// there): the store's state, changed by each frame's edits, reaches them anew each frame, every frame matching the reference given the same edits. Skipped where
/// `gpu` cannot be opened.
#[test]
fn state_edited_each_frame_reaches_its_reader_in_another_engine() {
    if Program::compile(&graph("spine-all-gpu"), &mr_parts::library()).map(mr_testing::fed).is_err() {
        eprintln!("SKIPPED: `gpu` cannot be opened");
        return;
    }
    let (lib, from, again) = twice();
    let mut g = graph("spine-all-gpu");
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
    let reference = run(&graph("spine-reference"), &mr_parts::library());
    assert!(reference[1].matching(&reference[3]) < 0.99, "the edits left the image as it was");
    for (f, (a, b)) in run(&g, &lib).iter().zip(&reference).enumerate() {
        assert_eq!(a.matching(b), 1.0, "frame {f}");
    }
}

/// A node may choose its API; one no device of its unit supports is refused for that alone.
/// Every API the library has is tried on the walk, in the default unit.
#[test]
fn a_node_chooses_its_api_and_is_refused_only_for_want_of_a_device() {
    let lib = mr_parts::library();
    let spine = graph("spine");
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
                        .starts_with(&format!("no device of its unit supports API `{api}`")),
                    "{e:?}"
                );
            }
        }
    }
}

/// The whole spine in a unit on `gpu`, with every storage that fits: its calls run as one
/// unit driven from the device, so a frame where nothing outgrows its room waits for the device
/// at most once, checking the unit's end and reading the image back together (growing costs
/// waits of its own; a frame in which nothing changed runs nothing and waits none); the images
/// match the reference. Skipped where `gpu` cannot be opened.
#[test]
fn a_unit_on_one_device_drives_itself() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    if !opens(&graph("spine-gpu"), &lib) {
        return;
    }
    let spine = all_on_the_gpu();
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
        assert_matches(&g, &format!("store {c}, all in one unit on the GPU"));
    }
    assert!(tried >= 2, "{tried} storages fit");
}

#[test]
fn knobs_change_live() {
    let lib = mr_parts::library();
    let low = [("x", 30.0), ("y", 2.5), ("z", -6.0), ("ty", 6.0)];
    let reference = &frames(&views(&graph("spine-reference"))[1])[1];
    let all_gpu = all_on_the_gpu();
    for (what, g) in [
        ("spine", graph("spine")),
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
    let s = Spine::of(&graph("spine"));
    let all_gpu = all_on_the_gpu();
    // Per graph: whether prim.hits fuses, and how many functions the fused form does not run
    // (on the CPU the camera's, the store's and the walk's open functions are compiled into the
    // rays too).
    let cases = [
        ("spine", graph("spine"), true, 4),
        ("spine-gpu", graph("spine-gpu"), true, 1),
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
        let low = &views(&graph("spine-reference"))[1];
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
        for (view, reference) in views(&g).iter().zip(views(&graph("spine-reference"))) {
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
    let s = Spine::of(&graph("spine"));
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
    let p = Program::compile(&graph("spine"), &lib).map(mr_testing::fed).unwrap();
    assert_eq!(how(&p, &s.hits_in), EdgeHow::Fused);
    let p = Program::compile(&marked("spine", &s.hits_in, false), &lib).map(mr_testing::fed).unwrap();
    assert_eq!(
        how(&p, &s.hits_in),
        EdgeHow::Stored("marked `apart`".into())
    );
    let refused = Program::compile(&marked("spine", &s.camera_in, false), &lib).map(mr_testing::fed)
        .err()
        .unwrap();
    assert!(
        refused.iter().any(|e| e.reason.contains("open function")),
        "{refused:?}"
    );
    // On the CPU an open function is compiled into its caller where the build can hold both;
    // with fusion off it is called through its value.
    let p = Program::compile(&graph("spine"), &lib).map(mr_testing::fed).unwrap();
    assert_eq!(how(&p, &s.camera_in), EdgeHow::CompiledIn);
    let off = Options {
        fuse: false,
        ..Options::default()
    };
    let p = Program::compile_with(&graph("spine"), &lib, off).map(mr_testing::fed).unwrap();
    assert_eq!(how(&p, &s.camera_in), EdgeHow::Called(Some("fusion is off".into())));
    let p = Program::compile_with(&marked("spine", &s.hits_in, true), &lib, off).map(mr_testing::fed).unwrap();
    assert_eq!(
        how(&p, &s.hits_in),
        EdgeHow::Stored("fusion is off".into())
    );
    // On the GPU the rule fuses; `apart` keeps it stored, `fuse` agrees.
    let p = match Program::compile(&graph("spine-gpu"), &lib).map(mr_testing::fed) {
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
    let p = Program::compile(&marked("spine-gpu", &s.hits_in, true), &lib).map(mr_testing::fed).unwrap();
    assert_eq!(how(&p, &s.hits_in), EdgeHow::Fused);
    let p = Program::compile(&marked("spine-gpu", &s.hits_in, false), &lib).map(mr_testing::fed).unwrap();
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
    let mut split = marked("spine-gpu", &s.hits_in, true);
    split
        .nodes
        .iter_mut()
        .find(|n| n.id == s.shade)
        .unwrap()
        .unit = None;
    let refused = Program::compile(&split, &lib).map(mr_testing::fed).err().unwrap();
    assert!(
        refused
            .iter()
            .any(|e| e.reason.contains("marked `fuse`") && e.reason.contains("same one back end")),
        "{refused:?}"
    );
}

