//! Every component of a node type that shipped graphs hold, in the place of that type's one
//! context (`contexts`: the node of that type in the shipped graph of the fewest nodes, the
//! first such in the programs' and the nodes' order), placed where that graph places the node and
//! at every placement the component's code offers (`mr_core::check::placements`): each compiles
//! (or lacks only code for its place), runs, and a technique is compared with the same graph
//! where its type's reference stands, set as its policy for the API it runs in says
//! (`mr_core::check::policy`); where every node score recorded of it against that reference at
//! the placement it ran at is exact (`records/node-scores/`), the graph's outputs must be equal.
//! A reference, probe or a technique of a source (whose reference checks a contract) only
//! compiles and runs; a generator, feeding graphs from outside, never stands in one. One context per type, not every node of every graph: a component's
//! swaps are its own, a new graph adds none unless it holds a type no other does. (A technique
//! against its reference on sampled inputs at every placement: references.rs; every shipped
//! graph run as a whole: pipeline.rs.) Names no component and no node: they are found by their
//! types and meanings.
use std::path::{Path, PathBuf};

use mr_core::check::{Compared, Place};
use mr_core::guard::Records;
use mr_core::meta::Made;
use mr_core::{Component, DynNode, Graph, Io, Library, Meaning, Options, Program, UnitSpec};

const SIZE: [u32; 2] = [64, 40];
const FRAMES: usize = 2;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The port of `to` standing where `from`'s port `port` stood: of the same type and the same
/// rank among `from`'s ports of that type.
fn port_of(from: &Component, to: &Component, port: &str) -> Option<String> {
    let at = |ports: &[mr_core::Port]| ports.iter().position(|p| p.name == port).map(|i| (ports[i].ty, ports[..i].iter().filter(|p| p.ty == ports[i].ty).count()));
    let find = |ports: &[mr_core::Port], (ty, rank): (std::any::TypeId, usize)| ports.iter().filter(|p| p.ty == ty).nth(rank).map(|p| p.name.to_string());
    match (at(&from.inputs), at(&from.outputs)) {
        (Some(i), _) => find(&to.inputs, i),
        (_, Some(o)) => find(&to.outputs, o),
        _ => None,
    }
}

/// `g` with component `name` (`c`) at node `at` instead of what stands there (`was`), knobs set
/// to `knobs` (those it declares of the node's own when `None`), its ports renamed. A reference
/// standing in a technique's place gets the node's knobs it declares, then its policy's setting.
fn swapped(g: &Graph, at: usize, was: &Component, (name, c): (&str, &Component), knobs: Option<Vec<(String, f64)>>) -> Graph {
    let mut g = g.clone();
    let id = g.nodes[at].id.clone();
    let node = &mut g.nodes[at];
    node.component = name.to_string();
    node.knobs = knobs.unwrap_or_else(|| node.knobs.iter().filter(|(k, _)| c.knobs.iter().any(|d| d.name == k)).cloned().collect());
    let rename = |end: &mut mr_core::graph::End| {
        if end.node == id {
            end.port = port_of(was, c, &end.port).unwrap_or_else(|| panic!("`{name}` has a port where `{}` stood", end.port));
        }
    };
    for e in &mut g.edges {
        rename(&mut e.from);
        rename(&mut e.to);
    }
    for (_, end) in &mut g.outputs {
        rename(end);
    }
    g
}

/// `g` with node `at` placed at `place`: in a unit of `g` on its device (one added where `g`
/// has none), in the default unit where it is the host's.
fn placed(g: &Graph, at: usize, place: &Place) -> Graph {
    let mut g = g.clone();
    let unit = place.unit.as_ref().map(|(name, device)| match g.topology.units.iter().find(|u| u.devices == std::slice::from_ref(device)) {
        Some(u) => u.name.clone(),
        None => {
            g.topology.units.push(UnitSpec::on(name, &[device]));
            name.clone()
        }
    });
    let node = &mut g.nodes[at];
    (node.unit, node.api, node.on) = (unit, Some(place.api.to_string()), vec![]);
    g
}

/// `g` with node `at` placed where the compiler puts it.
fn unplaced(g: &Graph, at: usize) -> Graph {
    let mut g = g.clone();
    let node = &mut g.nodes[at];
    (node.unit, node.api, node.on) = (None, None, vec![]);
    g
}

