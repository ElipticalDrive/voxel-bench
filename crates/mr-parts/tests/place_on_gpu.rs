//! The place on the face through shading on the GPU, for every producer of hits giving it there:
//! each component with an output of hits giving the place and code for the GPU stands, in the
//! GPU, where the shipped graph reading pictures with its shading on the GPU has its producer;
//! its other inputs are that graph's inputs or its nodes' outputs of their types, else made by
//! components found by their ports' types (those with code for the reader's API on a device
//! first, then references, then the fewest inputs; none making the type from a value of it),
//! an output of a type one of its inputs has given back to that input in the next round, unused
//! nodes left out. On the world whose pictures differ by side, each frame is compared with the
//! shipped reference graph with its ends, both showing the hits the place is read from beside
//! the picture: a pixel of the picture may differ only where the hits differ in the kinds and
//! steps the producer's own records state on that API. A producer whose own reference is lossy
//! by design is held against that reference in its place (its records bound it against that
//! reference only). Names no
//! component, graph or world: the library's meta, the shipped graphs and the worlds' feeds find
//! them.
use std::any::TypeId;

use mr_core::compile::{Output, StoredOutput};
use mr_core::graph::{EdgeSpec, NodeSpec};
use mr_core::{Component, Graph, Library, Meaning, Options};
use mr_testing::{compiled, link, node_of, pictured_by_side, reference_of, shipped_and, show};

const SIZE: [u32; 2] = [64, 40];
const FRAMES: usize = 2;
const PICTURES: &str = "pictures";
const DEPTH: usize = 3;

/// The shipped graph reading pictures whose node reading the place runs on the GPU (the textured
/// spine, its shading placed there), and that node's input of hits (node, port).
fn base(lib: &Library) -> (String, Graph, (String, String)) {
    let shipped = shipped_and(&["textured walk.place=gpu prim.place=gpu shade.place=gpu"]);
    let reads = |g: &Graph| mr_testing::reads_part(lib, g, PICTURES);
    let found = shipped.iter().filter(|(_, g)| reads(g)).find_map(|(name, g)| {
        let reader = g.nodes.iter().filter(|n| n.unit.is_some()).find_map(|n| {
            let c = mr_core::parts::component(lib, g, n)?;
            let port = c.inputs.iter().find(|p| p.reads.iter().any(|r| r.0 == "place"))?;
            Some((n.id.clone(), port.name.to_string()))
        })?;
        Some((name.clone(), g.clone(), reader))
    });
    found.expect("a shipped graph reading pictures with its shading on the GPU")
}

/// The graph's inputs by the type they carry: (type, input name).
fn inputs_by_type(lib: &Library, g: &Graph) -> Vec<(TypeId, String)> {
    g.inputs.iter().filter_map(|i| Some((mr_core::input::stored_type(lib, &i.ty).ok()?.ty, i.name.clone()))).collect()
}

/// Whether `c`'s code (its open functions' too) offers a place on a device in API `api`.
fn offers(lib: &Library, c: &Component, api: &str) -> bool {
    mr_core::check::placements(lib, c).iter().any(|p| p.api == api && p.unit.is_some())
}

/// A producer by name, with its graph or why none was made.
type Made = (&'static str, Result<Graph, String>);

struct Chain<'a> {
    lib: &'a Library,
    made: Vec<(&'static str, Component)>,
    inputs: Vec<(TypeId, String)>,
    api: &'static str,
    graph: Graph,
    nodes: usize,
}

impl Chain<'_> {
    /// Where a value of type `ty` comes from: an input of the graph, else the output of a new node
    /// of the first component (those with code for the reader's API on a device first, then references; no sampler) whose inputs can all be made.
    fn source(&mut self, ty: TypeId, depth: usize) -> Option<String> {
        if let Some((_, name)) = self.inputs.iter().find(|i| i.0 == ty) {
            return Some(name.clone());
        }
        if depth == 0 {
            return None;
        }
        let mut found: Vec<_> = self.made.iter().filter(|(_, c)| c.outputs.iter().any(|p| p.ty == ty)).cloned().collect();
        // One making the type from a value of it (work creating work) is no source of it.
        found.retain(|(_, c)| mr_core::meta::meaning(self.lib, c) != Some(Meaning::Generator) && !c.inputs.is_empty() && !c.inputs.iter().any(|p| p.ty == ty));
        // A value read on the GPU through its functions needs their code there; of those alike,
        // the one made of the fewest inputs.
        found.sort_by_key(|(_, c)| (!offers(self.lib, c, self.api), mr_core::meta::meaning(self.lib, c) != Some(Meaning::Reference), c.inputs.len()));
        for (name, c) in found {
            let (graph, nodes) = (self.graph.clone(), self.nodes);
            if let Some(id) = self.node(name, &c, depth - 1) {
                return Some(format!("{id}.{}", c.outputs.iter().find(|p| p.ty == ty).unwrap().name));
            }
            (self.graph, self.nodes) = (graph, nodes);
        }
        None
    }

    /// A node of `c` on the CPU, its inputs made; its id.
    fn node(&mut self, name: &str, c: &Component, depth: usize) -> Option<String> {
        let mut edges = vec![];
        for p in &c.inputs {
            edges.push((self.source(p.ty, depth)?, p.name));
        }
        self.nodes += 1;
        let id = format!("made{}", self.nodes);
        self.graph.nodes.push(node_of(&id, name));
        for (from, to) in edges {
            self.graph.edges.push(link(&from, &format!("{id}.{to}")));
        }
        self.graph.edges.extend(again(c, &id));
        Some(id)
    }
}

