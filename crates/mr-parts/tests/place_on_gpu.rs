//! The place on the face through shading on the GPU, for every producer of hits giving it there:
//! each component with an output of hits giving the place and code for the GPU stands, in the
//! GPU, where the shipped structure reading pictures with its shading on the GPU has its producer;
//! its other inputs are that structure's inputs or its nodes' outputs of their types, else made by
//! components found by their ports' types (those with code for the reader's API on a device
//! first, then references, then the fewest inputs; none making the type from a value of it),
//! an output of a type one of its inputs has given back to that input in the next round, unused
//! nodes left out. On the world whose pictures differ by side, each frame is compared with the one
//! the same structure gives with every node on the CPU, both showing the hits the place is read
//! from beside the picture: a pixel of the picture may differ only where the hits differ in the
//! kinds and steps the producer's own records state on the two APIs together. A producer without
//! code for the CPU runs there alone, compared with nothing. Names no
//! component, structure or world: the library's meta, the shipped structures and the worlds' feeds
//! find them.
use std::any::TypeId;

use mr_core::compile::StoredOutput;
use mr_core::structure::{EdgeSpec, NodeSpec};
use mr_core::{Component, BuiltStructure, Library, Meaning, Options};
use mr_testing::{compiled, frame_stored, link, node_of, pictured_by_side, shipped_and, show};

const SIZE: [u32; 2] = [64, 40];
const FRAMES: usize = 2;
const PICTURES: &str = "pictures";
const DEPTH: usize = 3;

/// The shipped structure reading pictures whose node reading the place runs on the GPU (the
/// textured spine, its shading placed there), and that node's input of hits (node, port).
fn base(lib: &Library) -> (BuiltStructure, (String, String)) {
    let shipped = shipped_and(&["textured walk.place=gpu prim.place=gpu shade.place=gpu"]);
    let reads = |g: &BuiltStructure| mr_testing::reads_part(lib, g, PICTURES);
    let found = shipped.iter().filter(|(_, g)| reads(g)).find_map(|(_, g)| {
        let reader = g.nodes.iter().filter(|n| n.unit.is_some()).find_map(|n| {
            let c = mr_core::parts::component(lib, g, n)?;
            let port = c.inputs.iter().find(|p| p.reads.iter().any(|r| r.0 == "place"))?;
            Some((n.id.clone(), port.name.to_string()))
        })?;
        Some((g.clone(), reader))
    });
    found.expect("a shipped structure reading pictures with its shading on the GPU")
}

/// The structure's inputs by the type they carry: (type, input name).
fn inputs_by_type(lib: &Library, g: &BuiltStructure) -> Vec<(TypeId, String)> {
    g.inputs.iter().filter_map(|i| Some((mr_core::input::stored_type(lib, &i.ty).ok()?.ty, i.name.clone()))).collect()
}

/// Whether `c`'s code (its open functions' too) offers a place on a device in API `api`.
fn offers(lib: &Library, c: &Component, api: &str) -> bool {
    mr_core::check::placements(lib, c).iter().any(|p| p.api == api && p.unit.is_some())
}