/// One frame's outputs: name, words, stored form.
type Frame = Vec<(String, std::sync::Arc<[u32]>, mr_core::Stored)>;

/// Where node `node` of `g` ran (`API on DEVICE`, as a score's key shows it) and [`FRAMES`]
/// frames of every output of `g`, or why it did not compile or run.
fn frames(g: &Graph, lib: &Library, node: &str) -> Result<(String, Vec<Frame>), Vec<Why>> {
    let p = Program::compile_with(g, lib, Options { fuse: false, ..Options::default() }).map_err(|e| e.iter().map(|e| Why { unreachable: e.unreachable, unfit: e.unfit, text: e.to_string() }).collect::<Vec<_>>())?;
    let place = p.placement().into_iter().find(|(id, _)| id == node).map_or("nowhere".into(), |(_, on)| on.join(", "));
    let mut p = mr_testing::fed(p);
    mr_parts::set_size(&mut p, SIZE).map_err(|e| vec![Why::failed(e)])?;
    Ok((place, (0..FRAMES).map(|_| p.frame_stored().map_err(|f| vec![Why::failed(f.to_string())])).collect::<Result<_, _>>()?))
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

/// Whether every node score recorded of `name` against `reference` at placement `place`
/// (`API on DEVICE`) is exact.
fn exact(records: &Records, name: &str, reference: &str, place: &str) -> bool {
    let key = format!("{name} vs {reference} ({place}");
    let mut of = records.scores.iter().filter(|(k, _)| k.strip_prefix(&key).is_some_and(|r| r.starts_with([';', ')']))).peekable();
    of.peek().is_some() && of.all(|(_, outputs)| outputs.iter().all(|o| o.equal == o.total))
}

/// What the swaps gave, each at each of its placements.
#[derive(Default, Debug)]
struct Tally {
    /// Swaps run and compared with their reference in place.
    compared: usize,
    /// Of those, exact by their records, so their outputs had to be equal.
    exact: usize,
    /// Swaps that only ran (references, probes, techniques of sources).
    ran: usize,
    /// Swaps that lack only code for their place.
    lacking: usize,
    /// What failed.
    failed: Vec<String>,
}

/// The one context of each node type `graphs` hold: the graph (by name) and node where its
/// components are swapped in, the node of that type in the graph of the fewest nodes, the first
/// such in `graphs`' and the nodes' order.
fn contexts<'a>(made: &Made, graphs: &'a [(String, Graph)]) -> Vec<(&'static str, (&'a str, &'a Graph, usize))> {
    let mut of: Vec<(&'static str, (&'a str, &'a Graph, usize))> = vec![];
    for (file, g) in graphs {
        for at in 0..g.nodes.len() {
            let Some(ty) = made.part(&g.nodes[at].component).and_then(|p| made.type_name(p)) else { continue };
            match of.iter_mut().find(|(t, _)| *t == ty) {
                Some((_, c)) if c.1.nodes.len() > g.nodes.len() => *c = (file, g, at),
                Some(_) => {}
                None => of.push((ty, (file, g, at))),
            }
        }
    }
    of
}

/// Every swap of `lib`'s components of each node type in that type's one context in `graphs`
/// ([`contexts`]), where the graph places the node and at every other placement the
/// component's code offers.
fn swaps(lib: &Library, graphs: &[(String, Graph)], records: &Records) -> Tally {
    let _keep = mr_core::Keep::new();
    let made = lib.made();
    let mut t = Tally::default();
    for (ty, context) in contexts(&made, graphs) {
        let mut of = Tally::default();
        node_swaps(lib, &made, records, context, None, &mut of);
        // Where the context's graph shows none of them (all lack code for their place there),
        // the type's context is the smallest other graph where some run.
        let mut others = holders(&made, graphs, ty);
        others.retain(|h| h.0 != context.0);
        others.sort_by_key(|h| h.1.nodes.len());
        let mut tried = vec![];
        for h in &others {
            if of.lacking == 0 || of.compared + of.ran > 0 {
                break;
            }
            tried.push(h.0);
            let mut next = Tally::default();
            node_swaps(lib, &made, records, *h, None, &mut next);
            if next.compared + next.ran > 0 {
                of = next;
            }
        }
        t.failed.extend(stranded(ty, context.0, &tried, &of));
        t.compared += of.compared;
        t.exact += of.exact;
        t.ran += of.ran;
        t.lacking += of.lacking;
        t.failed.extend(of.failed);
    }
    t
}

/// The nodes of type `ty` in `graphs`, one per graph (the first), by the graph's name.
fn holders<'a>(made: &Made, graphs: &'a [(String, Graph)], ty: &str) -> Vec<(&'a str, &'a Graph, usize)> {
    let at = |g: &Graph| g.nodes.iter().position(|n| made.part(&n.component).and_then(|p| made.type_name(p)) == Some(ty));
    graphs.iter().filter_map(|(f, g)| at(g).map(|at| (f.as_str(), g, at))).collect()
}