/// The edges taking each output of `c` (node `id`) whose type one of its inputs has back to
/// that input in the next round: the work it creates done by itself.
fn again(c: &Component, id: &str) -> Vec<EdgeSpec> {
    let back = |p: &mr_core::Port| {
        let out = c.outputs.iter().find(|o| o.ty == p.ty)?;
        let edge = link(&format!("{id}.{}", out.name), &format!("{id}.{}", p.name));
        Some(EdgeSpec { iterated: true, ..edge })
    };
    c.inputs.iter().filter_map(back).collect()
}

/// What the graphs are made of: the base's name and graph, the type of hits the place is read
/// from, the output showing them (named as the reader's port), the API on the device.
struct Base {
    name: String,
    graph: Graph,
    hits: TypeId,
    shown: String,
    api: &'static str,
}

/// Every component producing hits that gives the place and has code for the GPU, with the graph
/// putting it where `base`'s producer stands, its hits shown beside the picture, or why none can
/// be made.
fn graphs(lib: &Library) -> (Base, Vec<Made>) {
    let (base_name, g, (reader, port)) = base(lib);
    let reader_c = mr_core::parts::component(lib, &g, g.nodes.iter().find(|n| n.id == reader).unwrap()).unwrap();
    let hits = reader_c.inputs.iter().find(|p| p.name == port).unwrap().ty;
    let api = mr_core::check::placements(lib, &reader_c).into_iter().find(|p| p.unit.is_some()).expect("a device").api;
    let made: Vec<(&'static str, Component)> = lib.components().iter().map(|(n, _)| (*n, lib.component(n).expect("made"))).collect();
    let producers: Vec<_> = made
        .iter()
        .filter(|(_, c)| c.outputs.iter().any(|p| p.ty == hits && p.gives.contains(&"place")) && !c.inputs.iter().any(|p| p.ty == hits))
        .filter(|(_, c)| offers(lib, c, api))
        .cloned()
        .collect();
    // The base without the edge into the reader; its nodes' outputs stand first for an input.
    let mut kept = g.clone();
    let into = mr_testing::end(&format!("{reader}.{port}"));
    kept.edges.retain(|e| e.to != into);
    let mut inputs = inputs_by_type(lib, &g);
    for n in g.nodes.iter().filter(|n| n.id != reader) {
        let c = mr_core::parts::component(lib, &g, n).unwrap();
        inputs.extend(c.outputs.iter().filter(|p| p.ty != hits).map(|p| (p.ty, format!("{}.{}", n.id, p.name))));
    }
    let unit = g.topology.units.first().expect("a unit").name.clone();
    let each = producers
        .iter()
        .map(|(name, c)| {
            let mut chain = Chain { lib, made: made.clone(), inputs: inputs.clone(), api, graph: kept.clone(), nodes: 0 };
            let made = (|| {
                let mut edges = vec![];
                for p in &c.inputs {
                    edges.push((chain.source(p.ty, DEPTH).ok_or(format!("nothing makes its input `{}`", p.name))?, p.name));
                }
                let graph = &mut chain.graph;
                graph.nodes.push(NodeSpec { unit: Some(unit.clone()), ..node_of("producer", name) });
                for (from, to) in edges {
                    graph.edges.push(link(&from, &format!("producer.{to}")));
                }
                graph.edges.extend(again(c, "producer"));
                let out = c.outputs.iter().find(|p| p.ty == hits).unwrap().name;
                let hits_out = format!("producer.{out}");
                graph.edges.push(link(&hits_out, &format!("{reader}.{port}")));
                show(graph, &port, &hits_out);
                unused_left_out(graph);
                Ok::<_, String>(chain.graph)
            })();
            (*name, made)
        })
        .collect();
    (Base { name: base_name, graph: g, hits, shown: port, api }, each)
}

/// `r` with an output `name` showing the hits its node reading the place is given.
fn with_hits(lib: &Library, r: &Graph, hits: TypeId, name: &str) -> Graph {
    let reads = |e: &&EdgeSpec| {
        let Some(c) = r.nodes.iter().find(|n| n.id == e.to.node).and_then(|n| mr_core::parts::component(lib, r, n)) else {
            return false;
        };
        c.inputs.iter().any(|p| p.name == e.to.port && p.ty == hits && p.reads.iter().any(|x| x.0 == "place"))
    };
    let from = r.edges.iter().find(reads).expect("the reference reads the place").from.clone();
    let mut r = r.clone();
    r.outputs.push((name.to_string(), from));
    r
}

/// The differences the producer's own records allow its output `output` on API `api`: per kind,
/// the largest steps (`None`: a kind not counted in steps).
fn stated(producer: &str, output: &str, api: &str) -> Vec<(String, Option<u64>)> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(mr_core::guard::NODE_SCORES);
    let records = mr_core::guard::Records::load(&path).unwrap().of(producer);
    let mut allowed: Vec<(String, Option<u64>)> = vec![];
    let on = records.scores.iter().filter(|(k, _)| mr_core::guard::placement_of(k).starts_with(&format!("{api} ")));
    for o in on.flat_map(|(_, r)| r).filter(|o| o.name == output) {
        for k in &o.kinds {
            let steps = k.steps.as_ref().map(|s| s.0);
            match allowed.iter_mut().find(|a| a.0 == k.name) {
                Some(a) => a.1 = a.1.max(steps),
                None => allowed.push((k.name.clone(), steps)),
            }
        }
    }
    allowed
}

