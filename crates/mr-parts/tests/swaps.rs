//! Every component of a node type that shipped structures hold, in the place of that type's
//! context (`holders`: the node of that type in the shipped structure of the fewest nodes, the
//! first such in the programs' and the nodes' order), or, where that structure cannot show it, of
//! the smallest other structure that can (one no structure shows is named with why, and fails only
//! where its whole type is shown nowhere), placed where that structure places the node and
//! at every placement the component's code offers (`mr_core::check::placements`): each compiles
//! and runs, or lacks only code for its place. What the structure then shows is given no score: a
//! component is held to its type's reference on its own inputs (references.rs), never in a
//! structure. A generator, feeding structures from outside, never stands in one. One structure per
//! component, not every node of every structure: a component's swaps are its own, a new structure
//! adds none unless it shows what no other does. (Every shipped structure run as a whole:
//! programs.rs.) Names no component and no node: they are found by their types and meanings,
//! but in the test of an edge left out, whose structure is its own.
use mr_core::check::Place;
use mr_core::{BuiltStructure, Component, DynNode, Io, Library, Meaning, Options, Program};
use mr_testing::holders::{Holder, holders, placed, standing, swapped};

const SIZE: [u32; 2] = [64, 40];
const FRAMES: usize = 2;

/// Where node `node` of `g` ran (`API on DEVICE`, as a score's key shows it), [`FRAMES`] frames of
/// every output of `g` run, or why it did not compile or run.
fn runs(g: &BuiltStructure, lib: &Library, node: &str) -> Result<String, Vec<Why>> {
    let p = Program::compile_with(g, lib, Options { fuse: false, ..Options::default() }).map_err(|e| e.iter().map(|e| Why { unreachable: e.unreachable, unfit: e.unfit, text: e.to_string() }).collect::<Vec<_>>())?;
    let place = p.placement().into_iter().find(|(id, _)| id == node).map_or("nowhere".into(), |(_, on)| on.join(", "));
    let mut p = mr_testing::fed(p);
    mr_parts::set_size(&mut p, SIZE).map_err(|e| vec![Why::failed(e)])?;
    for _ in 0..FRAMES {
        p.frame_stored().map_err(|f| vec![Why::failed(f.to_string())])?;
    }
    Ok(place)
}

/// Why a swap did not compile or run: the text, and whether it is only what cannot be reached
/// here ([`mr_core::Invalid::unreachable`]) or a way that does not fit
/// ([`mr_core::Invalid::unfit`]).
#[derive(Debug)]
struct Why {
    unreachable: bool,
    unfit: bool,
    text: String,
}

impl Why {
    fn failed(text: impl Into<String>) -> Why {
        Why { unreachable: false, unfit: false, text: text.into() }
    }
}

/// The texts of `e`, joined.
fn said(e: &[Why]) -> String {
    e.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join("; ")
}

/// Why a swap may not compile in its place: the way does not fit (it lacks code for its back
/// end, carries a type with no stored form across back ends, a state its component cannot
/// rebuild there), or what it needs cannot be reached here; by the refusal's flags, not its
/// words.
fn lacking(e: &Why) -> bool {
    e.unreachable || e.unfit
}

/// A refusal is classed unreachable or unfit by its flags alone: one so flagged in any words is
/// lacking, one saying "cannot be opened" or "has no `wgsl` code" without a flag is not.
#[test]
fn a_refusal_is_unreachable_or_unfit_by_its_flag_not_its_words() {
    assert!(lacking(&Why { unreachable: true, unfit: false, text: "planted: anything at all".into() }));
    assert!(lacking(&Why { unreachable: false, unfit: true, text: "planted: anything at all".into() }));
    assert!(!lacking(&Why::failed("planted: the device cannot be opened")));
    assert!(!lacking(&Why::failed("n.f: runs on `gpu` and has no `wgsl` code")));
}

/// What the swaps gave, each at each of its placements.
#[derive(Default, Debug)]
struct Tally {
    /// Swaps that ran.
    ran: usize,
    /// Swaps that lack only code for their place, or a part or device there.
    lacking: usize,
    /// Why those did not run.
    refusals: std::collections::BTreeSet<String>,
    /// What failed.
    failed: Vec<String>,
}