/// A failure naming the type and both graphs when every swap of `ty` lacks code for its place
/// (`t`, the swaps shown) in its context graph `file` and in the graphs `tried` after it: its
/// swaps are shown nowhere.
fn stranded(ty: &str, file: &str, tried: &[&str], t: &Tally) -> Option<String> {
    if t.lacking == 0 || t.compared + t.ran > 0 {
        return None;
    }
    Some(format!(
        "node type `{ty}`: every swap lacks code for its place in its context graph `{file}` \
         and in the others holding the type ({}): none is shown anywhere",
        tried.iter().map(|g| format!("`{g}`")).collect::<Vec<_>>().join(", ")
    ))
}

/// The swaps of node `at` of `g` (named `file`) into `t`: by every component of its type,
/// or by `only`.
fn node_swaps(lib: &Library, made: &Made, records: &Records, (file, g, at): (&str, &Graph, usize), only: Option<&str>, t: &mut Tally) {
    let Some(was) = made.part(&g.nodes[at].component) else { return };
    let Some(ty) = made.type_name(was) else { return };
    // A generator sharing a technique's declaration has its type, but stands outside graphs.
    for q in made.of_type(ty).filter(|q| q.meaning != Some(Meaning::Generator) && only.is_none_or(|o| o == q.name)) {
        let mut seen = vec![];
        one(lib, made, records, (file, g, at, &was.component), q, t, &mut seen);
        for place in mr_core::check::placements(lib, &q.component) {
            if !seen.contains(&place.shown) {
                one(lib, made, records, (file, &placed(g, at, &place), at, &was.component), q, t, &mut seen);
            }
        }
    }
}

/// The swaps of node `at` of `g` with `lib`.
fn swaps_of_node(lib: &Library, records: &Records, (file, g, at): (&str, &Graph, usize)) -> Tally {
    let _keep = mr_core::Keep::new();
    let mut t = Tally::default();
    node_swaps(lib, &lib.made(), records, (file, g, at), None, &mut t);
    t
}