/// Each pixel of the frame whose picture differs from the reference's where the hits do not
/// differ within `allowed`: (pixel, why). Also how many pixels differ, and how many hits.
/// The reference's outputs give the stored forms: the same types as the pipeline's, by name.
fn unexplained(ours: &[Output], theirs: &[StoredOutput], shown: &str, allowed: &[(String, Option<u64>)]) -> (Vec<(usize, String)>, usize, usize) {
    let of = |name: &str| ours.iter().find(|o| o.name == name).unwrap_or_else(|| panic!("no output {name}"));
    let their = |name: &str| theirs.iter().find(|o| o.0 == name).unwrap_or_else(|| panic!("the reference has no output {name}"));
    let (hits, their_hits) = (of(shown), their(shown));
    let measure = their_hits.2.measure.expect("hits are measured");
    let hw = their_hits.2.words;
    let (mut found, mut pictures, mut hits_differ) = (vec![], 0, 0);
    for o in ours.iter().filter(|o| o.name != shown) {
        let (_, words, stored) = their(&o.name);
        for (i, (a, b)) in o.words.chunks(stored.words).zip(words.chunks(stored.words)).enumerate() {
            let differences = measure(&hits.words[i * hw..][..hw], &their_hits.1[i * hw..][..hw], their_hits.2.held);
            hits_differ += usize::from(!differences.is_empty());
            if a == b {
                continue;
            }
            pictures += 1;
            let within = |d: &mr_core::Difference| allowed.iter().any(|(k, s)| k == d.kind && d.steps <= *s);
            if differences.is_empty() {
                found.push((i, "the hits agree".to_string()));
            } else if let Some(d) = differences.iter().find(|d| !within(d)) {
                found.push((i, format!("the hits differ in {} by {:?} steps, which its records do not state", d.kind, d.steps)));
            }
        }
    }
    (found, pictures, hits_differ)
}

/// Takes out of `g` the nodes whose outputs go nowhere (and their edges), until none is left.
fn unused_left_out(g: &mut Graph) {
    loop {
        let used = |n: &String| {
            g.edges.iter().any(|e| e.from.node == *n) || g.outputs.iter().any(|o| o.1.node == *n)
        };
        let unused: Vec<String> = g.nodes.iter().map(|n| n.id.clone()).filter(|n| !used(n)).collect();
        if unused.is_empty() {
            return;
        }
        g.nodes.retain(|n| !unused.contains(&n.id));
        g.edges.retain(|e| !unused.contains(&e.from.node) && !unused.contains(&e.to.node));
    }
}

