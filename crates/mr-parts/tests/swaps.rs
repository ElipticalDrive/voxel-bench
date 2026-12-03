//! Every node of every shipped graph (`graphs/`) with every component of its node type in its
//! place: each compiles (or lacks only code for its place), runs, and a technique is compared
//! with the same graph where its type's reference stands, set as its policy says
//! (`mr_core::check::policy`); where every node score recorded of it against that reference is
//! exact (`records/node-scores/`), the graph's outputs must be equal. A reference, generator,
//! probe or a technique of a source (whose reference checks a contract) only compiles and
//! runs. Names no component and no node: they are found by their types and meanings.
use std::path::{Path, PathBuf};

use mr_core::check::Compared;
use mr_core::guard::Records;
use mr_core::meta::Made;
use mr_core::{Component, DynNode, Graph, Io, Library, Meaning, Options, Program};
use mr_parts::Fed;

const SIZE: [u32; 2] = [64, 40];
const FRAMES: usize = 2;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The shipped graphs, by file name.
fn shipped() -> Vec<(String, Graph)> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(root().join("graphs")).unwrap().map(|e| e.unwrap().path()).collect();
    paths.sort();
    paths.into_iter().map(|p| (p.file_name().unwrap().to_string_lossy().into_owned(), Graph::parse(&std::fs::read_to_string(&p).unwrap()).unwrap())).collect()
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

/// [`FRAMES`] frames of every output of `g`, or why it did not compile or run.
/// One frame's outputs: name, words, stored form.
type Frame = Vec<(String, Vec<u32>, mr_core::Stored)>;

fn frames(g: &Graph, lib: &Library) -> Result<Vec<Frame>, Vec<String>> {
    let p = Program::compile_with(g, lib, Options { fuse: false, ..Options::default() }).map_err(|e| e.iter().map(ToString::to_string).collect::<Vec<_>>())?;
    let mut p = Fed::new(p);
    mr_parts::set_size(&mut p, SIZE).map_err(|e| vec![e])?;
    (0..FRAMES).map(|_| p.frame_stored().map_err(|f| vec![f.to_string()])).collect()
}

/// Why a swap may not compile in its place: it lacks code for its back end, carries a type with
/// no stored form across back ends, or asks for what a back end does not run yet; or the
/// device cannot be opened here.
fn lacking(e: &str) -> bool {
    (e.contains("and has no `") && e.ends_with("` code"))
        || e.contains("has no stored form to cross")
        || e.contains("no code to rebuild that state here")
        || e.contains("cannot be opened")
}

/// Whether every node score recorded of `name` against `reference` is exact.
fn exact(records: &Records, name: &str, reference: &str) -> bool {
    let key = format!("{name} vs {reference} ");
    let mut of = records.0.iter().filter(|(k, _)| k.starts_with(&key)).peekable();
    of.peek().is_some() && of.all(|(_, outputs)| outputs.iter().all(|o| o.equal == o.total))
}

/// What one swap gave.
#[derive(Default, Debug)]
struct Tally {
    /// Swaps run and compared with their reference in place.
    compared: usize,
    /// Of those, exact by their records, so their outputs had to be equal.
    exact: usize,
    /// Swaps that only ran (references, generators, probes, techniques of sources).
    ran: usize,
    /// Swaps that lack only code for their place.
    lacking: usize,
    /// What failed.
    failed: Vec<String>,
}

/// Every swap of every node of `graphs` with `lib`'s components of its type.
fn swaps(lib: &Library, graphs: &[(String, Graph)], records: &Records) -> Tally {
    let _keep = mr_core::Keep::new();
    let made = lib.made();
    let mut t = Tally::default();
    for (file, g) in graphs {
        for (at, node) in g.nodes.iter().enumerate() {
            let Some(was) = made.part(&node.component) else { continue };
            let Some(ty) = made.type_name(was) else { continue };
            for q in made.of_type(ty) {
                one(lib, &made, records, (file, g, at, &was.component), q, &mut t);
            }
        }
    }
    t
}