/// One swap at the placement `g` gives node `at`, unless it ran there already (`seen`, the
/// placements it ran at).
fn one(lib: &Library, made: &Made, records: &Records, (file, g, at, was): (&str, &Graph, usize, &Component), q: &mr_core::meta::Part, t: &mut Tally, seen: &mut Vec<String>) {
    let id = &g.nodes[at].id;
    let (place, ours) = match frames(&swapped(g, at, was, (q.name, &q.component), None), lib, id) {
        Ok(f) => f,
        Err(e) if e.iter().all(lacking) => {
            t.lacking += 1;
            return;
        }
        Err(e) => return t.failed.push(format!("{file}: node `{id}` as `{}` placed {:?} {:?}: {}", q.name, g.nodes[at].unit, g.nodes[at].api, said(&e))),
    };
    if seen.contains(&place) {
        return;
    }
    seen.push(place.clone());
    let what = format!("{file}: node `{id}` as `{}` on {place}", q.name);
    let api = place.split(" on ").next();
    let policy = (q.meaning == Some(Meaning::Compared) && !q.component.inputs.is_empty()).then(|| mr_core::check::policy(lib, &q.component, api)).flatten();
    let Some(policy) = policy else {
        t.ran += 1;
        return;
    };
    let r = &made.part(policy.reference).expect("a reference of the library").component;
    let own = g.nodes[at].knobs.iter().filter(|(k, _)| r.knobs.iter().any(|d| d.name == k) && !policy.setting.iter().any(|(s, _)| s == k)).cloned();
    let knobs: Vec<(String, f64)> = own.chain(policy.setting.iter().map(|(k, v)| (k.to_string(), *v))).collect();
    // The reference where the technique ran, else where the compiler puts it.
    let theirs = match frames(&swapped(g, at, was, (policy.reference, r), Some(knobs.clone())), lib, id) {
        Err(e) if e.iter().all(lacking) => frames(&swapped(&unplaced(g, at), at, was, (policy.reference, r), Some(knobs)), lib, id),
        f => f,
    };
    let theirs = match theirs {
        Ok((_, f)) => f,
        Err(e) if e.iter().all(lacking) => {
            t.lacking += 1;
            return;
        }
        Err(e) => return t.failed.push(format!("{what}: its reference `{}` in its place: {}", policy.reference, said(&e))),
    };
    let must = policy.free.is_empty() && policy.rank.is_none() && exact(records, q.name, policy.reference, &place);
    let mut shown = vec![];
    for (o, (name, _, stored)) in ours[0].iter().enumerate() {
        let mut c = Compared::new(name, stored);
        for (a, b) in ours.iter().zip(&theirs) {
            if a[o].1.len() != b[o].1.len() {
                t.failed.push(format!("{what}: output `{name}` has {} words, beside `{}` {}", a[o].1.len(), policy.reference, b[o].1.len()));
            }
            c.add(&a[o].1, &b[o].1);
        }
        if c.total == 0 || (must && c.equal != c.total) {
            t.failed.push(format!("{what}: output `{name}`: {}/{} equal to `{}` in its place{}", c.equal, c.total, policy.reference, if must { " (exact by its records)" } else { "" }));
        }
        let kinds: Vec<String> = c.kinds.iter().map(|k| format!(" {}={}{}", k.name, k.count, k.largest.map_or(String::new(), |l| format!(" largest {l}")))).collect();
        shown.push(format!("{name} {}/{}{}", c.equal, c.total, kinds.concat()));
    }
    println!("{what} beside `{}`: {}", policy.reference, shown.join(", "));
    t.compared += 1;
    t.exact += must as usize;
}

fn records() -> Records {
    Records::load(&root().join(mr_core::guard::NODE_SCORES)).unwrap()
}

/// Every swap into the shipped graphs' contexts compiles where it has code, runs and is compared
/// as its meaning says.
#[test]
fn every_component_of_a_nodes_type_stands_in_its_place() {
    let lib = mr_parts::library();
    let graphs = mr_testing::shipped();
    let n = contexts(&lib.made(), &graphs).len();
    let t = swaps(&lib, &graphs, &records());
    println!("{n} node types, one context each: {} compared ({} exact by their records), {} only run, {} lacking code for their place", t.compared, t.exact, t.ran, t.lacking);
    assert!(t.failed.is_empty(), "{:#?}", t.failed);
    assert!(t.compared > 0 && t.exact > 0, "{t:?}");
}

/// A type whose context graph moved to one where all its swaps lack code fails, naming the type
/// and both graphs.
#[test]
fn a_type_whose_swaps_all_lack_code_because_its_context_moved_fails() {
    let lib = mr_parts::library();
    let made = lib.made();
    let graphs = mr_testing::shipped();
    let (ty, (file, g, at)) = contexts(&made, &graphs).into_iter().next().expect("a context");
    let mut small = g.clone();
    small.nodes = vec![g.nodes[at].clone()];
    small.edges.clear();
    let moved = vec![("planted_small".to_string(), small), (file.to_string(), g.clone())];
    let (_, (now, ..)) = contexts(&made, &moved).into_iter().find(|(t, _)| *t == ty).unwrap();
    assert_eq!(now, "planted_small");
    let lacking = Tally { lacking: 3, ..Tally::default() };
    let said = stranded(ty, now, &[file], &lacking).expect("a failure");
    assert!(said.contains(ty) && said.contains("planted_small") && said.contains(file), "{said}");
    // Not when something ran or compared, nor when nothing lacked.
    assert!(stranded(ty, now, &[file], &Tally { lacking: 3, ran: 1, ..Tally::default() }).is_none());
    assert!(stranded(ty, now, &[file], &Tally::default()).is_none());
    assert_eq!(holders(&made, &moved, ty).len(), 2);
}