impl Tally {
    /// Whether something was shown: a swap ran, or failed.
    fn shows(&self) -> bool {
        self.ran + self.failed.len() > 0
    }
    /// Adds what `of` gave.
    fn add(&mut self, of: Tally) {
        self.ran += of.ran;
        self.lacking += of.lacking;
        self.refusals.extend(of.refusals);
        self.failed.extend(of.failed);
    }
}

/// The swaps of component `q` in its type's context, or where nothing of it is shown there in the
/// first of the others `held` that shows it: what they gave, and the structures tried, the last
/// the one showing it if any did.
fn component_swaps<'a>(lib: &Library, held: &[Holder<'a>], q: &mr_core::meta::Part) -> (Tally, Vec<&'a str>) {
    let (mut all, mut tried) = (Tally::default(), vec![]);
    for h in held {
        let mut t = Tally::default();
        node_swaps(lib, *h, q, &mut t);
        tried.push(h.0);
        if t.shows() {
            return (t, tried);
        }
        all.add(t);
    }
    (all, tried)
}

/// The line naming component `name`, shown in none of the structures `tried`, with why (`t`).
fn nowhere(name: &str, tried: &[&str], t: &Tally) -> String {
    let why = t.refusals.iter().map(|r| format!("\n  {r}")).collect::<String>();
    format!("{name}: shown in no shipped structure (tried: {}){why}", tried.join(", "))
}

/// Every swap of `lib`'s components of each node type `structures` hold ([`component_swaps`]),
/// where the structure places the node and at every other placement the component's code offers;
/// and the components shown nowhere, each with why ([`nowhere`]).
fn swaps(lib: &Library, structures: &[(String, BuiltStructure)]) -> (Tally, Vec<String>) {
    let _keep = mr_core::Keep::new();
    let made = lib.made();
    let (mut t, mut unshown) = (Tally::default(), vec![]);
    for (ty, held) in holders(&made, structures) {
        let mut of = Tally::default();
        for q in standing(&made, ty) {
            let (one, tried) = component_swaps(lib, &held, q);
            if !one.shows() {
                unshown.push(nowhere(q.name, &tried, &one));
            }
            of.add(one);
        }
        t.failed.extend(stranded(ty, &held.iter().map(|h| h.0).collect::<Vec<_>>(), &of));
        t.add(of);
    }
    (t, unshown)
}

/// A failure naming the type and the structures holding it when every swap of `ty` lacks code for
/// its place (`t`, the swaps tried) in all of them: its swaps are shown nowhere.
fn stranded(ty: &str, held: &[&str], t: &Tally) -> Option<String> {
    if t.lacking == 0 || t.shows() {
        return None;
    }
    let structures = held.iter().map(|g| format!("`{g}`")).collect::<Vec<_>>().join(", ");
    Some(format!("node type `{ty}`: every swap lacks code for its place in each structure holding the type ({structures}): none is shown anywhere"))
}

/// The swaps of node `at` of `g` (named `file`) by component `q` into `t`.
fn node_swaps(lib: &Library, (file, g, at): Holder, q: &mr_core::meta::Part, t: &mut Tally) {
    let mut seen = vec![];
    one(lib, (file, g, at), q, t, &mut seen);
    for place in mr_core::check::placements(lib, &q.component) {
        if !seen.contains(&place.shown) {
            one(lib, (file, &placed(g, at, &place), at), q, t, &mut seen);
        }
    }
}

/// One swap at the placement `g` gives node `at`, unless it ran there already (`seen`, the
/// placements it ran at).
fn one(lib: &Library, (file, g, at): Holder, q: &mr_core::meta::Part, t: &mut Tally, seen: &mut Vec<String>) {
    let id = &g.nodes[at].id;
    match runs(&swapped(g, at, (q.name, &q.component)), lib, id) {
        Ok(place) if seen.contains(&place) => {}
        Ok(place) => {
            seen.push(place);
            t.ran += 1;
        }
        Err(e) if e.iter().all(lacking) => {
            t.lacking += 1;
            t.refusals.insert(format!("{file}: {}", said(&e)));
        }
        Err(e) => t.failed.push(format!("{file}: node `{id}` as `{}` placed {:?} {:?}: {}", q.name, g.nodes[at].unit, g.nodes[at].api, said(&e))),
    }
}