fn one(lib: &Library, made: &Made, records: &Records, (file, g, at, was): (&str, &Graph, usize, &Component), q: &mr_core::meta::Part, t: &mut Tally) {
    let what = format!("{file}: node `{}` as `{}`", g.nodes[at].id, q.name);
    let ours = match frames(&swapped(g, at, was, (q.name, &q.component), None), lib) {
        Ok(f) => f,
        Err(e) if e.iter().all(|e| lacking(e)) => {
            t.lacking += 1;
            return;
        }
        Err(e) => return t.failed.push(format!("{what}: {}", e.join("; "))),
    };
    let policy = (q.meaning == Some(Meaning::Compared) && !q.component.inputs.is_empty()).then(|| mr_core::check::policy(lib, &q.component, None)).flatten();
    let Some(policy) = policy else {
        t.ran += 1;
        return;
    };
    let r = &made.part(policy.reference).expect("a reference of the library").component;
    let own = g.nodes[at].knobs.iter().filter(|(k, _)| r.knobs.iter().any(|d| d.name == k) && !policy.setting.iter().any(|(s, _)| s == k)).cloned();
    let knobs = own.chain(policy.setting.iter().map(|(k, v)| (k.to_string(), *v))).collect();
    let theirs = match frames(&swapped(g, at, was, (policy.reference, r), Some(knobs)), lib) {
        Ok(f) => f,
        Err(e) if e.iter().all(|e| lacking(e)) => {
            t.lacking += 1;
            return;
        }
        Err(e) => return t.failed.push(format!("{what}: its reference `{}` in its place: {}", policy.reference, e.join("; "))),
    };
    let must = policy.free.is_empty() && policy.rank.is_none() && exact(records, q.name, policy.reference);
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

/// Every swap of the shipped graphs compiles where it has code, runs and is compared as its
/// meaning says.
#[test]
fn every_component_of_a_nodes_type_stands_in_its_place() {
    let t = swaps(&mr_parts::library(), &shipped(), &records());
    println!("{} compared ({} exact by their records), {} only run, {} lacking code for their place", t.compared, t.exact, t.ran, t.lacking);
    assert!(t.failed.is_empty(), "{:#?}", t.failed);
    assert!(t.compared > 0 && t.exact > 0, "{t:?}");
}

/// A node whose stored outputs are each word inverted after every call; everything else passed
/// to the node inside.
struct Inverting {
    inner: Box<dyn DynNode>,
    stored: Vec<Option<mr_core::Stored>>,
}

impl DynNode for Inverting {
    fn call(&mut self, function: usize, io: &mut Io) {
        self.inner.call(function, io);
        for (p, s) in self.stored.iter().enumerate() {
            if let (Some(s), Some(v)) = (s, io.output(p)) {
                let words: Vec<u32> = (s.upload)(v).iter().map(|w| !w).collect();
                io.put_value(p, (s.download)(&words, None));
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

/// `c` with its nodes [`Inverting`] and no code but its own node's.
fn inverting(c: Component) -> Component {
    let stored: Vec<Option<mr_core::Stored>> = c.outputs.iter().map(|o| o.stored).collect();
    let new = c.new.clone();
    Component { new: mr_core::node_maker(move |k| Box::new(Inverting { inner: new(k), stored: stored.clone() })), code: vec![], ..c }
}

/// Planted: a technique of a shipped graph's node, exact by its records, giving each element of
/// its first stored output another value (its words inverted). Swapped in, it is found.
#[test]
fn a_technique_planted_wrong_in_a_shipped_graph_is_found() {
    let lib = mr_parts::library();
    let made = lib.made();
    let records = records();
    let graphs = shipped();
    let (file, g, at, name) = graphs
        .iter()
        .flat_map(|(f, g)| g.nodes.iter().enumerate().map(move |(at, n)| (f, g, at, n.component.clone())))
        .find(|(_, _, _, n)| {
            made.part(n).is_some_and(|p| {
                p.meaning == Some(Meaning::Compared)
                    && !p.component.inputs.is_empty()
                    && p.component.functions.iter().all(|f| f.apis.iter().all(|a| lib.apis.iter().any(|(n, d)| n == a && d.facts.native)))
                    && mr_core::check::reference_of(&lib, &p.component).is_some_and(|r| exact(&records, n, r))
            })
        })
        .expect("a native technique of a shipped graph, exact by its records");
    let mut planted = lib.clone();
    let make = planted.components.iter().find(|(n, _)| **n == name).unwrap().1.clone();
    planted.components.iter_mut().find(|(n, _)| **n == name).unwrap().1 = mr_core::component_maker(move || inverting(make()));
    let t = swaps(&planted, &[(file.clone(), g.clone())], &records);
    println!("{name} planted wrong at node `{}` of {file}: {:#?}", g.nodes[at].id, t.failed);
    assert!(t.failed.iter().any(|f| f.contains(&format!("as `{name}`"))), "{t:?}");
}