/// The swaps of the one component `MR_CHECK_COMPONENT` names, in its type's one context in the
/// shipped graphs ([`contexts`]; `scripts/check.py component NAME`; the whole run's test above
/// swaps every one).
#[test]
#[ignore = "run by `scripts/check.py component NAME`"]
fn one_component_stands_in_its_place() {
    let name = std::env::var("MR_CHECK_COMPONENT").expect("MR_CHECK_COMPONENT names a component");
    let lib = mr_parts::library();
    let made = lib.made();
    let records = records();
    let _keep = mr_core::Keep::new();
    let mut t = Tally::default();
    let graphs = mr_testing::shipped();
    let ty = made.part(&name).and_then(|p| made.type_name(p));
    let context = contexts(&made, &graphs).into_iter().find(|(t, _)| Some(*t) == ty).map(|c| c.1);
    if let Some(context) = context {
        node_swaps(&lib, &made, &records, context, Some(&name), &mut t);
    }
    let (compared, exact, ran, lacking, failed) = (t.compared, t.exact, t.ran, t.lacking, t.failed.len());
    let at = context.map_or("no shipped graph holds its type".into(), |(f, g, at)| format!("node `{}` of {f}", g.nodes[at].id));
    println!(
        "one component: its type's context {at}; {compared} compared ({exact} exact by their \
         records), {ran} only run, {lacking} lacking code for their place, {failed} failed"
    );
    assert!(t.failed.is_empty(), "{name}: {:#?}", t.failed);
}

/// A node whose stored outputs have the lowest bit of each word turned after every call (a list of
/// boxes stays one of about their number and size, so what reads it works no longer than on the
/// right one); everything else passed to the node inside.
struct Turning {
    inner: Box<dyn DynNode>,
    /// Per output, its type and stored form, and those of each variant of its type holding
    /// parts: the value's own type says which.
    stored: Vec<Vec<(std::any::TypeId, Option<mr_core::Stored>)>>,
}

impl DynNode for Turning {
    fn call(&mut self, function: usize, io: &mut Io) {
        self.inner.call(function, io);
        for (p, forms) in self.stored.iter().enumerate() {
            let form = io.output(p).and_then(|v| forms.iter().find(|(ty, _)| *ty == std::any::Any::type_id(&**v)));
            if let (Some((_, Some(s))), Some(v)) = (form, io.output(p)) {
                let words: Vec<u32> = (s.upload)(v).iter().map(|w| w ^ 1).collect();
                io.put_value(p, (s.download)(&words, None, s.held));
            }
        }
    }
    fn words_version(&self) -> u64 {
        self.inner.words_version()
    }
    fn words(&self) -> Vec<Vec<u32>> {
        self.inner.words()
    }
    fn takes_words(&self) -> bool {
        self.inner.takes_words()
    }
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        self.inner.take_words(words);
    }
}

/// `c` with its nodes [`Turning`] and no code but its own node's.
fn turning(c: Component) -> Component {
    let forms = |o: &mr_core::Port| {
        let variants = o.parts.as_ref().map_or(0, |p| p.parts.len());
        (0..1u32 << variants).map(|held| o.holding(held)).map(|v| (v.ty, v.stored)).collect::<Vec<_>>()
    };
    let stored: Vec<_> = c.outputs.iter().map(forms).collect();
    let new = c.new.clone();
    Component { new: mr_core::node_maker(move |k| Box::new(Turning { inner: new(k), stored: stored.clone() })), code: vec![], ..c }
}

/// Planted: a technique of a shipped graph's node, exact by its records, giving each element of
/// its first stored output another value (the lowest bit of its words turned). Swapped in, it is found.
#[test]
fn a_technique_planted_wrong_in_a_shipped_graph_is_found() {
    let lib = mr_parts::library();
    let made = lib.made();
    let records = records();
    let graphs = mr_testing::shipped();
    let (file, g, at, name) = graphs
        .iter()
        .flat_map(|(f, g)| g.nodes.iter().enumerate().map(move |(at, n)| (f, g, at, n.component.clone())))
        .find(|(_, _, _, n)| {
            made.part(n).is_some_and(|p| {
                p.meaning == Some(Meaning::Compared)
                    && !p.component.inputs.is_empty()
                    && p.component.functions.iter().all(|f| f.apis.iter().all(|a| lib.apis().iter().any(|(n, d)| n == a && d.facts.native)))
                    && mr_core::check::policy(&lib, &p.component, None).map(|q| q.reference).is_some_and(|r| mr_core::check::placements(&lib, &p.component).iter().any(|pl| exact(&records, n, r, &pl.shown)))
            })
        })
        .expect("a native technique of a shipped graph, exact by its records");
    let t = swaps(&planted(&lib, &name), &[(file.clone(), g.clone())], &records);
    println!("{name} planted wrong at node `{}` of {file}: {:#?}", g.nodes[at].id, t.failed);
    assert!(t.failed.iter().any(|f| f.contains(&format!("as `{name}`"))), "{t:?}");
}

