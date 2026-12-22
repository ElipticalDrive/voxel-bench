//! Features at no cost when unused, requested by the view. With the library: the spine lit and
//! unlit (its view requesting lighting or not) differ, each equal to the reference renderer given
//! the same view, on the CPU and the GPU; unlit, no built source holds the lit code or the
//! lights, no edge or input node binds them, and the output says lighting left out;
//! `multirenderer show` lists each output's supported and left-out features; every shipped graph
//! supports per output what its views request. With planted parts
//! and the planted features `shine` and `gleam`, requested by a view each featured part reads
//! (`mr_parts::planted::sight`): two outputs of one graph support different sets, traced through
//! a carrying node, one of a type no feature concerns asked nothing (else refused); left out, an input existing only with a feature is not bound (its input node
//! dropped); a function writing only an output existing with a feature is called only with it on,
//! and a reader needing that output of a node made without it is refused
//! naming the edge; a function writing only an output nothing reads is neither built nor called,
//! the feature on or off; an input and an output existing with two features together, natively and on
//! the GPU, are bound and built only with both; open functions of a node made with a feature or
//! without it cross every timing of an edge as themselves, and a node made again for its open
//! functions is made with the features its view requests.
use mr_testing::{graph_text, recorded};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use mr_core::{
    Access, ApiType, Builds, Category, Component, Domain, DynNode, Feature, FnDecl, Graph, InputElement, Io, Kind,
    Library, Options, Out, Port, Program, Read, Stored, Value, Write,
};
use mr_parts::planted;
use mr_parts::pipeline::Checked;

const SIZE: [u32; 2] = [64, 40];

/// What a library's back ends record: one per library, so tests run side by side.
#[derive(Default)]
struct Seen {
    /// The sources its back ends built since the last [`Seen::recorded`].
    sources: recorded::Sources,
    /// Calls of the planted `extra.spark`.
    sparks: AtomicU64,
}

impl Seen {
    fn recorded(&self) -> Vec<String> {
        std::mem::take(&mut *self.sources.lock().unwrap())
    }
}

fn library(seen: &Arc<Seen>) -> Library {
    recorded::recording(mr_parts::library(), &seen.sources, |_| true)
}

fn parse(text: &str) -> Graph {
    Graph::parse(text).unwrap_or_else(|e| panic!("{e}"))
}

