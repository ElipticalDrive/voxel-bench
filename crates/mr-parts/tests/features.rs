//! Features at no cost when unused, inferred per output. With planted parts and a planted
//! feature `shine`: a node with an input existing only with it, a node carrying its input's
//! features and one not, a node with an output (and so a function) existing only with it. Two
//! outputs of one graph support different sets, traced through the carrying node; a feature
//! asked where no node on the path gives it is refused naming them; left out, the input is not
//! bound (its input node dropped) and the function writing only the output existing with it is
//! never called; an input and an output existing with two features together, natively and on the
//! GPU, are bound and built only with both. A node two outputs ask for a feature both ways is made once per way (a second
//! planted feature `gleam` for more than one), each output equal to the graph showing it alone,
//! a node asked one way shared; holding state, it is refused with the reason. With the
//! library: the spine lit and unlit differ, each equal to the reference renderer given the same
//! output knob, on the CPU and the GPU, and as two outputs of one graph each equal to it alone;
//! a node made again for its open functions has its node's features, a knob set on a copy stays
//! set when an edge is observed, an observed edge whose reader is made once per way is observed
//! once per way;
//! unlit, no built source holds the lit code or the lights, no edge or input node binds them;
//! `multirenderer show` lists each output's supported and left-out features and the copies it
//! reads.
use mr_testing::graph_text;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use mr_core::{
    Access, ApiType, Backend, Bind, Buf, Built, Builds, Calls, Component, Domain, DynNode, Feature, FnDecl, Graph, InputElement, Group,
    Invalid, Io, Library, Options, Out, Plan, Port, Program, Read, Stored, Value, Write,
};
use mr_parts::pipeline::Checked;

const SHINE: Feature = Feature { name: "shine", doc: "planted" };
const GLEAM: Feature = Feature { name: "gleam", doc: "planted" };
const SIZE: [u32; 2] = [64, 40];

/// What a library's planted parts count and its back ends record: one per library, so tests
/// run side by side.
#[derive(Default)]
struct Seen {
    /// Calls of `extra.spark`.
    sparks: AtomicU64,
    /// The sources its back ends built since the last [`Seen::recorded`].
    sources: Mutex<Vec<String>>,
}

impl Seen {
    fn recorded(&self) -> Vec<String> {
        std::mem::take(&mut *self.sources.lock().unwrap())
    }
}

/// A planted value: a list of words.
struct Words(Vec<u32>);

fn upload(v: &Value) -> Vec<u32> {
    v.downcast_ref::<Words>().expect("words").0.clone()
}

fn download(w: &[u32], _: Option<Value>) -> Value {
    Box::new(Words(w.to_vec()))
}

fn words(name: &'static str) -> Port {
    Port::of::<Words>(name).stored(Stored { ..Stored::new(1, upload, download) })
}

fn native(lib: &Library) -> &'static str {
    lib.apis().iter().find(|(_, a)| a.facts.native).expect("a native API").0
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
    Component {
        inputs,
        outputs,
        functions,
        ..Component::new("A planted part.", mr_core::node_maker(new))
    }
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