/// Every swap into the shipped structures compiles where it has code, and runs; the components
/// shown nowhere are printed.
#[test]
fn every_component_of_a_nodes_type_stands_in_its_place() {
    let lib = mr_parts::library();
    let structures = mr_testing::shipped();
    let n = holders(&lib.made(), &structures).len();
    let (t, unshown) = swaps(&lib, &structures);
    println!("{n} node types: {} ran, {} lacking code for their place", t.ran, t.lacking);
    println!("{} components shown in no shipped structure:\n{}", unshown.len(), unshown.join("\n"));
    assert!(t.failed.is_empty(), "{:#?}", t.failed);
    assert!(t.ran > 0, "{t:?}");
}

/// A component lacking an optional input that a structure binds for another component of its type
/// stands there with that edge left out: it is the structure without it, and runs; an edge into an
/// input its type does not name is refused, naming it. The structure is this test's own: a
/// node of a planted component, a library's one with an optional input more, its type naming it.
#[test]
fn a_component_without_an_optional_input_stands_there_without_its_edge() {
    let _keep = mr_core::Keep::new();
    let mut lib = mr_parts::library();
    let plain = lib.component("primary").expect("in the library");
    let made = plain.clone();
    let more = move || {
        let mut c = made.clone();
        let view = c.inputs.iter().find(|i| i.name == "view").expect("a view").clone();
        c.inputs.push(mr_core::Port { name: "planted_view", ..view }.optional());
        c
    };
    lib.components_mut().push(("planted_more", mr_core::component_maker(more)));
    mr_testing::retyped(&mut lib, "query_hits", || mr_testing::naming("query_hits", "planted_view", "view"));
    let bound = mr_testing::built(|s| {
        let view = s.input("camera data").named("view");
        let cam = s.node("pinhole_camera").named("cam");
        cam.read("view", view);
        let store = s.node("dense_grid").named("store");
        store.read("changes", s.input("world").named("world"));
        let walk = s.node("dda").named("walk");
        walk.read("volume", store.out("volume"));
        let hits = s.node("planted_more").named("hits");
        hits.read("camera", cam.out("camera"));
        hits.read("query", walk.out("query"));
        hits.read("view", view);
        hits.read("planted_view", view);
        s.output(hits.out("hits")).named("hits");
    });
    let k = bound.edges.iter().position(|e| e.to.port == "planted_view").expect("the edge");
    // The component having the input takes the edge.
    assert_eq!(mr_core::meta::taken(&bound, &lib).0.edges, bound.edges);
    runs(&bound, &lib, "hits").unwrap_or_else(|e| panic!("{}", said(&e)));
    let at = bound.nodes.iter().position(|n| n.id == "hits").expect("the node");
    let g = swapped(&bound, at, ("primary", &plain));
    let mut without = g.clone();
    without.edges.remove(k);
    let (left, of) = mr_core::meta::taken(&g, &lib);
    assert!(left.edges == without.edges && !of.contains(&k), "{left}");
    runs(&g, &lib, "hits").unwrap_or_else(|e| panic!("{}", said(&e)));
    let mut misspelt = g.clone();
    misspelt.edges[k].to.port = "planted_port".into();
    let why = said(&runs(&misspelt, &lib, "hits").expect_err("no input of that name"));
    assert!(why.contains("no input `planted_port`"), "{why}");
}

/// A type whose context structure moved to one where all its swaps lack code, as they do in every
/// other holding it, fails, naming the type and the structures.
#[test]
fn a_type_whose_swaps_all_lack_code_in_every_structure_fails() {
    let lib = mr_parts::library();
    let made = lib.made();
    let structures = mr_testing::shipped();
    let (ty, held) = holders(&made, &structures).into_iter().next().expect("a type");
    let (file, g, at) = held[0];
    let mut small = g.clone();
    small.nodes = vec![g.nodes[at].clone()];
    small.edges.clear();
    let moved = vec![(file.to_string(), g.clone()), ("planted_small".to_string(), small)];
    let (_, now) = holders(&made, &moved).into_iter().find(|(t, _)| *t == ty).unwrap();
    let now: Vec<&str> = now.iter().map(|h| h.0).collect();
    assert_eq!(now, ["planted_small", file]);
    let lacking = Tally { lacking: 3, ..Tally::default() };
    let said = stranded(ty, &now, &lacking).expect("a failure");
    assert!(said.contains(ty) && said.contains("planted_small") && said.contains(file), "{said}");
    // Not when something ran, nor when nothing lacked.
    assert!(stranded(ty, &now, &Tally { lacking: 3, ran: 1, ..Tally::default() }).is_none());
    assert!(stranded(ty, &now, &Tally::default()).is_none());
}