fn compiled(g: &Graph, lib: &Library) -> Result<Program, String> {
    Program::compile_with(g, lib, Options { builds: Builds::Wait, ..Options::default() })
        .map_err(|e| e.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; "))
}

/// [`compiled`], or why it cannot be reached here (`Err(None)`, said): a device that cannot be
/// opened or lacks a capability the code declares.
fn reached(g: &Graph, lib: &Library, said: &str) -> Result<Program, Option<String>> {
    match Program::compile_with(g, lib, Options { builds: Builds::Wait, ..Options::default() }) {
        Ok(p) => Ok(p),
        Err(e) if mr_core::compile::unreachable(&e) => {
            eprintln!("SKIPPED {said}: {e:?}");
            Err(None)
        }
        Err(e) => Err(Some(e.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; "))),
    }
}

// ---- Lighting, with the library: sources recorded by wrapping every API's back end.

/// `name` with lighting requested by its view as `lighting` says (`None`: as the file states).
fn spine(name: &str, lighting: Option<f64>) -> Graph {
    let mut g = parse(&graph_text(name));
    if let Some(v) = lighting {
        let view = g.inputs.iter_mut().find(|i| i.name == "view").expect("a view");
        view.fields.retain(|(f, _)| f != "lighting");
        view.fields.push(("lighting".into(), v));
    }
    g
}

/// An image's words, the sources built for it, its program.
type Rendered = (Vec<u32>, Vec<String>, Program);

/// `name` with lighting set (or not), checked against the reference renderer for two frames:
/// the image's words and the sources built; `None` where a device does not open here.
fn rendered(name: &str, lighting: Option<f64>) -> Option<Rendered> {
    let g = spine(name, lighting);
    let seen = Arc::<Seen>::default();
    let program = match reached(&g, &library(&seen), name) {
        Ok(p) => p,
        Err(None) => return None,
        Err(Some(e)) => panic!("{name}: {e}"),
    };
    let sources = seen.recorded();
    let reference = parse(&graph_text("reference.graph"));
    let mut c = Checked::new(mr_testing::fed(program), &g, Some(&reference));
    assert!(c.not_checked.is_none(), "{name}: {:?}", c.not_checked);
    c.set_size(SIZE).unwrap();
    let mut words = vec![];
    for _ in 0..2 {
        words = c.frame().unwrap().remove(0).words.to_vec();
    }
    let check = c.check().unwrap();
    assert!(check.compared.iter().all(|o| o.equal == o.total && o.total > 0), "{name} lighting {lighting:?}: {}", check.said());
    Some((words, sources, c.pipeline.program))
}

#[test]
fn the_spine_lit_and_unlit_each_equal_their_reference_on_cpu_and_gpu() {
    let (lit, lit_src, lit_p) = rendered("spine.graph", None).unwrap();
    let (unlit, unlit_src, unlit_p) = rendered("spine.graph", Some(0.0)).unwrap();
    assert_ne!(lit, unlit, "lit and unlit give the same image");
    assert_eq!(rendered("spine.graph", Some(1.0)).unwrap().0, lit);
    // Unlit: nothing binds the lights, no built source holds the lit code.
    assert!(lit_p.inputs().iter().any(|(n, _)| n == "world.lighting.sky"));
    assert!(lit_p.edges().iter().any(|e| e.edge.contains(".lights")));
    assert!(unlit_p.inputs().iter().all(|(n, _)| !n.starts_with("world.lighting")), "{:?}", unlit_p.inputs());
    assert!(unlit_p.edges().iter().all(|e| !e.edge.contains(".lights")));
    assert_eq!((lit_p.features()[0].left_out.clone(), unlit_p.features()[0].left_out.clone()), (vec![], vec!["lighting"]));
    assert!(lit_src.iter().any(|s| s.contains("::lighting::on::")), "the lit code built: {lit_src:?}");
    // Beside the module of the code made without lighting, nothing names the lights.
    let unlit_only = |s: &String| !s.contains("::lighting::on::") && !s.replace("::lighting::off::", "").contains("ights");
    assert!(!unlit_src.is_empty() && unlit_src.iter().all(unlit_only), "{unlit_src:?}");
    let Some((gpu_lit, gpu_lit_src, _)) = rendered("spine-gpu.graph", None) else { return };
    let (gpu_unlit, gpu_unlit_src, _) = rendered("spine-gpu.graph", Some(0.0)).unwrap();
    assert_eq!((gpu_lit, gpu_unlit), (lit, unlit), "GPU = CPU");
    assert!(gpu_lit_src.iter().any(|s| s.contains("ights")), "the lights in the lit shader");
    assert!(!gpu_unlit_src.is_empty() && gpu_unlit_src.iter().all(|s| !s.contains("ights")), "{gpu_unlit_src:?}");
}

/// `multirenderer show` lists each output's supported and left-out features; built in the
/// target directory the boundary tests build it in.
#[test]
fn show_lists_each_outputs_features() {
    let target = std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/boundary/build"));
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let built = Command::new(std::env::var("CARGO").unwrap_or("cargo".into()))
        .args(["build", "-q", "--bin", "multirenderer", "--profile", "verify", "--target-dir"])
        .arg(&target)
        .current_dir(root)
        .status()
        .unwrap();
    assert!(built.success());
    let dir = std::env::temp_dir().join(format!("mr-features-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("two.graph");
    let text = graph_text("spine.graph");
    let show = |text: String| {
        std::fs::write(&path, text).unwrap();
        let out = Command::new(target.join("verify/multirenderer")).arg("show").arg(&path).arg(format!("--world={}", mr_testing::tests_world())).env_remove("LD_LIBRARY_PATH").output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(out.status.success(), "{said}{}", String::from_utf8_lossy(&out.stderr));
        said
    };
    let said = show(text.clone());
    assert!(said.contains("# output node image features: supported lighting; left out none; does not apply none; not supported extent, media, mip_levels, textures, transparency\n"), "{said}");
    // The view not requesting lighting: left out; an output beside it supporting none (lit, the
    // hits would be refused: support holds per output).
    let said = show(format!("{}output hits = prim.hits\n", text.replacen(" lighting=1", " lighting=0", 1)));
    assert!(said.contains("# output node image features: supported lighting; left out lighting; does not apply none; not supported extent, media, mip_levels, textures, transparency\n"), "{said}");
    assert!(said.contains("# output node hits features: supported none; left out none; does not apply extent, lighting, media, mip_levels, textures, transparency; not supported none\n"), "{said}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Every shipped graph (`graphs/`) supports, at each of its outputs, every feature its views
/// request (or states that the feature does not apply): support holds per output. Checked by the
/// trace alone, without a device.
#[test]
fn every_shipped_graph_supports_per_output_what_its_views_request() {
    let lib = mr_parts::library();
    let mut names: Vec<String> = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs"))
        .expect("graphs")
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".graph"))
        .collect();
    names.sort();
    assert!(!names.is_empty());
    let refused: Vec<String> = names
        .iter()
        .flat_map(|name| match mr_core::features::apply_with_origins(&mr_testing::graph(name), &lib) {
            Ok((_, _, _, lacking)) => lacking.iter().map(|i| format!("{name}: {i}")).collect(),
            Err(e) => e.iter().map(|i| format!("{name}: {i}")).collect::<Vec<_>>(),
        })
        .collect();
    assert!(refused.is_empty(), "{}", refused.join("\n"));
}

/// A lit graph showing the hits of its rays as a second output beside its picture compiles:
/// support is asked by the edge, and the hits' type carries no kind of information lighting
/// concerns, so the program's reader of that output asks nothing of it.
#[test]
fn a_lit_graph_shows_hits_as_a_second_output() {
    let lib = mr_parts::library();
    let mut g = mr_testing::graph("blocks.graph");
    let hits = mr_core::graph::End { node: "prim".into(), port: "hits".into() };
    g.outputs.push(("hits".into(), hits));
    let (_, supported, _, lacking) = mr_core::features::apply_with_origins(&g, &lib).expect("applied");
    assert!(lacking.is_empty(), "{lacking:?}");
    let image = supported.iter().find(|s| s.output == "image").expect("the picture");
    assert!(image.supported.contains(&"lighting") && image.left_out.is_empty(), "{supported:?}");
}

/// An isolated renderer (a thread) of the spine lit and of it unlit, side by side, each checked
/// beside it: the reference given each graph's view, both equal to it; unlit, the lights
/// it is given are passed over.
#[test]
fn isolated_renderers_lit_and_unlit_are_checked_beside() {
    let graphs = [spine("spine.graph", None), spine("spine.graph", Some(0.0))];
    let renderers: Vec<mr_core::Renderer> = graphs
        .iter()
        .map(|g| {
            let g = g.clone();
            mr_core::Renderer::start("spine", move || compiled(&g, &mr_parts::library()))
        })
        .collect();
    let reference = parse(&graph_text("reference.graph"));
    let given = |g: &Graph| {
        let inputs: Vec<(String, String)> = mr_parts::inputs_of(g);
        let mut v = mr_parts::sized(g, SIZE).unwrap();
        v.extend(mr_testing::feeder(&inputs).values());
        v
    };
    let asked: Vec<(&dyn mr_core::Isolated, &Graph, Vec<mr_core::InputValue>)> =
        renderers.iter().zip(&graphs).map(|(r, g)| (r as &dyn mr_core::Isolated, g, given(g))).collect();
    let shown = mr_parts::pipeline::side_by_side(&asked, Some(&reference));
    let mut images = vec![];
    for (s, lit) in shown.iter().zip(["lit", "unlit"]) {
        let check = s.check.as_ref().expect("on").as_ref().unwrap_or_else(|e| panic!("{lit}: {e}"));
        assert!(check.frames == 1 && check.compared.iter().all(|o| o.equal == o.total && o.total > 0), "{lit}: {}", check.said());
        images.push(s.outputs.as_ref().unwrap()[0].words.clone());
    }
    assert_ne!(images[0], images[1]);
}

// ---- Planted parts and the planted features `shine` and `gleam`, requested by a view
// (`input v : Vec<Sight<0>> shine=1`, `mr_parts::planted::sight`) each featured part reads.

/// The planted kind of information the planted features concern, carried by [`Words`].
const LOOK: Kind = Kind { name: "look", doc: "planted" };
const SHINE: Feature = Feature { name: "shine", doc: "planted", concerns: &[LOOK] };
const GLEAM: Feature = Feature { name: "gleam", doc: "planted", concerns: &[LOOK] };

/// A planted value: a list of words.
struct Words(Vec<u32>);

fn upload(v: &Value) -> Vec<u32> {
    v.downcast_ref::<Words>().expect("words").0.clone()
}

fn download(w: &[u32], _: Option<Value>) -> Value {
    Box::new(Words(w.to_vec()))
}

fn words(name: &'static str) -> Port {
    let category = Category::new("Words", "A planted list of words.").carrying(&[LOOK]);
    Port::of::<Words>(name).stored(Stored { ..Stored::new(1, upload, download) }).category(category)
}

/// A planted value carrying no kind of information: a list of words no feature concerns.
struct Marks(Vec<u32>);

fn marks(name: &'static str) -> Port {
    let upload = |v: &Value| v.downcast_ref::<Marks>().expect("marks").0.clone();
    let download = |w: &[u32], _: Option<Value>| -> Value { Box::new(Marks(w.to_vec())) };
    Port::of::<Marks>(name).stored(Stored { ..Stored::new(1, upload, download) })
}

fn native(lib: &Library) -> &'static str {
    lib.apis().iter().find(|(_, a)| a.facts.native).expect("a native API").0
}

/// An API holding words (no native one).
fn holding(lib: &Library) -> &'static str {
    lib.apis().iter().find(|(_, a)| !a.facts.native).expect("an API holding words").0
}

/// The input `view` of a featured part, reading the features `features`.
fn view(features: &[Feature]) -> Port {
    let lib = mr_parts::library();
    let port = planted::sight::sight("view", native(&lib), holding(&lib));
    features.iter().fold(port, |p, f| p.reads(f.name))
}

/// The first word of input `i`, 0 when none.
fn first(io: &Io, i: usize) -> u32 {
    io.input::<Words>(i).0.first().copied().unwrap_or(0)
}

fn once(name: &'static str, reads: &[usize], writes: &[usize]) -> FnDecl {
    FnDecl {
        reads: reads.iter().map(|&input| Read::Input { input, how: Access::AtAny }).collect(),
        writes: writes.iter().map(|&port| Write::Output { port, how: Out::One }).collect(),
        pure: true,
        apis: vec![native(&mr_parts::library())],
        ..FnDecl::new(name, Domain::Once)
    }
}

fn planted(inputs: Vec<Port>, outputs: Vec<Port>, functions: Vec<FnDecl>, new: impl Fn(&mr_core::Knobs) -> Box<dyn DynNode> + Send + Sync + 'static) -> Component {
    Component { inputs, outputs, functions, ..Component::new("A planted part.", mr_core::node_maker(new)) }
}

/// Gives `[1]`.
struct Base;
impl DynNode for Base {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, Words(vec![1]));
    }
}

/// Its input `x`, plus its input `glow` when made with `shine`.
struct Shiny(bool);
impl DynNode for Shiny {
    fn call(&mut self, _: usize, io: &mut Io) {
        let glow = if self.0 { first(io, 1) } else { 0 };
        io.put(0, Words(vec![first(io, 0) + glow]));
    }
}

/// Its input as it is, as marks.
struct Marked;
impl DynNode for Marked {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, Marks(vec![first(io, 0)]));
    }
}