/// A producer by name, with its structure or why none was made.
type Made = (&'static str, Result<BuiltStructure, String>);

struct Chain<'a> {
    lib: &'a Library,
    made: Vec<(&'static str, Component)>,
    inputs: Vec<(TypeId, String)>,
    api: &'static str,
    structure: BuiltStructure,
    nodes: usize,
}

impl Chain<'_> {
    /// Where a value of type `ty` comes from: an input of the structure, else the output of a new
    /// node of the first component (those with code for the reader's API on a device first, then
    /// references; no sampler) whose inputs can all be made.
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
            let (structure, nodes) = (self.structure.clone(), self.nodes);
            if let Some(id) = self.node(name, &c, depth - 1) {
                return Some(format!("{id}.{}", c.outputs.iter().find(|p| p.ty == ty).unwrap().name));
            }
            (self.structure, self.nodes) = (structure, nodes);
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
        self.structure.nodes.push(node_of(&id, name));
        for (from, to) in edges {
            self.structure.edges.push(link(&from, &format!("{id}.{to}")));
        }
        self.structure.edges.extend(again(c, &id));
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

/// What the structures are made of: the output showing the hits the place is read from (named as
/// the reader's port), the API on the device.
struct Base {
    shown: String,
    api: &'static str,
}

/// Every component producing hits that gives the place and has code for the GPU, with the structure
/// putting it where `base`'s producer stands, its hits shown beside the picture, or why none can
/// be made.
fn structures(lib: &Library) -> (Base, Vec<Made>) {
    let (g, (reader, port)) = base(lib);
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
            let mut chain = Chain { lib, made: made.clone(), inputs: inputs.clone(), api, structure: kept.clone(), nodes: 0 };
            let made = (|| {
                let mut edges = vec![];
                for p in &c.inputs {
                    edges.push((chain.source(p.ty, DEPTH).ok_or(format!("nothing makes its input `{}`", p.name))?, p.name));
                }
                let structure = &mut chain.structure;
                structure.nodes.push(NodeSpec { unit: Some(unit.clone()), ..node_of("producer", name) });
                for (from, to) in edges {
                    structure.edges.push(link(&from, &format!("producer.{to}")));
                }
                structure.edges.extend(again(c, "producer"));
                let out = c.outputs.iter().find(|p| p.ty == hits).unwrap().name;
                let hits_out = format!("producer.{out}");
                structure.edges.push(link(&hits_out, &format!("{reader}.{port}")));
                show(structure, &port, &hits_out);
                unused_left_out(structure);
                Ok::<_, String>(chain.structure)
            })();
            (*name, made)
        })
        .collect();
    (Base { shown: port, api }, each)
}

/// The differences between two APIs the producer's own records allow its output `output`: per
/// kind, the largest steps on `api` and on any other together, each being off its reference by its
/// own (`None`: a kind not counted in steps).
fn stated(producer: &str, output: &str, api: &str) -> Vec<(String, Option<u64>)> {
    let (mut there, here) = (recorded(producer, output, |on| on == api), recorded(producer, output, |on| on != api));
    for (kind, steps) in here {
        match there.iter_mut().find(|a| a.0 == kind) {
            Some(a) => a.1 = a.1.zip(steps).map(|(a, b)| a + b),
            None => there.push((kind, steps)),
        }
    }
    there
}