/// The swaps of component `name` alone, as the whole run's test makes them, and the line said of
/// them.
fn one_component(lib: &Library, structures: &[(String, BuiltStructure)], name: &str) -> (Tally, String) {
    let _keep = mr_core::Keep::new();
    let made = lib.made();
    let q = made.part(name).unwrap_or_else(|| panic!("`{name}` is no component"));
    let ty = made.type_name(q);
    let held = holders(&made, structures).into_iter().find(|(t, _)| Some(*t) == ty).map_or(vec![], |h| h.1);
    if held.is_empty() || !standing(&made, ty.unwrap()).any(|p| p.name == name) {
        let why = if held.is_empty() { "none holds its type" } else { "a generator stands outside structures" };
        return (Tally::default(), format!("shown in no shipped structure: {why}"));
    }
    let (t, tried) = component_swaps(lib, &held, q);
    if !t.shows() {
        let said = nowhere(name, &tried, &t).replace("\n ", ";");
        return (t, said);
    }
    let (file, g, at) = held[tried.len() - 1];
    let said = format!(
        "in the place of node `{}` of {file}; {} ran, {} lacking code for their place, {} failed",
        g.nodes[at].id,
        t.ran,
        t.lacking,
        t.failed.len()
    );
    (t, said)
}

/// The swaps of the one component `MR_CHECK_COMPONENT` names (`scripts/check.py component NAME`;
/// the whole run's test above swaps every one).
#[test]
#[ignore = "run by `scripts/check.py component NAME`"]
fn one_component_stands_in_its_place() {
    let name = std::env::var("MR_CHECK_COMPONENT").expect("MR_CHECK_COMPONENT names a component");
    let (t, said) = one_component(&mr_parts::library(), &mr_testing::shipped(), &name);
    println!("one component: {said}");
    assert!(t.failed.is_empty(), "{name}: {:#?}", t.failed);
}