/// Its input as it is.
struct Same;
impl DynNode for Same {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, Words(vec![first(io, 0)]));
    }
}

/// `main`: its input; `spark` (only with `shine`): 100 times it, counted.
struct Extra(Arc<Seen>);
impl DynNode for Extra {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            io.put(0, Marks(vec![first(io, 0)]));
        } else {
            self.0.sparks.fetch_add(1, Ordering::Relaxed);
            io.put(1, Words(vec![100 * first(io, 0)]));
        }
    }
}

fn base() -> Component {
    planted(vec![], vec![words("out")], vec![once("make", &[], &[0])], |_| Box::new(Base))
}
fn shiny() -> Component {
    let inputs = vec![words("x"), words("glow").only_with(SHINE), view(&[SHINE])];
    planted(inputs, vec![words("out")], vec![once("paint", &[0, 1], &[0])], |k| Box::new(Shiny(k.with(SHINE.name))))
}
fn pass() -> Component {
    planted(vec![words("x")], vec![words("out").carries("x")], vec![once("pass", &[0], &[0])], |_| Box::new(Same))
}
fn block() -> Component {
    planted(vec![words("x")], vec![words("out")], vec![once("block", &[0], &[0])], |_| Box::new(Same))
}
/// `block` whose output's type carries no kind of information `shine` concerns: asked nothing.
fn blind() -> Component {
    planted(vec![words("x")], vec![marks("out")], vec![once("block", &[0], &[0])], |_| Box::new(Marked))
}
fn extra(seen: Arc<Seen>) -> Component {
    planted(
        vec![words("x"), view(&[SHINE])],
        vec![marks("out"), words("sparkle").only_with(SHINE)],
        vec![once("main", &[0], &[0]), once("spark", &[0], &[1])],
        move |_| Box::new(Extra(seen.clone())),
    )
}