/// Its input `x`, plus `glow` made with `shine`, plus `gleam` made with `gleam`.
struct Both(bool, bool);
impl DynNode for Both {
    fn call(&mut self, _: usize, io: &mut Io) {
        let glow = if self.0 { first(io, 1) } else { 0 };
        let gleam = if self.1 { first(io, 2) } else { 0 };
        io.put(0, Words(vec![first(io, 0) + glow + gleam]));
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
            io.put(0, Words(vec![first(io, 0)]));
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
    planted(vec![words("x"), words("glow").only_with(SHINE)], vec![words("out")], vec![once("paint", &[0, 1], &[0])], |k| {
        Box::new(Shiny(k.with(SHINE.name)))
    })
}
fn both() -> Component {
    planted(
        vec![words("x"), words("glow").only_with(SHINE), words("gleam").only_with(GLEAM)],
        vec![words("out")],
        vec![once("paint", &[0, 1, 2], &[0])],
        |k| Box::new(Both(k.with(SHINE.name), k.with(GLEAM.name))),
    )
}
/// Shiny, its function also reading and writing its own state.
fn kept() -> Component {
    let mut f = once("paint", &[0, 1], &[0]);
    f.reads.push(Read::State);
    f.writes.push(Write::State);
    f.pure = false;
    planted(vec![words("x"), words("glow").only_with(SHINE)], vec![words("out")], vec![f], |k| Box::new(Shiny(k.with(SHINE.name))))
}
fn pass() -> Component {
    planted(vec![words("x")], vec![words("out").carries("x")], vec![once("pass", &[0], &[0])], |_| Box::new(Same))
}
fn block() -> Component {
    planted(vec![words("x")], vec![words("out")], vec![once("block", &[0], &[0])], |_| Box::new(Same))
}
fn extra(seen: Arc<Seen>) -> Component {
    planted(
        vec![words("x")],
        vec![words("out"), words("sparkle").only_with(SHINE)],
        vec![once("main", &[0], &[0]), once("spark", &[0], &[1])],
        move |_| Box::new(Extra(seen.clone())),
    )
}

fn library(seen: &Arc<Seen>) -> Library {
    let mut lib = recording(seen);
    let spark = seen.clone();
    lib.components_mut().extend([
        ("base", mr_core::component_maker(base)),
        ("shiny", mr_core::component_maker(shiny)),
        ("pass", mr_core::component_maker(pass)),
        ("block", mr_core::component_maker(block)),
        ("extra", mr_core::component_maker(move || extra(spark.clone()))),
        ("both", mr_core::component_maker(both)),
        ("kept", mr_core::component_maker(kept)),
    ]);
    lib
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

fn refused(g: &Graph, lib: &Library) -> String {
    compiled(g, lib).err().expect("refused")
}

/// Each output's first word, by name.
fn frame(p: &mut Program) -> Vec<(String, u32)> {
    p.frame().unwrap().into_iter().map(|o| (o.name, o.words.first().copied().unwrap_or(0))).collect()
}

/// Shiny glows from the input `g`; `a` shows it through a carrying node, `b` through one that
/// carries nothing.
const TWO: &str = "input g : Words\nnode base = base\nnode s = shiny\nnode p = pass\nnode q = pass\nnode b = block\n\
    edge base.out -> s.x\nedge g -> s.glow\nedge s.out -> p.x\nedge p.out -> q.x\nedge s.out -> b.x\n";

#[test]
fn two_outputs_of_one_graph_support_different_sets() {
    let seen = Arc::<Seen>::default();
    let lib = library(&seen);
    let mut p = compiled(&parse(&format!("{TWO}output a = q.out\noutput b = b.out\n")), &lib).unwrap();
    let f = p.features().to_vec();
    assert_eq!((f[0].output.as_str(), f[0].supported.clone(), f[0].left_out.clone()), ("a", vec!["shine"], vec![]));
    assert_eq!((f[1].output.as_str(), f[1].supported.clone()), ("b", vec![]));
    assert!(f[1].unsupported.contains(&"shine") && !f[0].unsupported.contains(&"shine"), "{f:?}");
    p.set_input("g", &InputElement::of("Words", &[]), vec![10]).unwrap();
    // `b` supports no `shine`: it reads `s` made without it.
    assert_eq!(frame(&mut p), [("a".to_string(), 11), ("b".to_string(), 1)]);
}

#[test]
fn a_feature_asked_where_unsupported_is_refused_naming_the_path() {
    let seen = Arc::<Seen>::default();
    let lib = library(&seen);
    let e = refused(&parse(&format!("{TWO}output a = q.out\noutput b = b.out shine=0\n")), &lib);
    assert!(e.contains("does not support `shine`") && e.contains("`b.out`, which neither gives nor carries it"), "{e}");
    let e = refused(&parse(&format!("{TWO}output a = q.out glitter=1\n")), &lib);
    assert!(e.contains("does not support `glitter`") && e.contains("`q.out` carries `p.out` carries `s.out`"), "{e}");
    let e = refused(&parse(&format!("{TWO}output a = q.out shine=2\n")), &lib);
    assert!(e.contains("0 (left out) or 1"), "{e}");
}

/// Each output's first word of `text` compiled, its inputs among `given` set.
fn shown(text: &str, given: &[(&str, u32)]) -> (Vec<(String, u32)>, Program) {
    let mut p = compiled(&parse(text), &library(&Arc::default())).unwrap();
    for &(name, v) in given {
        if p.inputs().iter().any(|(n, _)| n == name) {
            p.set_input(name, &InputElement::of("Words", &[]), vec![v]).unwrap();
        }
    }
    (frame(&mut p), p)
}

/// The calls of `p` of function `f` of a copy of node `node` (`node` or `node with...`), sorted.
fn calls_of(p: &Program, node: &str, f: &str) -> Vec<String> {
    let mut calls: Vec<String> =
        p.calls().into_iter().filter(|c| c.ends_with(&format!(".{f}")) && (c.starts_with(&format!("{node}.")) || c.starts_with(&format!("{node} ")))).collect();
    calls.sort();
    calls
}

#[test]
fn a_node_asked_both_ways_is_made_once_per_way_each_output_as_alone() {
    let g = [("g", 10)];
    // `s`, `p` and `q` asked both ways down to the glow's input; `base` one way, shared; `b`
    // (not carrying) reads `s` without it.
    let (both, p) = shown(&format!("{TWO}output a = q.out\noutput c = q.out shine=0\noutput b = b.out\n"), &g);
    assert_eq!(both, [("a".to_string(), 11), ("c".to_string(), 1), ("b".to_string(), 1)]);
    assert_eq!(shown(&format!("{TWO}output a = q.out\n"), &g).0, [("a".to_string(), 11)]);
    assert_eq!(shown(&format!("{TWO}output c = q.out shine=0\n"), &g).0, [("c".to_string(), 1)]);
    assert_eq!(calls_of(&p, "base", "make"), ["base.make"]);
    assert_eq!(calls_of(&p, "s", "paint"), ["s with shine.paint", "s without shine.paint"], "{:?}", p.calls());
    assert_eq!(calls_of(&p, "q", "pass").len(), 2, "{:?}", p.calls());
    let f = p.features();
    assert_eq!((f[0].copies.clone(), f[1].copies.clone()), (vec!["s with shine".into(), "p with shine".into(), "q with shine".into()], vec!["s without shine".into(), "p without shine".into(), "q without shine".into()]));
    assert_eq!(f[2].copies, ["s without shine"]);
    // Asked both ways only at `s`: `p` and `q` made once.
    let (out, p) = shown(&format!("{TWO}output a = q.out shine=0\noutput c = s.out\n"), &g);
    assert_eq!(out, [("a".to_string(), 1), ("c".to_string(), 11)]);
    assert_eq!(calls_of(&p, "s", "paint").len(), 2);
    assert_eq!(calls_of(&p, "q", "pass"), ["q.pass"]);
}

/// `x` carries no `shine` and reads `s`; `a` reaches `s` only through `x`, `b` shows `s` with it:
/// `x` reads the copy of `s` made without it, whichever output comes first.
#[test]
fn a_node_not_carrying_a_feature_reads_its_source_made_without_it() {
    let g = "input g : Words\nnode base = base\nnode s = shiny\nnode x = block\nedge base.out -> s.x\nedge g -> s.glow\nedge s.out -> x.x\n";
    let given = [("g", 10)];
    let alone = shown(&format!("{g}output a = x.out\n"), &given).0;
    assert_eq!(alone, [("a".to_string(), 1)]);
    for outputs in ["output a = x.out\noutput b = s.out\n", "output b = s.out\noutput a = x.out\n"] {
        let (out, p) = shown(&format!("{g}{outputs}"), &given);
        let a = out.iter().find(|(o, _)| o == "a").unwrap();
        let b = out.iter().find(|(o, _)| o == "b").unwrap();
        assert_eq!((a, b), (&alone[0], &("b".to_string(), 11)), "{outputs}");
        assert_eq!(calls_of(&p, "s", "paint"), ["s with shine.paint", "s without shine.paint"], "{:?}", p.calls());
        assert_eq!(calls_of(&p, "x", "block"), ["x.block"]);
    }
}

#[test]
fn a_node_holding_state_asked_both_ways_is_refused_with_the_reason() {
    let seen = Arc::<Seen>::default();
    let g = "input g : Words\nnode base = base\nnode k = kept\nnode p = pass\nedge base.out -> k.x\nedge g -> k.glow\nedge k.out -> p.x\n";
    let e = refused(&parse(&format!("{g}output a = p.out\noutput c = p.out shine=0\n")), &library(&seen));
    assert!(e.contains("k: holds state, and output `a` asks it with `shine` while output `c` asks it without"), "{e}");
    assert!(e.contains("two copies of a state are not what the graph says; split the graph") && !e.contains("p:"), "{e}");
    // Asked one way, it is made once.
    let (out, _) = shown(&format!("{g}output a = p.out\noutput c = p.out\n"), &[("g", 10)]);
    assert_eq!(out, [("a".to_string(), 11), ("c".to_string(), 11)]);
}

#[test]
fn two_features_over_four_outputs_make_a_copy_per_distinct_set() {
    let g = "input g : Words\ninput h : Words\nnode base = base\nnode s = both\nnode p = pass\n\
        edge base.out -> s.x\nedge g -> s.glow\nedge h -> s.gleam\nedge s.out -> p.x\n";
    let given = [("g", 10), ("h", 300)];
    let outputs = [("a", "", 311), ("b", " shine=0", 301), ("c", " gleam=0", 11), ("d", " gleam=1 shine=1", 311)];
    let text: String = outputs.iter().map(|(o, k, _)| format!("output {o} = p.out{k}\n")).collect();
    let (out, p) = shown(&format!("{g}{text}"), &given);
    for ((o, k, v), got) in outputs.iter().zip(&out) {
        assert_eq!(got, &(o.to_string(), *v));
        assert_eq!(shown(&format!("{g}output {o} = p.out{k}\n"), &given).0, [(o.to_string(), *v)]);
    }
    assert_eq!(
        calls_of(&p, "s", "paint"),
        ["s with gleam without shine.paint", "s with gleam, shine.paint", "s with shine without gleam.paint"],
        "{:?}",
        p.calls()
    );
    assert_eq!(calls_of(&p, "base", "make").len(), 1);
    assert_eq!(p.features()[0].copies, p.features()[3].copies);
}

#[test]
fn left_out_its_input_is_not_bound() {
    let seen = Arc::<Seen>::default();
    let lib = library(&seen);
    let mut p = compiled(&parse(&format!("{TWO}output a = q.out shine=0\noutput b = b.out\n")), &lib).unwrap();
    assert_eq!(p.features()[0].left_out, ["shine"]);
    assert!(p.inputs().is_empty(), "the glow's input node is dropped: {:?}", p.inputs());
    assert!(p.edges().iter().all(|e| !e.edge.contains("glow")), "{:?}", p.edges().iter().map(|e| &e.edge).collect::<Vec<_>>());
    assert_eq!(frame(&mut p), [("a".to_string(), 1), ("b".to_string(), 1)]);
}

#[test]
fn a_function_existing_only_with_a_feature_is_called_only_with_it() {
    let seen = Arc::<Seen>::default();
    let lib = library(&seen);
    let g = "node base = base\nnode e = extra\nedge base.out -> e.x\n";
    for (outputs, sparks) in [("output o = e.out\n", false), ("output o = e.out\noutput s = e.sparkle\n", true)] {
        seen.sparks.store(0, Ordering::Relaxed);
        let mut p = compiled(&parse(&format!("{g}{outputs}")), &lib).unwrap();
        let mut ran = 0;
        let frames: Vec<_> = (0..3)
            .map(|_| {
                let f = frame(&mut p);
                ran += p.ran().iter().filter(|c| *c == "e.spark").count() as u64;
                f
            })
            .collect();
        assert_eq!(p.calls().contains(&"e.spark".to_string()), sparks, "{:?}", p.calls());
        // Called each time it runs (once: the frames after the first read what it read).
        assert_eq!(seen.sparks.load(Ordering::Relaxed), ran);
        assert_eq!(ran > 0, sparks);
        assert_eq!(frames[2][0], ("o".to_string(), 1));
        if sparks {
            assert_eq!(frames[2][1], ("s".to_string(), 100));
        }
    }
    let e = refused(&parse(&format!("{g}output s = e.sparkle shine=0\n")), &lib);
    assert!(e.contains("exists only with `shine`") && e.contains("cannot be left out"), "{e}");
    let e = refused(&parse(&format!("{g}node p = pass\nedge e.sparkle -> p.x\noutput o = p.out shine=0\n")), &lib);
    assert!(e.contains("p.x") && e.contains("exists only with `shine`"), "{e}");
}

/// `words` as code of the API holding words sees them, with `decls` for it.
fn held(name: &'static str, decls: &'static str) -> Port {
    static TYPES: OnceLock<[ApiType; 1]> = OnceLock::new();
    let api = holding(&mr_parts::library());
    let mut port = words(name).code(api, decls);
    let stored = port.stored.as_mut().expect("stored");
    stored.types = TYPES.get_or_init(|| [ApiType { api, name: "u32", decls: "" }]);
    port
}

/// An API holding words (no native one).
fn holding(lib: &Library) -> &'static str {
    lib.apis().iter().find(|(_, a)| !a.facts.native).expect("an API holding words").0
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
/// function built and called with both on, and not with one of them or none, natively and on
/// the GPU.
#[test]
fn a_port_existing_with_two_features_is_built_and_bound_only_with_both() {
    let seen = Arc::<Seen>::default();
    let mut lib = library(&seen);
    lib.components_mut().extend([("glimmers", mr_core::component_maker(glimmers)), ("joins", mr_core::component_maker(joins))]);
    let nodes = "input g : Words\ninput h : Words\ninput k : Words\nnode base = base\n";
    let edges = "edge base.out -> e.x\nedge g -> e.glow\nedge h -> e.gleam\nedge k -> e.glimmer\n";
    for (made, device) in [("node e = glimmers\n", "native"), ("kernel words = gpu\nnode e = glimmers in words\n", "gpu")] {
        for (shine, gleam) in [(1, 1), (1, 0), (0, 1), (0, 0)] {
            let at = format!("{device}, shine {shine}, gleam {gleam}");
            let text = format!(
                "{nodes}{made}node j = joins\n{edges}edge e.out -> j.x\nedge e.sparkle -> j.y\n\
                 output o = j.out shine={shine} gleam={gleam}\n"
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
            assert_eq!(frame(&mut p), [("o".to_string(), want)], "{at}");
        }
    }
    // Its value cannot be shown without one of them, nor be needed where it is not.
    let e = refused(&parse(&format!("{nodes}node e = glimmers\n{edges}output s = e.sparkle gleam=0\n")), &lib);
    assert!(e.contains("exists only with `gleam`: it cannot be left out"), "{e}");
    let e = refused(&parse(&format!("{nodes}node e = glimmers\nnode p = pass\n{edges}edge e.sparkle -> p.x\noutput o = p.out gleam=0\n")), &lib);
    assert!(e.contains("exists only with `shine` and `gleam`, and `e` is made without `gleam`"), "{e}");
}

/// Shiny, adding its knob `by` too.
struct Gained(bool, u32);
impl DynNode for Gained {
    fn call(&mut self, _: usize, io: &mut Io) {
        let glow = if self.0 { first(io, 1) } else { 0 };
        io.put(0, Words(vec![first(io, 0) + glow + self.1]));
    }
}

fn gained() -> Component {
    let mut c = shiny();
    c.knobs = vec![mr_core::KnobDecl { name: "by", ..Default::default() }];
    c.new = mr_core::node_maker(|k| Box::new(Gained(k.with(SHINE.name), k.get("by") as u32)));
    c
}

#[test]
fn a_knob_set_on_a_copy_stays_set_when_an_edge_is_observed() {
    let seen = Arc::<Seen>::default();
    let mut lib = library(&seen);
    lib.components_mut().push(("gained", mr_core::component_maker(gained)));
    let text = "input g : Words\nnode base = base\nnode s = gained\nnode p = pass\nnode b = block\n\
        edge base.out -> s.x\nedge g -> s.glow\nedge s.out -> p.x\nedge s.out -> b.x\noutput a = p.out\noutput b = b.out\n";
    let mut p = compiled(&parse(text), &lib).unwrap();
    p.set_input("g", &InputElement::of("Words", &[]), vec![10]).unwrap();
    // Read through `p` with `shine` and through `b` without: made once per way.
    let ids = calls_of(&p, "s", "paint").into_iter().map(|c| c.rsplit_once('.').unwrap().0.to_string()).collect::<Vec<_>>();
    assert_eq!(ids, ["s with shine", "s without shine"]);
    let read = |p: &mut Program, name: &str| frame(p).into_iter().find(|(n, _)| n == name).unwrap().1;
    for (k, id) in ids.iter().enumerate() {
        let (out, plain) = [("a", 11), ("b", 1)][k];
        p.set_knob(id, "by", 5.0).unwrap();
        assert_eq!(read(&mut p, out), plain + 5, "{id}");
        for name in [Some("seen"), None] {
            p.observe(2, name).unwrap();
            assert_eq!(read(&mut p, out), plain + 5, "{id}, observed {name:?}");
            // The knob stands at the value set: set back, the node is made with it.
            p.set_knob(id, "by", 0.0).unwrap();
            assert_eq!(read(&mut p, out), plain, "{id}, observed {name:?}");
            p.set_knob(id, "by", 5.0).unwrap();
        }
        // As one set on a node made once is.
        assert_eq!(p.knobs_set().len(), k + 1);
    }
}

/// An edge whose reader is made once per way is as many edges: each is observed, under the name
/// and what tells its reader's copy apart; made once, under its name alone.
#[test]
fn an_observed_edge_made_once_per_way_is_observed_once_per_way() {
    let seen = Arc::<Seen>::default();
    let lib = library(&seen);
    // `s` (read through `q` with `shine`, through `b` without) and `p` before it.
    let edges = ["b0.out -> p.x", "p.out -> s.x", "g -> s.glow", "s.out -> q.x", "s.out -> b.x"];
    let text = |observe: Option<usize>| {
        let mut t = "input g : Words\nnode b0 = base\nnode p = pass\nnode s = shiny\nnode q = pass\nnode b = block\n\
            output a = q.out\noutput b = b.out\n".to_string();
        for (k, e) in edges.iter().enumerate() {
            t += &format!("edge {e}{}\n", if observe == Some(k) { " observe seen" } else { "" });
        }
        t
    };
    let sorted = |p: &mut Program| {
        let mut out = frame(p);
        out.sort();
        out
    };
    let plain = [("a".to_string(), 11), ("b".to_string(), 1)];
    let twice = [("seen with shine", 1), ("seen without shine", 1)];
    for (k, seen) in [&[("seen", 1)][..], &twice, &[("seen", 10)], &[("seen", 11)], &[("seen", 1)]].into_iter().enumerate() {
        let values: Vec<(String, u32)> = plain.iter().cloned().chain(seen.iter().map(|(n, v)| (n.to_string(), *v))).collect();
        let what = edges[k];
        let mut stated = compiled(&parse(&text(Some(k))), &lib).unwrap_or_else(|e| panic!("{what}: {e}"));
        stated.set_input("g", &InputElement::of("Words", &[]), vec![10]).unwrap();
        assert_eq!(sorted(&mut stated), values, "{what}");
        // As observed while it runs, and no longer.
        let mut p = compiled(&parse(&text(None)), &lib).unwrap();
        p.set_input("g", &InputElement::of("Words", &[]), vec![10]).unwrap();
        assert_eq!(sorted(&mut p), plain, "{what}");
        p.observe(k, Some("seen")).unwrap_or_else(|e| panic!("{what}: {e}"));
        assert_eq!(sorted(&mut p), values, "{what}");
        p.observe(k, None).unwrap();
        assert_eq!(sorted(&mut p), plain, "{what}");
    }
    // Another edge or an output of the name is refused as before.
    let e = refused(&parse(&text(Some(1)).replace("g -> s.glow", "g -> s.glow observe a")), &lib);
    assert!(e.contains("observed as `a`, a name another output has"), "{e}");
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
        io.put(0, Words(vec![f(7)]));
    }
}

fn opened(name: &'static str) -> Port {
    Port::of::<Opened>(name).empty(mr_core::Empty { native: || Box::new(std::sync::Arc::new(|_: u32| 0u32) as Opened), code: &[], offers: &[] })
}

fn opens() -> Component {
    let open = |name, port| FnDecl {
        domain: Domain::Open,
        writes: vec![Write::Output { port, how: Out::Callable }],
        ..once(name, &[], &[])
    };
    planted(vec![], vec![opened("sparkle").only_with(SHINE), opened("f")], vec![open("spark", 0), open("plain", 1)], |_| Box::new(Opens))
}

fn asks() -> Component {
    let mut f = once("ask", &[], &[0]);
    f.reads = vec![Read::Input { input: 0, how: Access::Calls }];
    planted(vec![opened("f").asynchronous()], vec![words("out")], vec![f], |_| Box::new(Asks))
}

#[test]
fn open_functions_of_a_node_made_without_a_feature_cross_as_themselves() {
    let seen = Arc::<Seen>::default();
    let mut lib = library(&seen);
    lib.components_mut().extend([("opens", mr_core::component_maker(opens)), ("asks", mr_core::component_maker(asks))]);
    for timing in ["", "late", "gate", "gate gate", "late gate", "async", "async gate"] {
        let text = format!("node o = opens\nnode t = asks\nedge o.f -> t.f {timing}\noutput out = t.out\n");
        let mut p = compiled(&parse(&text), &lib).unwrap_or_else(|e| panic!("{timing}: {e}"));
        let start = std::time::Instant::now();
        let mut got = 0;
        // The empty value gives 0 until a value is there.
        while got == 0 {
            assert!(start.elapsed().as_secs() < 30, "{timing}: nothing came");
            got = frame(&mut p)[0].1;
        }
        assert_eq!(got, 8, "{timing}");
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
    c.inputs = vec![opened("glow").only_with(SHINE)];
    c.functions[1].reads = vec![Read::Input { input: 0, how: Access::Calls }];
    c.new = mr_core::node_maker(|k| Box::new(Tints(k.with(SHINE.name))));
    c
}

/// `asks`, carrying the features of what it calls.
fn asks_carrying() -> Component {
    let mut c = asks();
    c.outputs = vec![words("out").carries("f")];
    c
}

#[test]
fn a_node_made_again_for_its_open_functions_is_made_with_the_features_it_is_made_with() {
    let seen = Arc::<Seen>::default();
    let mut lib = library(&seen);
    lib.components_mut().extend([("opens", mr_core::component_maker(opens)), ("tints", mr_core::component_maker(tints)), ("asks", mr_core::component_maker(asks_carrying))]);
    for (shine, want) in [("", 7 + 1 + 100 * 8), (" shine=0", 7 + 1)] {
        for timing in ["", "late", "gate", "gate gate", "late gate", "async", "async gate"] {
            let text = format!("node o = opens\nnode t = tints\nnode a = asks\nedge o.f -> t.glow\nedge t.f -> a.f {timing}\noutput out = a.out{shine}\n");
            let mut p = compiled(&parse(&text), &lib).unwrap_or_else(|e| panic!("{timing}{shine}: {e}"));
            let start = std::time::Instant::now();
            let mut got = 0;
            // The empty value gives 0 until a value is there.
            while got == 0 {
                assert!(start.elapsed().as_secs() < 30, "{timing}{shine}: nothing came");
                got = frame(&mut p)[0].1;
            }
            assert_eq!(got, want, "{timing}{shine}");
        }
    }
}

// ---- Lighting, with the library: sources recorded by wrapping every API's back end.

struct Recording(Box<dyn Backend>, Arc<Seen>);

impl Backend for Recording {
    fn device_name(&self) -> String {
        self.0.device_name()
    }
    fn offers(&self, plan: &Plan, n: usize, f: usize) -> Result<(), String> {
        self.0.offers(plan, n, f)
    }
    fn can_fuse(&self, plan: &Plan, reader: (usize, usize), writer: (usize, usize)) -> Result<(), String> {
        self.0.can_fuse(plan, reader, writer)
    }
    fn build(&self, plan: &Plan, n: usize, f: usize) -> Result<(Built, Vec<Bind>), Invalid> {
        if let Some(src) = self.0.source(plan, n, f) {
            self.1.sources.lock().unwrap().push(src);
        }
        self.0.build(plan, n, f)
    }
    fn build_note(&self, built: &Built) -> String {
        self.0.build_note(built)
    }
    fn bakes_knobs(&self, plan: &Plan, n: usize) -> bool {
        self.0.bakes_knobs(plan, n)
    }
    fn call(&self, node: &mut dyn DynNode, f: usize, io: &mut Io) {
        self.0.call(node, f, io)
    }
    fn call_built(&self, built: &Built, group: &mut Group) {
        self.0.call_built(built, group)
    }
    fn run(&self, built: &Built, binds: &[Option<&Buf>], calls: Calls<'_>, extent: [u32; 2]) {
        self.0.run(built, binds, calls, extent)
    }
    fn upload(&self, words: &[u32]) -> Buf {
        self.0.upload(words)
    }
    fn alloc(&self, words: usize) -> Buf {
        self.0.alloc(words)
    }
    fn copy(&self, buf: &Buf, words: usize, into: Option<Buf>) -> Buf {
        self.0.copy(buf, words, into)
    }
    fn read(&self, bufs: &[(&Buf, usize)], into: &mut [Vec<u32>]) {
        self.0.read(bufs, into)
    }
}

/// The library, every API's back end recording the sources it builds into `seen`.
fn recording(seen: &Arc<Seen>) -> Library {
    let mut lib = mr_parts::library();
    for (_, api) in lib.apis_mut().iter_mut() {
        let (inner, seen) = (api.open.clone(), seen.clone());
        api.open = mr_core::opener(move |device| Ok(Box::new(Recording(inner(device)?, seen.clone()))));
    }
    lib
}

fn spine(name: &str, lighting: Option<f64>) -> Graph {
    let mut g = parse(&graph_text(name));
    if let Some(v) = lighting {
        g.set_output_knob("image", "lighting", v);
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
    assert!(lit_p.inputs().iter().any(|(n, _)| n == "lighting"));
    assert!(lit_p.edges().iter().any(|e| e.edge.contains(".lights")));
    assert!(unlit_p.inputs().iter().all(|(n, _)| n != "lighting"), "{:?}", unlit_p.inputs());
    assert!(unlit_p.edges().iter().all(|e| !e.edge.contains(".lights")));
    assert_eq!(unlit_p.features()[0].left_out, ["lighting"]);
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

/// The spine with a second output unlit: `shade` made once per way, the rest shared; each output
/// equal to the spine asked that way alone, on the CPU and the GPU.
#[test]
fn the_spine_lit_and_unlit_as_two_outputs_each_equal_it_alone() {
    let seen = Arc::<Seen>::default();
    for name in ["spine.graph", "spine-gpu.graph"] {
        let text = graph_text(name);
        let mut program = match reached(&parse(&format!("{text}output plain = shade.colour lighting=0\n")), &library(&seen), name) {
            Ok(p) => p,
            Err(None) => continue,
            Err(Some(e)) => panic!("{name}: {e}"),
        };
        mr_parts::set_size(&mut program, SIZE).unwrap();
        let mut fed = mr_testing::fed(program);
        let mut out = vec![];
        for _ in 0..2 {
            out = fed.frame().unwrap();
        }
        let (lit, _, _) = rendered(name, None).unwrap();
        let (unlit, _, _) = rendered(name, Some(0.0)).unwrap();
        assert_eq!((out[0].name.as_str(), out[1].name.as_str()), ("image", "plain"));
        assert!(*out[0].words == lit && *out[1].words == unlit && lit != unlit, "{name}");
        if name == "spine.graph" {
            let calls = fed.program.calls();
            assert_eq!(calls.iter().filter(|c| *c == "store.update").count(), 1, "{calls:?}");
            // The walk's open function, compiled into the rays, runs on its own nowhere.
            assert_eq!(calls.iter().filter(|c| *c == "walk.cast").count(), 0, "{calls:?}");
            assert_eq!(calls.iter().filter(|c| c.starts_with("shade with lighting.") || c.starts_with("shade without lighting.")).count(), 2, "{calls:?}");
        }
    }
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
    std::fs::write(&path, format!("{text}output plain = shade.colour lighting=0\noutput hits = prim.hits\n")).unwrap();
    // One node asked both ways is made once per way, `show` naming the copies each output reads.
    let out = Command::new(target.join("verify/multirenderer")).arg("show").arg(&path).arg(format!("--world={}", mr_testing::tests_world())).env_remove("LD_LIBRARY_PATH").output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.status.success(), "{said}{}", String::from_utf8_lossy(&out.stderr));
    assert!(said.contains("# output node image features: supported lighting; left out none; not supported textures; reads the copy `shade with lighting` of a node made once per way it is asked"), "{said}");
    assert!(said.contains("# output node plain features: supported lighting; left out lighting; not supported textures; reads the copy `shade without lighting`"), "{said}");
    assert!(said.contains("# output node hits features: supported none; left out none; not supported lighting, textures\n"), "{said}");
    std::fs::write(&path, format!("{}output hits = prim.hits\n", text.replace("output image = shade.colour", "output image = shade.colour lighting=0"))).unwrap();
    let out = Command::new(target.join("verify/multirenderer")).arg("show").arg(&path).arg(format!("--world={}", mr_testing::tests_world())).env_remove("LD_LIBRARY_PATH").output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.status.success(), "{said}{}", String::from_utf8_lossy(&out.stderr));
    assert!(said.contains("# output node image features: supported lighting; left out lighting"), "{said}");
    assert!(said.contains("# output node hits features: supported none; left out none; not supported lighting"), "{said}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// An isolated renderer (a thread) of the spine lit and of it unlit, side by side, each checked
/// beside it: the reference given each graph's output knobs, both equal to it; unlit, the lights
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
        let inputs: Vec<(String, String)> = g.inputs.iter().map(|i| (i.name.clone(), i.ty.clone())).collect();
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