/// `lib` with component `name` [`turning`].
fn planted(lib: &Library, name: &str) -> Library {
    let mut planted = lib.clone();
    let make = planted.listed(name).unwrap().1.clone();
    planted.components_mut().iter_mut().find(|(n, _)| *n == name).unwrap().1 = mr_core::component_maker(move || turning(make()));
    planted
}

/// A technique of a shipped graph's node exact by its records at some placements and not at
/// others (their native and their GPU placements), compared there exactly by the swaps of its
/// node: its graph's name, graph, node, name and the placements it is exact at.
fn exact_at_some_placements(lib: &Library, records: &Records) -> (String, Graph, usize, String, Vec<String>) {
    let made = lib.made();
    mr_testing::shipped()
        .into_iter()
        .flat_map(|(f, g)| (0..g.nodes.len()).map(move |at| (f.clone(), g.clone(), at)))
        .find_map(|(f, g, at)| {
            let p = made.part(&g.nodes[at].component).filter(|p| p.meaning == Some(Meaning::Compared) && !p.component.inputs.is_empty())?;
            let r = mr_core::check::policy(lib, &p.component, None)?.reference;
            let (exact_at, not): (Vec<Place>, Vec<Place>) = mr_core::check::placements(lib, &p.component).into_iter().partition(|pl| exact(records, p.name, r, &pl.shown));
            let t = (!exact_at.is_empty() && !not.is_empty()).then(|| swaps_of_node(lib, records, (&f, &g, at)))?;
            (t.exact > 0 && t.failed.is_empty()).then(|| (f, g, at, p.name.to_string(), exact_at.into_iter().map(|pl| pl.shown).collect()))
        })
        .expect("a technique of a shipped graph, exact by its records at some placements, compared there")
}

/// Whether `t` failed `name` at one of `places` where it had to be exact.
fn caught(t: &Tally, name: &str, places: &[String]) -> bool {
    t.failed.iter().any(|f| places.iter().any(|p| f.contains(&format!("as `{name}` on {p}:"))) && f.contains("(exact by its records)"))
}

/// Planted: a technique of a shipped graph's node exact by its records at some placements
/// only, giving each element of its first stored output another value where it runs (it keeps
/// only its own node, so it runs natively). Judged per placement, it must be equal there, and is
/// found.
#[test]
fn a_technique_exact_at_one_placement_is_demanded_equal_there() {
    let lib = mr_parts::library();
    let records = records();
    let (file, g, at, name, places) = exact_at_some_placements(&lib, &records);
    let t = swaps_of_node(&planted(&lib, &name), &records, (&file, &g, at));
    println!("{name} planted wrong at node `{}` of {file}, exact on {places:?}: {:#?}", g.nodes[at].id, t.failed);
    assert!(caught(&t, &name, &places), "{t:?}");
}

/// Planted: the same technique, its node moved to each placement its code offers where it is
/// not exact by its records and the planted one has no code: the graph's own placement only
/// lacks code, yet the swaps try a placement it is exact at and find it.
#[test]
fn a_technique_planted_wrong_is_found_at_a_placement_its_graph_does_not_give() {
    let lib = mr_parts::library();
    let records = records();
    let (file, g, at, name, places) = exact_at_some_placements(&lib, &records);
    let elsewhere: Vec<Place> = mr_core::check::placements(&lib, &lib.component(&name).unwrap()).into_iter().filter(|p| !places.contains(&p.shown)).collect();
    assert!(!elsewhere.is_empty(), "{name} has another placement");
    for other in elsewhere {
        let t = swaps_of_node(&planted(&lib, &name), &records, (&file, &placed(&g, at, &other), at));
        println!("{name} planted wrong at node `{}` of {file} placed on {}: {:#?}", g.nodes[at].id, other.shown, t.failed);
        assert!(t.lacking > 0, "its own placement lacks code: {t:?}");
        assert!(caught(&t, &name, &places), "{t:?}");
    }
}