/// The library with the planted parts, recording into `seen`.
fn planted_library(seen: &Arc<Seen>) -> Library {
    let mut lib = library(seen);
    let sparks = seen.clone();
    lib.components_mut().extend([
        ("base", mr_core::component_maker(base)),
        ("shiny", mr_core::component_maker(shiny)),
        ("pass", mr_core::component_maker(pass)),
        ("block", mr_core::component_maker(block)),
        ("blind", mr_core::component_maker(blind)),
        ("extra", mr_core::component_maker(move || extra(sparks.clone()))),
    ]);
    lib
}

fn refused(g: &Graph, lib: &Library) -> String {
    compiled(g, lib).err().expect("refused")
}

/// Each output's first word, by name.
fn first_words(p: &mut Program) -> Vec<(String, u32)> {
    p.next_values().unwrap().into_iter().map(|o| (o.name, o.words.first().copied().unwrap_or(0))).collect()
}

/// The view `v` requesting `shine` as `shine` says; shiny glows from the input `g`; `a` shows it
/// through a carrying node, `b` through one that carries nothing.
fn two(shine: u32) -> String {
    two_by(shine, "block")
}

/// [`two`], `b` shown through a node of component `blocking`.
fn two_by(shine: u32, blocking: &str) -> String {
    format!(
        "input v : Vec<Sight<0>> shine={shine}\ninput g : Words\nnode base = base\nnode s = shiny\nnode p = pass\n\
         node q = pass\nnode b = {blocking}\nedge v -> s.view\nedge base.out -> s.x\nedge g -> s.glow\nedge s.out -> p.x\n\
         edge p.out -> q.x\nedge s.out -> b.x\noutput a = q.out\noutput b = b.out\n"
    )
}

/// Two outputs of one graph support different sets, traced through the carrying node; one node
/// is made, with the feature its view requests, and both read it. Support is asked by the edge:
/// `b`, of a type carrying the kind of information the feature concerns, not supporting it is
/// refused, naming the edge where support is lost; of a type carrying no such kind it is asked
/// nothing (and supports none).
#[test]
fn two_outputs_of_one_graph_support_different_sets() {
    let lib = planted_library(&Arc::default());
    let e = refused(&parse(&two(1)), &lib);
    assert!(e.contains("b: its view `v` requests `shine`, which this output does not support: support is lost at `s.out -> b.x`"), "{e}");
    let mut p = compiled(&parse(&two_by(1, "blind")), &lib).unwrap();
    let f = p.features().to_vec();
    assert_eq!((f[0].output.as_str(), f[0].supported.clone(), f[0].left_out.clone()), ("a", vec!["shine"], vec![]));
    assert_eq!((f[1].output.as_str(), f[1].supported.clone()), ("b", vec![]));
    assert!(f[1].does_not_apply.contains(&"shine") && !f[1].unsupported.contains(&"shine"), "{f:?}");
    assert!(!f[0].unsupported.contains(&"shine") && !f[0].does_not_apply.contains(&"shine"), "{f:?}");
    p.set_input("g", &InputElement::of("Words", &[]), vec![10]).unwrap();
    assert_eq!(first_words(&mut p), [("a".to_string(), 11), ("b".to_string(), 11)]);
}

/// Every refusal of a graph is gathered before any code of it is made, none hiding another: an
/// output lacking support beside a knob its node does not have, both named, by the gathering
/// alone (which makes no code) as by compiling.
#[test]
fn two_unrelated_faults_are_refused_together() {
    let lib = planted_library(&Arc::default());
    let g = parse(&two(1).replace("node q = pass\n", "node q = pass zz=1\n"));
    let options = Options { builds: Builds::Wait, ..Options::default() };
    let gathered: Vec<String> = Program::refused(&g, &lib, options).iter().map(|e| e.to_string()).collect();
    let e = gathered.join("; ");
    assert!(e.contains("support is lost at `s.out -> b.x`"), "{e}");
    assert!(e.contains("has no knob `zz`"), "{e}");
    assert_eq!(gathered.len(), 2, "{e}");
    assert_eq!(refused(&g, &lib), e);
    assert!(Program::refused(&parse(&two_by(1, "blind")), &lib, options).is_empty());
}

