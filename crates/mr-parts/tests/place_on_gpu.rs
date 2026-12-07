//! The place on the face through shading on the GPU, for every producer of hits giving it there:
//! each component with an output of hits giving the place and code for the GPU stands, in the
//! GPU, where the shipped graph reading pictures with its shading on the GPU has its producer;
//! its other inputs are that graph's inputs or its nodes' outputs of their types, else made by
//! components found by their ports' types (those with code for the reader's API on a device first, then references),
//! unused nodes left out. On the world whose pictures differ by side, each frame is compared with
//! the shipped reference graph with its ends: each producer made runs and is checked; how far it
//! differs is shown, not yet held to a measure. Names no component, graph or world: the
//! library's meta, the shipped graphs and the worlds' feeds find them.
use std::any::TypeId;

use mr_core::{Component, Graph, Library, Meaning, Options};
use mr_testing::{compiled, pictured_by_side, references_at_the_ends_of, shipped};

const SIZE: [u32; 2] = [64, 40];
const FRAMES: usize = 2;
const PICTURES: &str = "Arc<Pictures>";
const DEPTH: usize = 3;

/// The shipped graph reading pictures whose node reading the place runs on the GPU, and that
/// node's input of hits (node, port).
fn base(lib: &Library) -> (String, String, Graph, (String, String)) {
    let shipped = shipped();
    let found = shipped.iter().filter(|(_, g)| g.inputs.iter().any(|i| i.ty == PICTURES)).find_map(|(name, g)| {
        let reader = g.nodes.iter().filter(|n| n.kernel.is_some()).find_map(|n| {
            let c = mr_core::parts::component(lib, g, n)?;
            let port = c.inputs.iter().find(|p| p.reads.iter().any(|r| r.0 == "place"))?;
            Some((n.id.clone(), port.name.to_string()))
        })?;
        Some((name.clone(), std::fs::read_to_string(mr_parts::pipeline::shipped("graphs").join(name)).ok()?, g.clone(), reader))
    });
    found.expect("a shipped graph reading pictures with its shading on the GPU")
}

/// The graph's inputs by the type they carry: (type, input name).
fn inputs_by_type(lib: &Library, g: &Graph) -> Vec<(TypeId, String)> {
    g.inputs.iter().filter_map(|i| Some((mr_core::input::stored_type(lib, &i.ty).ok()?.ty, i.name.clone()))).collect()
}

/// Whether `c`'s code (its open functions' too) offers a place on a device in API `api`.
fn offers(lib: &Library, c: &Component, api: &str) -> bool {
    mr_core::check::placements(lib, c).iter().any(|p| p.api == api && p.kernel.is_some())
}