/// The differences recorded of the producer's output `output` on the APIs `on` takes: per kind,
/// the largest steps.
fn recorded(producer: &str, output: &str, on: impl Fn(&str) -> bool) -> Vec<(String, Option<u64>)> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(mr_core::guard::NODE_SCORES);
    let records = mr_core::guard::Records::load(&path).unwrap().of(producer);
    let mut allowed: Vec<(String, Option<u64>)> = vec![];
    let there = records.scores.iter().filter(|(k, _)| on(mr_core::guard::placement_of(k).split(' ').next().unwrap_or_default()));
    for o in there.flat_map(|(_, r)| r).filter(|o| o.name == output) {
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

/// Each pixel of the frame `ours` whose picture differs from `theirs` where the hits do not
/// differ within `allowed`: (pixel, why). Also how many pixels differ, and how many hits.
fn unexplained(ours: &[StoredOutput], theirs: &[StoredOutput], shown: &str, allowed: &[(String, Option<u64>)]) -> (Vec<(usize, String)>, usize, usize) {
    let of = |name: &str| ours.iter().find(|o| o.0 == name).unwrap_or_else(|| panic!("no output {name}"));
    let their = |name: &str| theirs.iter().find(|o| o.0 == name).unwrap_or_else(|| panic!("the CPU gives no output {name}"));
    let (hits, their_hits) = (of(shown), their(shown));
    let measure = their_hits.2.measure.expect("hits are measured");
    let hw = their_hits.2.words;
    let (mut found, mut pictures, mut hits_differ) = (vec![], 0, 0);
    for o in ours.iter().filter(|o| o.0 != shown) {
        let (_, words, stored) = their(&o.0);
        for (i, (a, b)) in o.1.chunks(stored.words).zip(words.chunks(stored.words)).enumerate() {
            let differences = measure(&hits.1[i * hw..][..hw], &their_hits.1[i * hw..][..hw], their_hits.2.held);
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
fn unused_left_out(g: &mut BuiltStructure) {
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

/// The frames of `g`, or why one failed (`Err(None)`: its devices cannot be opened here, or a
/// node has no code for where it is).
fn frames(g: &BuiltStructure, lib: &Library) -> Result<Vec<Vec<StoredOutput>>, Option<String>> {
    let options = Options { builds: mr_core::Builds::Wait, ..Options::default() };
    let program = compiled(g, lib, options).ok_or(None)?.map_err(|e| Some(format!("not compiled: {}", mr_core::compile::said(&e))))?;
    let mut fed = mr_parts::Fed::with(program, pictured_by_side()).map_err(Some)?;
    (0..FRAMES).map(|_| frame_stored(&mut fed, SIZE).map_err(|f| Some(f.to_string()))).collect()
}

/// `g` with every node on the CPU.
fn on_the_cpu(g: &BuiltStructure) -> BuiltStructure {
    let mut g = g.clone();
    g.topology.units.clear();
    for n in &mut g.nodes {
        (n.unit, n.api, n.on) = (None, None, vec![]);
    }
    g
}

#[test]
fn every_producer_of_the_place_on_the_gpu_gives_the_picture_it_gives_on_the_cpu() {
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let (base, each) = structures(&lib);
    let (mut said, mut ran, mut failed) = (vec![], 0, vec![]);
    for (name, g) in each {
        let g = match g {
            Ok(g) => g,
            Err(e) => {
                said.push(format!("{name}: not made: {e}"));
                continue;
            }
        };
        let there = match frames(&g, &lib) {
            Ok(frames) => frames,
            Err(None) => {
                eprintln!("SKIPPED: {name}: its devices cannot be opened here");
                continue;
            }
            // Refusing the world's inputs openly (outside the region it states) is not shown
            // here, saying why; nor is a structure not compiled.
            Err(Some(e)) if e.starts_with("not compiled") || (e.starts_with("producer") && e.contains("refused:")) => {
                said.push(format!("{name}: not shown: {e}"));
                continue;
            }
            Err(Some(e)) => panic!("{name}: {e}"),
        };
        ran += 1;
        let here = match frames(&on_the_cpu(&g), &lib) {
            Ok(frames) => frames,
            Err(why) => {
                said.push(format!("{name}: runs on the GPU alone: {}", why.unwrap_or_default()));
                continue;
            }
        };
        let allowed = stated(name, &base.shown, base.api);
        let mut counts = vec![];
        for (frame, (ours, theirs)) in there.iter().zip(&here).enumerate() {
            let (found, pictures, hits) = unexplained(ours, theirs, &base.shown, &allowed);
            let at = |i: usize| format!("pixel ({}, {})", i % SIZE[0] as usize, i / SIZE[0] as usize);
            counts.push(format!("frame {frame}: {pictures} pixels differ, {hits} hits, {} not within its records", found.len()));
            failed.extend(found.iter().map(|(i, why)| format!("{name} frame {frame} {}: the picture differs from the CPU's; {why}", at(*i))));
        }
        said.push(format!("{name}: {} (allowed {allowed:?})", counts.join("; ")));
    }
    println!("{}", said.join("\n"));
    assert!(ran >= 1, "none ran");
    assert!(failed.is_empty(), "pixels differing where the hits do not explain it:\n{}", failed.join("\n"));
}