/// A producer's fault (in a part run asynchronously) beside an output lacking support, for each
/// check a producer's part passes: both named, by the gathering alone (which makes no code, no
/// node object of the producer) as by compiling.
#[test]
fn a_producers_fault_is_refused_beside_another() {
    let mut lib = planted_library(&Arc::default());
    // Not native: only what lists it and has code for it fits it.
    let (name, mut nowhere) = mr_testing::unopenable(&lib);
    nowhere.facts.native = false;
    lib.apis_mut().push((name, nowhere));
    lib.components_mut().extend([
        ("opens", mr_core::component_maker(opens)),
        ("asks", mr_core::component_maker(asks)),
        ("tied", mr_core::component_maker(|| tied(Access::Calls, false, None))),
        ("tied_stored", mr_core::component_maker(|| tied(Access::AtAny, false, None))),
        ("tied_requires", mr_core::component_maker(|| tied(Access::Calls, true, None))),
        ("tied_nowhere", mr_core::component_maker(|| tied(Access::Calls, false, Some("unopenable")))),
        ("relay", mr_core::component_maker(|| relay(Access::Calls))),
        ("relay_stored", mr_core::component_maker(|| relay(Access::AtAny))),
    ]);
    let produced = |knobs: &str, edge: &str, plant: &str| {
        format!("node o = opens{knobs}\nnode t = asks\nedge v -> o.view{edge}\nedge o.f -> t.f async\n{plant}output c = t.out\n")
    };
    let options = Options { builds: Builds::Wait, ..Options::default() };
    // Per check (its nodes, edge binding, what is observed, fusion marks; engines opened,
    // placement, order, rounds, offers, an input unconnected, types mismatched: planted in a
    // node `u` of the producer reading `o.f`):
    // the producer's fault (on its node, on the edge into it, in what is planted), what names it
    // and how many refusals there are in all (the lacking support, the fault, what follows it:
    // the input a mismatched edge leaves unbound).
    let (reads, base) = ("node u = tied\nedge o.f -> u.f\n", "node ub = base\nedge ub.out -> u.x\n");
    let faults = [
        (" zz=1", "", String::new(), "o: `opens` has no knob `zz`", 2),
        ("", "\nedge v -> o.view", String::new(), "v.value -> o.view: o.view is already bound", 2),
        ("", " observe c", String::new(), "v.value -> o.view: observed as `c`, a name another output has", 2),
        ("", " fuse", String::new(), "v.value -> o.view: marked `fuse`, and it cannot be: `o` reads it other than at its own index", 2),
        ("", "", format!("{reads}{base}").replace("tied", "tied_nowhere"), "cannot be opened for `unopenable`: planted: no such device", 2),
        ("", "", format!("{reads}{base}").replace("tied", "tied_stored"), "u.f: is read as stored, and what is bound to it is open", 2),
        ("", "", format!("{reads}edge u.out -> u.x\n"), "a cycle with no timing to break it", 2),
        ("", "", format!("{reads}{base}edge u.out -> u.x iterated\n"), "an iterated edge carries a set of items, and u.out", 2),
        ("", "", format!("{reads}{base}").replace("tied", "tied_requires"), "requires `top` of u.f, which its provider does not offer", 2),
        ("", "", reads.to_string(), "u: needs input `x`, which is not connected", 2),
        ("", "", format!("{reads}{base}node w = tied\nedge ub.out -> w.f\nedge ub.out -> w.x\n"), "mismatched types", 3),
        ("", "", format!("{reads}{base}edge u.out -> u.x iterated\nedge u.out -> u.x iterated\n"), "already has an iterated edge", 2),
        ("", "", format!("{reads}{base}node r = relay\nedge o.f -> r.f\nedge r.g -> r.h late\n"), "a self-reference", 2),
        ("", "", format!("{reads}{base}node r = relay\nedge o.f -> r.f\nedge r.g -> r.h gate\n"), "call themselves across gates", 2),
        ("", "", format!("{reads}{base}node r = relay_stored\nedge o.f -> r.f\nedge r.g -> r.h gate\n"), "open functions carried across a gate read", 2),
        ("", "", format!("{reads}{base}kernel k = nowhere\n"), "no device `nowhere` in this run", 2),
        ("", "", format!("{reads}{base}kernel k = cpu,cpu\n"), "device `cpu` given twice", 2),
        ("", "", format!("{reads}{base}kernel k = cpu\nkernel k = cpu\n"), "a second kernel with this name", 2),
        ("", "", format!("{reads}{base}node u2 = tied\nedge o.f -> u2.f\nedge u2.out -> u2.x iterated\n"), "has no value for the first round", 3),
    ];
    for (knobs, edge, plant, named, refusals) in faults {
        let g = parse(&format!("{}{}", two(1), produced(knobs, edge, &plant)));
        let gathered: Vec<String> = Program::refused(&g, &lib, options).iter().map(|e| e.to_string()).collect();
        let e = gathered.join("; ");
        assert!(e.contains("support is lost at `s.out -> b.x`"), "{e}");
        assert!(e.contains(named), "{named}: {e}");
        assert_eq!(gathered.len(), refusals, "{named}: {e}");
        assert_eq!(refused(&g, &lib), e);
    }
    let fine = format!("{}{}", two_by(1, "blind"), produced("", "", ""));
    assert!(Program::refused(&parse(&fine), &lib, options).is_empty());
}

/// The view not requesting `shine`: the output says it left out, the glow's input node is
/// dropped and no edge binds it.
#[test]
fn left_out_its_input_is_not_bound() {
    let lib = planted_library(&Arc::default());
    let mut p = compiled(&parse(&two(0)), &lib).unwrap();
    assert_eq!(p.features()[0].left_out, ["shine"]);
    assert!(p.inputs().iter().all(|(n, _)| n != "g"), "the glow's input node is dropped: {:?}", p.inputs());
    assert!(p.edges().iter().all(|e| !e.edge.contains("glow")), "{:?}", p.edges().iter().map(|e| &e.edge).collect::<Vec<_>>());
    assert_eq!(first_words(&mut p), [("a".to_string(), 1), ("b".to_string(), 1)]);
}