/// Planted: two structures holding one type, the producer of the smaller (its type's context) not
/// giving a part one technique of the type reads, another technique reading none. The first is
/// shown in the larger structure, by the whole run and alone; without the larger it is named, with
/// the part and the structure, and nothing fails.
#[test]
fn a_component_its_types_context_cannot_show_is_shown_in_another_structure() {
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let made = lib.made();
    // A technique of a shipped structure reading a part of an input only with a feature, so running
    // without it, and the node giving it: (structure, reader, its input, the part, giver, its
    // output).
    let (g, at, input, part, from, output) = mr_testing::shipped()
        .into_iter()
        .find_map(|(_, g)| {
            let found = g.edges.iter().find_map(|e| {
                let node = |id: &str| g.nodes.iter().position(|n| n.id == id);
                let (at, from) = (node(&e.to.node)?, node(&e.from.node)?);
                let reader = made.part(&g.nodes[at].component).filter(|p| p.meaning == Some(Meaning::Compared))?;
                let input = reader.component.inputs.iter().position(|p| p.name == e.to.port)?;
                let giver = made.part(&g.nodes[from].component)?;
                let output = giver.component.outputs.iter().position(|p| p.name == e.from.port)?;
                // One the giver makes itself, not one it carries on from an input.
                let gives = &giver.component.outputs[output].gives;
                let part = reader.component.inputs[input].reads.iter().find(|(p, with)| with.is_some() && gives.contains(p))?.0;
                Some((at, input, part, from, output))
            })?;
            Some((g, found.0, found.1, found.2, found.3, found.4))
        })
        .expect("a technique reading a part with a feature");
    let (reader, giver) = (g.nodes[at].component.clone(), g.nodes[from].component.clone());
    let mut wants = lib.component(&reader).unwrap();
    wants.inputs[input] = wants.inputs[input].clone().reads(part);
    let mut bare = lib.component(&giver).unwrap();
    bare.outputs[output].gives.retain(|p| *p != part);
    let mut planted = lib.clone();
    planted.components_mut().push(("planted_wants", mr_core::component_maker(move || wants.clone())));
    planted.components_mut().push(("planted_bare", mr_core::component_maker(move || bare.clone())));
    let mut small = g.clone();
    small.nodes[from].component = "planted_bare".into();
    // One node more, read by nothing.
    let mut large = g.clone();
    large.nodes.push(mr_core::structure::NodeSpec { id: "planted_more".into(), ..g.nodes[at].clone() });
    for e in g.edges.iter().filter(|e| e.to.node == g.nodes[at].id) {
        let mut e = e.clone();
        e.to.node = "planted_more".into();
        large.edges.push(e);
    }
    let structures = [("large".to_string(), large), ("small".to_string(), small)];
    let made = planted.made();
    let ty = made.type_name(made.part(&reader).unwrap()).unwrap();
    let (_, held) = holders(&made, &structures).into_iter().find(|(t, _)| *t == ty).unwrap();
    assert_eq!(held.iter().map(|h| h.0).collect::<Vec<_>>(), ["small", "large"]);
    // The other technique is shown in the context, this one is not, only lacking there.
    let (t, tried) = component_swaps(&planted, &held[..1], made.part(&reader).unwrap());
    assert!(t.ran > 0 && tried == ["small"], "{t:#?}");
    let q = made.part("planted_wants").unwrap();
    let (t, tried) = component_swaps(&planted, &held[..1], q);
    assert!(!t.shows() && t.lacking > 0 && tried == ["small"], "{t:?}");
    let (t, tried) = component_swaps(&planted, &held, q);
    assert!(t.ran > 0 && t.failed.is_empty() && tried == ["small", "large"], "{t:?}");
    let (t, said) = one_component(&planted, &structures, "planted_wants");
    assert!(t.ran > 0 && said.contains("of large;"), "{said}");
    // Without the larger structure: named with why, nothing failed.
    let (t, said) = one_component(&planted, &structures[1..], "planted_wants");
    println!("{said}");
    assert!(t.failed.is_empty() && said.starts_with("planted_wants: shown in no shipped structure (tried: small)") && said.contains(part), "{said}");
}

/// A node failing at every call.
struct Failing;

impl DynNode for Failing {
    fn call(&mut self, _: usize, _: &mut Io) {
        panic!("planted: it fails");
    }
}

/// Planted: a technique failing where it runs, with no code but its own node's, its node placed
/// on a device it has no code for: the structure's own placement only lacks code, yet the swaps
/// try the placement it offers and find it.
#[test]
fn a_technique_that_fails_is_found_at_a_placement_its_structure_does_not_give() {
    let lib = mr_parts::library();
    let made = lib.made();
    // A technique with code for the host and for a device: its structure, node, and that placement.
    let on_both = |g: &BuiltStructure, at: usize| {
        let p = made.part(&g.nodes[at].component).filter(|p| p.meaning == Some(Meaning::Compared) && !p.component.inputs.is_empty())?;
        let (device, host): (Vec<Place>, Vec<Place>) = mr_core::check::placements(&lib, &p.component).into_iter().partition(|p| p.unit.is_some());
        device.into_iter().next().filter(|_| !host.is_empty())
    };
    let (file, g, at) = mr_testing::shipped()
        .into_iter()
        .find_map(|(f, g)| (0..g.nodes.len()).find_map(|at| Some((f.clone(), placed(&g, at, &on_both(&g, at)?), at))))
        .expect("a technique with code for both");
    let name = g.nodes[at].component.clone();
    let mut planted = lib.clone();
    let c = lib.component(&name).unwrap();
    let failing = move || Component { new: mr_core::node_maker(|_| Box::new(Failing)), code: vec![], ..c.clone() };
    planted.components_mut().iter_mut().find(|(n, _)| *n == name).unwrap().1 = mr_core::component_maker(failing);
    let made = planted.made();
    let _keep = mr_core::Keep::new();
    let (t, _) = component_swaps(&planted, &[(&file, &g, at)], made.part(&name).unwrap());
    assert!(t.lacking > 0 && t.ran == 0, "its own placement lacks code: {t:?}");
    assert!(t.failed.iter().any(|f| f.contains(&format!("as `{name}`"))), "{t:?}");
}