#[test]
fn every_producer_of_the_place_on_the_gpu_is_checked_against_the_reference() {
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let world = pictured_by_side();
    let (base, each) = graphs(&lib);
    let references = [reference_of(&base.name, &base.graph).unwrap_or_else(|e| panic!("{e}"))];
    let references: Vec<_> = references.iter().map(|(n, r)| (n, with_hits(&lib, r, base.hits, &base.shown))).collect();
    let (mut said, mut ran, mut failed) = (vec![], 0, vec![]);
    for (name, g) in each {
        let g = match g {
            Ok(g) => g,
            Err(e) => {
                said.push(format!("{name}: not made: {e}"));
                continue;
            }
        };
        for (r_name, r) in &references {
            let options = Options { builds: mr_core::Builds::Wait, ..Options::default() };
            let Some(program) = compiled(&g, &lib, options) else {
                eprintln!("SKIPPED: {name}: its devices cannot be opened here");
                continue;
            };
            let program = match program {
                Ok(p) => p,
                Err(e) => {
                    said.push(format!("{name}: not compiled: {}\n{}", g.nodes.iter().map(|n| format!("{}={}", n.id, n.component)).collect::<Vec<_>>().join(" "), mr_core::compile::said(&e)));
                    continue;
                }
            };
            let run = || -> Result<String, String> {
                let fed = mr_parts::Fed::with(program, world)?;
                let allowed = stated(name, &base.shown, base.api);
                // A producer whose own reference is lossy by design against the reference
                // renderer has no stated bound there: its records are against that reference,
                // so it is held against the graph with that reference in its place.
                let producer = lib.component(name).expect("made");
                let lossy: Vec<&str> = mr_core::check::references_of(&lib, &producer)
                    .into_iter()
                    .filter(|r| lib.component(r).is_some_and(|r| r.loss == mr_core::Loss::Design))
                    .collect();
                let own = lossy.first().map(|own| {
                    let mut o = g.clone();
                    let n = o.nodes.iter_mut().find(|n| n.id == "producer").expect("the producer");
                    (n.component, n.unit) = (own.to_string(), None);
                    o
                });
                let against = own.as_ref().unwrap_or(r);
                let mut c = mr_parts::pipeline::Checked::new(fed, &g, Some(against));
                c.set_size(SIZE)?;
                let mut counts = vec![];
                for frame in 0..FRAMES {
                    match c.frame() {
                        Ok(ours) => {
                            let check = c.check().ok_or(format!("not checked: {:?}", c.not_checked))?;
                            let (found, pictures, hits) = unexplained(&ours, &check.theirs, &base.shown, &allowed);
                            let at = |i: usize| format!("pixel ({}, {})", i % SIZE[0] as usize, i / SIZE[0] as usize);
                            let found: Vec<String> = found.iter().map(|(i, why)| format!("{name} frame {frame} {}: the picture differs from {r_name}'s; {why}", at(*i))).collect();
                            counts.push(format!("frame {frame}: {pictures} pixels differ, {hits} hits, {} not within its records", found.len()));
                            failed.extend(found);
                        }
                        // The producer refusing the world's inputs openly (outside the region it
                        // states) is not shown here, saying why.
                        Err(f) if f.at.starts_with("producer") && f.reason.starts_with("refused:") => {
                            return Ok(format!("not shown: {}", f.reason));
                        }
                        Err(f) => return Err(f.to_string()),
                    }
                }
                let check = c.check().ok_or(format!("not checked: {:?}", c.not_checked))?;
                let held = if lossy.is_empty() { String::new() } else { format!("; held against its own reference {lossy:?}, lossy by design") };
                Ok(format!("{} (allowed {allowed:?}{held})\n  {}", counts.join("; "), check.said()))
            };
            let run = run().unwrap_or_else(|e| panic!("{name} against {r_name} on {world}: {e}"));
            ran += usize::from(!run.starts_with("not shown"));
            said.push(format!("{name} against {r_name} on {world}: {run}"));
        }
    }
    println!("{}", said.join("\n"));
    assert!(ran >= 1, "none ran");
    assert!(failed.is_empty(), "pixels differing where the hits do not explain it:\n{}", failed.join("\n"));
}