/// A function writing only an output existing with `shine` is called only with it on; a reader
/// needing that output of a node made without it is refused, the reason naming the edge.
#[test]
fn a_function_existing_only_with_a_feature_is_called_only_with_it() {
    let seen = Arc::<Seen>::default();
    let lib = planted_library(&seen);
    let g = |shine: u32| format!("input v : Vec<Sight<0>> shine={shine}\nnode base = base\nnode e = extra\nedge base.out -> e.x\nedge v -> e.view\n");
    let shown = "output o = e.out\noutput s = e.sparkle\n";
    for (shine, outputs, called) in [(0, "output o = e.out\n", false), (1, shown, true)] {
        let at = format!("shine={shine} {outputs}");
        seen.sparks.store(0, Ordering::Relaxed);
        let mut p = compiled(&parse(&format!("{}{outputs}", g(shine))), &lib).unwrap();
        let mut ran = 0;
        let frames: Vec<_> = (0..3)
            .map(|_| {
                let f = first_words(&mut p);
                ran += p.ran().iter().filter(|c| *c == "e.spark").count() as u64;
                f
            })
            .collect();
        assert_eq!(p.calls().contains(&"e.spark".to_string()), called, "{at}: {:?}", p.calls());
        // Called each time it runs (once: the frames after the first read what it read).
        assert_eq!(seen.sparks.load(Ordering::Relaxed), ran, "{at}");
        assert_eq!(ran > 0, called, "{at}");
        assert_eq!(frames[2][0], ("o".to_string(), 1), "{at}");
        if called {
            assert_eq!(frames[2][1], ("s".to_string(), 100), "{at}");
        }
    }
    let e = refused(&parse(&format!("{}node p = pass\nedge e.sparkle -> p.x\noutput o = p.out\n", g(0))), &lib);
    assert!(e.contains("p.x") && e.contains("reads `e.sparkle`, which exists only with `shine`, and `e` is made without `shine`"), "{e}");
}

/// `paint`: its input `x`, plus `glow` made with `shine`, `gleam` made with `gleam`, `glimmer`
/// made with both; `spark` (writing the output existing only with both): 7 times `glimmer`.
struct Glimmers(bool, bool);
impl DynNode for Glimmers {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 1 {
            return io.put(1, Words(vec![7 * first(io, 3)]));
        }
        let mut v = first(io, 0);
        for (i, on) in [(1, self.0), (2, self.1), (3, self.0 && self.1)] {
            v += if on { first(io, i) } else { 0 };
        }
        io.put(0, Words(vec![v]));
    }
}

const GLIMMERS: &str = "
fn $self.paint() -> u32 {
    var v = $any.x(0u);
$with shine
    v += $any.glow(0u);
$end
$with gleam
    v += $any.gleam(0u);
$end
$with shine
$with gleam
    v += $any.glimmer(0u) * GLIMMER_HELD;
$end
$end
    return v;
}
$with shine
$with gleam
fn $self.spark() -> u32 {
    return 7u * $any.glimmer(0u);
}
$end
$end
";

/// `words` as code of the API holding words sees them, with `decls` for it.
fn held(name: &'static str, decls: &'static str) -> Port {
    static TYPES: OnceLock<[ApiType; 1]> = OnceLock::new();
    let api = holding(&mr_parts::library());
    let mut port = words(name).code(api, decls);
    let stored = port.stored.as_mut().expect("stored");
    stored.types = TYPES.get_or_init(|| [ApiType { api, name: "u32", decls: "" }]);
    port
}

fn glimmers() -> Component {
    let lib = mr_parts::library();
    let mut functions = vec![once("paint", &[0, 1, 2, 3], &[0]), once("spark", &[3], &[1])];
    functions.iter_mut().for_each(|f| f.apis.push(holding(&lib)));
    let both = |p: Port| p.only_with(SHINE).only_with(GLEAM);
    let mut c = planted(
        vec![
            held("x", ""),
            held("glow", "").only_with(SHINE),
            held("gleam", "").only_with(GLEAM),
            both(held("glimmer", "const GLIMMER_HELD = 1u;")),
            view(&[SHINE, GLEAM]),
        ],
        vec![held("out", ""), both(held("sparkle", ""))],
        functions,
        |k| Box::new(Glimmers(k.with(SHINE.name), k.with(GLEAM.name))),
    );
    c.code = vec![(holding(&lib), GLIMMERS)];
    c
}

/// Its input `x` plus, where bound, its input `y`.
struct Joins;
impl DynNode for Joins {
    fn call(&mut self, _: usize, io: &mut Io) {
        let y = io.value(1).map_or(0, |_| first(io, 1));
        io.put(0, Words(vec![first(io, 0) + y]));
    }
}

fn joins() -> Component {
    planted(
        vec![words("x"), words("y").optional()],
        vec![words("out").carries("x").carries("y")],
        vec![once("join", &[0, 1], &[0])],
        |_| Box::new(Joins),
    )
}