/// A producer by name, with its graph or why none was made.
type Made = (&'static str, Result<Graph, String>);

struct Chain<'a> {
    lib: &'a Library,
    made: Vec<(&'static str, Component)>,
    inputs: Vec<(TypeId, String)>,
    api: &'static str,
    text: String,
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
        found.retain(|(_, c)| mr_core::meta::meaning(self.lib, c) != Some(Meaning::Generator) && !c.inputs.is_empty());
        // A value read on the GPU through its functions needs their code there.
        found.sort_by_key(|(_, c)| (!offers(self.lib, c, self.api), mr_core::meta::meaning(self.lib, c) != Some(Meaning::Reference)));
        for (name, c) in found {
            let (text, nodes) = (self.text.clone(), self.nodes);
            if let Some(id) = self.node(name, &c, depth - 1) {
                return Some(format!("{id}.{}", c.outputs.iter().find(|p| p.ty == ty).unwrap().name));
            }
            (self.text, self.nodes) = (text, nodes);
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
        self.text += &format!("node {id} = {name}\n");
        for (from, to) in edges {
            self.text += &format!("edge {from} -> {id}.{to}\n");
        }
        Some(id)
    }
}

/// Every component producing hits that gives the place and has code for the GPU, with the graph
/// putting it where `base`'s producer stands, or why none can be made.
fn graphs(lib: &Library) -> (String, Graph, Vec<Made>) {
    let (base_name, text, g, (reader, port)) = base(lib);
    let reader_c = mr_core::parts::component(lib, &g, g.nodes.iter().find(|n| n.id == reader).unwrap()).unwrap();
    let hits = reader_c.inputs.iter().find(|p| p.name == port).unwrap().ty;
    let api = mr_core::check::placements(lib, &reader_c).into_iter().find(|p| p.kernel.is_some()).expect("a device").api;
    let made: Vec<(&'static str, Component)> = lib.components().iter().map(|(n, _)| (*n, lib.component(n).expect("made"))).collect();
    let producers: Vec<_> = made
        .iter()
        .filter(|(_, c)| c.outputs.iter().any(|p| p.ty == hits && p.gives.contains(&"place")) && !c.inputs.iter().any(|p| p.ty == hits))
        .filter(|(_, c)| offers(lib, c, api))
        .cloned()
        .collect();
    // The base without the edge into the reader; its nodes' outputs stand first for an input.
    let into = |l: &str| l.starts_with("edge ") && l.trim_end().ends_with(&format!("-> {reader}.{port}"));
    let kept: String = text.lines().filter(|l| !into(l)).map(|l| format!("{l}\n")).collect();
    let mut inputs = inputs_by_type(lib, &g);
    for n in g.nodes.iter().filter(|n| n.id != reader) {
        let c = mr_core::parts::component(lib, &g, n).unwrap();
        inputs.extend(c.outputs.iter().filter(|p| p.ty != hits).map(|p| (p.ty, format!("{}.{}", n.id, p.name))));
    }
    let kernel = g.kernels.first().expect("a kernel").0.clone();
    let each = producers
        .iter()
        .map(|(name, c)| {
            let mut chain = Chain { lib, made: made.clone(), inputs: inputs.clone(), api, text: kept.clone(), nodes: 0 };
            let made = (|| {
                let mut edges = vec![];
                for p in &c.inputs {
                    edges.push((chain.source(p.ty, DEPTH).ok_or(format!("nothing makes its input `{}`", p.name))?, p.name));
                }
                chain.text += &format!("node producer = {name} in {kernel}\n");
                for (from, to) in edges {
                    chain.text += &format!("edge {from} -> producer.{to}\n");
                }
                let out = c.outputs.iter().find(|p| p.ty == hits).unwrap().name;
                chain.text += &format!("edge producer.{out} -> {reader}.{port}\n");
                Graph::parse(&unused_left_out(&chain.text)).map_err(|e| format!("{e}\n{}", chain.text))
            })();
            (*name, made)
        })
        .collect();
    (base_name, g, each)
}

/// `text` without the nodes whose outputs go nowhere (and their edges), until none is left.
fn unused_left_out(text: &str) -> String {
    let mut lines: Vec<&str> = text.lines().collect();
    loop {
        let id = |l: &str| l.strip_prefix("node ").and_then(|l| l.split(' ').next()).map(str::to_string);
        let used = |n: &str| lines.iter().any(|l| l.starts_with(&format!("edge {n}.")) || l.starts_with("output ") && l.contains(&format!("= {n}.")));
        let unused: Vec<String> = lines.iter().filter_map(|l| id(l)).filter(|n| !used(n)).collect();
        if unused.is_empty() {
            return lines.iter().map(|l| format!("{l}\n")).collect();
        }
        let names = |l: &str| l.split(|c: char| !(c.is_alphanumeric() || c == '_')).any(|w| unused.iter().any(|u| u == w));
        lines.retain(|l| !(l.starts_with("node ") || l.starts_with("edge ")) || !names(l));
    }
}

#[test]
fn every_producer_of_the_place_on_the_gpu_is_checked_against_the_reference() {
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let world = pictured_by_side();
    let (base_name, base, each) = graphs(&lib);
    let references = references_at_the_ends_of(&base);
    assert!(!references.is_empty(), "{base_name}: no shipped reference graph has its ends");
    let (mut said, mut ran) = (vec![], 0);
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
                    said.push(format!("{name}: not compiled: {}\n{}", g.nodes.iter().map(|n| format!("{}={}", n.id, n.component)).collect::<Vec<_>>().join(" "), e.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; ")));
                    continue;
                }
            };
            let run = || -> Result<String, String> {
                let fed = mr_parts::Fed::with(program, world)?;
                let mut c = mr_parts::pipeline::Checked::new(fed, &g, Some(r));
                c.set_size(SIZE)?;
                for _ in 0..FRAMES {
                    match c.frame() {
                        Ok(_) => {}
                        // The producer refusing the world's inputs openly (outside the region it
                        // states) is not shown here, saying why.
                        Err(f) if f.at.starts_with("producer") && f.reason.starts_with("refused:") => {
                            return Ok(format!("not shown: {}", f.reason));
                        }
                        Err(f) => return Err(f.to_string()),
                    }
                }
                let check = c.check().ok_or(format!("not checked: {:?}", c.not_checked))?;
                Ok(check.said())
            };
            let run = run().unwrap_or_else(|e| panic!("{name} against {r_name} on {world}: {e}"));
            ran += usize::from(!run.starts_with("not shown"));
            said.push(format!("{name} against {r_name} on {world}: {run}"));
        }
    }
    // How far each differs from the reference is shown, not yet held to a measure.
    println!("{}", said.join("\n"));
    assert!(ran >= 1, "none ran");
}