/// An input and an output existing only with two features together: bound, written and their
/// function built and called with both requested by the view, and not with one of them or none,
/// natively and on the GPU; a reader needing that output of a node made without one is refused.
#[test]
fn a_port_existing_with_two_features_is_built_and_bound_only_with_both() {
    let seen = Arc::<Seen>::default();
    let mut lib = planted_library(&seen);
    lib.components_mut().extend([("glimmers", mr_core::component_maker(glimmers)), ("joins", mr_core::component_maker(joins))]);
    let nodes = |shine: u32, gleam: u32| {
        format!("input v : Vec<Sight<0>> shine={shine} gleam={gleam}\ninput g : Words\ninput h : Words\ninput k : Words\nnode base = base\n")
    };
    let edges = "edge v -> e.view\nedge base.out -> e.x\nedge g -> e.glow\nedge h -> e.gleam\nedge k -> e.glimmer\n";
    for (made, device) in [("node e = glimmers\n", "native"), ("kernel words = gpu\nnode e = glimmers in words\n", "gpu")] {
        for (shine, gleam) in [(1, 1), (1, 0), (0, 1), (0, 0)] {
            let at = format!("{device}, shine {shine}, gleam {gleam}");
            let text = format!(
                "{}{made}node j = joins\n{edges}edge e.out -> j.x\nedge e.sparkle -> j.y\noutput o = j.out\n",
                nodes(shine, gleam)
            );
            let mut p = match reached(&parse(&text), &lib, &at) {
                Ok(p) => p,
                Err(None) => continue,
                Err(Some(e)) => panic!("{at}: {e}"),
            };
            let sources = seen.recorded();
            let both = shine + gleam == 2;
            assert_eq!(p.inputs().iter().any(|(n, _)| n == "k"), both, "{at}: {:?}", p.inputs());
            for port in ["e.glimmer", "e.sparkle"] {
                assert_eq!(p.edges().iter().any(|e| e.edge.contains(port)), both, "{at}: {port}");
            }
            assert_eq!(p.calls().contains(&"e.spark".to_string()), both, "{at}: {:?}", p.calls());
            let shaders: Vec<&String> = sources.iter().filter(|s| s.contains("@compute")).collect();
            assert_eq!(shaders.len(), if device == "gpu" { 1 + usize::from(both) } else { 0 }, "{at}: {sources:?}");
            assert_eq!(shaders.iter().any(|s| s.contains("GLIMMER_HELD")), both && device == "gpu", "{at}");
            for (name, on, v) in [("g", shine == 1, 10), ("h", gleam == 1, 300), ("k", both, 1000)] {
                if on {
                    p.set_input(name, &InputElement::of("Words", &[]), vec![v]).unwrap();
                }
            }
            let want = 1 + 10 * shine + 300 * gleam + if both { 8000 } else { 0 };
            assert_eq!(first_words(&mut p), [("o".to_string(), want)], "{at}");
        }
    }
    let text = format!("{}node e = glimmers\nnode p = pass\n{edges}edge e.sparkle -> p.x\noutput o = p.out\n", nodes(1, 0));
    let e = refused(&parse(&text), &lib);
    assert!(e.contains("exists only with `shine` and `gleam`, and `e` is made without `gleam`"), "{e}");
}

/// An output no edge reads, not shown and not observed: the function writing only it is neither
/// built (no kernel of its own) nor called, its feature requested by the view or not, natively and on the GPU.
#[test]
fn a_function_writing_only_an_output_nothing_reads_is_neither_built_nor_called() {
    let seen = Arc::<Seen>::default();
    let mut lib = planted_library(&seen);
    lib.components_mut().push(("glimmers", mr_core::component_maker(glimmers)));
    for shine in [0, 1] {
        let at = format!("extra, shine {shine}");
        seen.sparks.store(0, Ordering::Relaxed);
        let text = format!(
            "input v : Vec<Sight<0>> shine={shine}\nnode base = base\nnode e = extra\nedge base.out -> e.x\n\
             edge v -> e.view\noutput o = e.out\n"
        );
        let mut p = compiled(&parse(&text), &lib).unwrap();
        for _ in 0..2 {
            assert_eq!(first_words(&mut p), [("o".to_string(), 1)], "{at}");
        }
        assert!(!p.calls().contains(&"e.spark".to_string()), "{at}: {:?}", p.calls());
        assert_eq!(seen.sparks.load(Ordering::Relaxed), 0, "{at}");
    }
    let nodes = "input v : Vec<Sight<0>> shine=1 gleam=1\ninput g : Words\ninput h : Words\ninput k : Words\n\
                 node base = base\n";
    let edges = "edge v -> e.view\nedge base.out -> e.x\nedge g -> e.glow\nedge h -> e.gleam\nedge k -> e.glimmer\n";
    for (made, device) in [("node e = glimmers\n", "native"), ("kernel words = gpu\nnode e = glimmers in words\n", "gpu")] {
        let at = format!("glimmers, {device}");
        let text = format!("{nodes}{made}{edges}output o = e.out\n");
        let mut p = match reached(&parse(&text), &lib, &at) {
            Ok(p) => p,
            Err(None) => continue,
            Err(Some(e)) => panic!("{at}: {e}"),
        };
        let sources = seen.recorded();
        assert!(!p.calls().contains(&"e.spark".to_string()), "{at}: {:?}", p.calls());
        // One kernel on the GPU, `paint`'s: none is built for `spark`.
        let shaders = sources.iter().filter(|s| s.contains("@compute")).count();
        assert_eq!(shaders, usize::from(device == "gpu"), "{at}: {sources:?}");
        for (name, v) in [("g", 10), ("h", 300), ("k", 1000)] {
            p.set_input(name, &InputElement::of("Words", &[]), vec![v]).unwrap();
        }
        assert_eq!(first_words(&mut p), [("o".to_string(), 1311)], "{at}");
    }
}

/// Open functions of a number.
type Opened = std::sync::Arc<dyn Fn(u32) -> u32 + Send + Sync>;

/// `spark` (only with `shine`): 1000 times the number; `plain`: the number and 1.
struct Opens;
impl DynNode for Opens {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            io.put::<Opened>(0, std::sync::Arc::new(|x| 1000 * x));
        } else {
            io.put::<Opened>(1, std::sync::Arc::new(|x| x + 1));
        }
    }
    fn takes_words(&self) -> bool {
        true
    }
    fn take_words(&mut self, _: Vec<Vec<u32>>) {}
}

/// What the open functions it takes give for 7.
struct Asks;
impl DynNode for Asks {
    fn call(&mut self, _: usize, io: &mut Io) {
        let f = io.input::<Opened>(0).clone();
        io.put(0, Marks(vec![f(7)]));
    }
}

fn opened(name: &'static str) -> Port {
    Port::of::<Opened>(name).empty(mr_core::Empty { native: || Box::new(std::sync::Arc::new(|_: u32| 0u32) as Opened), code: &[], offers: &[] })
}

fn opens() -> Component {
    let open = |name, port| FnDecl { domain: Domain::Open, writes: vec![Write::Output { port, how: Out::Callable }], ..once(name, &[], &[]) };
    let outputs = vec![opened("sparkle").only_with(SHINE), opened("f")];
    planted(vec![view(&[SHINE])], outputs, vec![open("spark", 0), open("plain", 1)], |_| Box::new(Opens))
}

fn asks() -> Component {
    let mut f = once("ask", &[], &[0]);
    f.reads = vec![Read::Input { input: 0, how: Access::Calls }];
    planted(vec![opened("f").asynchronous()], vec![marks("out").carries("f")], vec![f], |_| Box::new(Asks))
}

/// Gives `[0]`.
struct Tied;
impl DynNode for Tied {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, Words(vec![0]));
    }
}

/// A planted node reading an open value `f` as `how` says and (as stored) words `x`, giving
/// words `out`; `requires` the optional function `top` of `f` (which no provider offers), its
/// function run where `apis` say.
fn tied(how: Access, requires: bool, apis: Option<&'static str>) -> Component {
    let top = mr_core::TypeFn { name: "top", ..Default::default() };
    let f = if requires { opened("f").type_fn(top).requires("top") } else { opened("f") };
    let mut tie = once("tie", &[], &[0]);
    tie.reads = vec![Read::Input { input: 0, how }, Read::Input { input: 1, how: Access::AtAny }];
    if let Some(api) = apis {
        tie.apis = vec![api];
    }
    let c = planted(vec![f, words("x")], vec![words("out")], vec![tie], |_| Box::new(Tied));
    Component { code: apis.map(|api| (api, "")).into_iter().collect(), ..c }
}

/// A planted node with open inputs `f` and `h`, giving the open value `g`, whose function reads
/// `f` by calling it and `h` as `how` says.
fn relay(how: Access) -> Component {
    let mut g = FnDecl { domain: Domain::Open, writes: vec![Write::Output { port: 0, how: Out::Callable }], ..once("relay", &[], &[]) };
    g.reads = vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how }];
    planted(vec![opened("f"), opened("h")], vec![opened("g")], vec![g], |_| Box::new(Opens))
}

/// The edge timings an open function crosses.
const TIMINGS: [&str; 7] = ["", "late", "gate", "gate gate", "late gate", "async", "async gate"];

/// The first word of output 0 of `p` once one is there (the empty value gives 0 until then).
fn first_given(p: &mut Program, at: &str) -> u32 {
    let start = std::time::Instant::now();
    loop {
        assert!(start.elapsed().as_secs() < 30, "{at}: nothing came");
        let got = first_words(p)[0].1;
        if got != 0 {
            return got;
        }
    }
}

/// Open functions of a node made with a feature or without it cross every timing of an edge
/// as themselves.
#[test]
fn open_functions_of_a_node_made_without_a_feature_cross_as_themselves() {
    let seen = Arc::<Seen>::default();
    let mut lib = planted_library(&seen);
    lib.components_mut().extend([("opens", mr_core::component_maker(opens)), ("asks", mr_core::component_maker(asks))]);
    for shine in [0, 1] {
        for timing in TIMINGS {
            let at = format!("shine={shine} {timing}");
            let text = format!("input v : Vec<Sight<0>> shine={shine}\nnode o = opens\nnode t = asks\nedge v -> o.view\nedge o.f -> t.f {timing}\noutput out = t.out\n");
            let mut p = compiled(&parse(&text), &lib).unwrap_or_else(|e| panic!("{at}: {e}"));
            assert_eq!(first_given(&mut p, &at), 8, "{at}");
        }
    }
}

/// `spark` (only with `shine`): 1000 times the number; `plain`: the number and 1, made with
/// `shine` also 100 times what its input `glow` gives.
struct Tints(bool);
impl DynNode for Tints {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            return io.put::<Opened>(0, std::sync::Arc::new(|x| 1000 * x));
        }
        let glow = self.0.then(|| io.input::<Opened>(0).clone());
        io.put::<Opened>(1, std::sync::Arc::new(move |x| x + 1 + glow.as_ref().map_or(0, |g| 100 * g(x))));
    }
    fn takes_words(&self) -> bool {
        true
    }
    fn take_words(&mut self, _: Vec<Vec<u32>>) {}
}

fn tints() -> Component {
    let mut c = opens();
    c.inputs = vec![opened("glow").only_with(SHINE), view(&[SHINE])];
    c.functions[1].reads = vec![Read::Input { input: 0, how: Access::Calls }];
    c.new = mr_core::node_maker(|k| Box::new(Tints(k.with(SHINE.name))));
    c
}

/// A node made again for its open functions (across a late, gated or asynchronous edge) is
/// made with the features its view requests.
#[test]
fn a_node_made_again_for_its_open_functions_is_made_with_the_features_it_is_made_with() {
    let seen = Arc::<Seen>::default();
    let mut lib = planted_library(&seen);
    lib.components_mut().extend([
        ("opens", mr_core::component_maker(opens)),
        ("tints", mr_core::component_maker(tints)),
        ("asks", mr_core::component_maker(asks)),
    ]);
    for (shine, want) in [(1, 7 + 1 + 100 * 8), (0, 7 + 1)] {
        for timing in TIMINGS {
            let at = format!("shine={shine} {timing}");
            let text = format!(
                "input v : Vec<Sight<0>> shine={shine}\nnode o = opens\nnode t = tints\nnode a = asks\nedge v -> o.view\n\
                 edge v -> t.view\nedge o.f -> t.glow\nedge t.f -> a.f {timing}\noutput out = a.out\n"
            );
            let mut p = compiled(&parse(&text), &lib).unwrap_or_else(|e| panic!("{at}: {e}"));
            assert_eq!(first_given(&mut p, &at), want, "{at}");
        }
    }
}
