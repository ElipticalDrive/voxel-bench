//! Features requested by knobs of an input node (`input view : Vec<Sight<0>> shine=1`), held in the
//! type of the edge carrying the value (`mr_core::Parts::stated`): the planted type `Sight`
//! states the parts `shine` and `gleam`, each set held its own Rust type (`Sight<B>`, B the
//! bits held). A reader of it (`vglint`, the planted `planted::glint` with an input `view`
//! reading both) is made with the features its view holds, on the CPU apart and fused and on
//! the GPU, the output saying what the view leaves out; the built source without a feature
//! holds none of its work. A passer carries the set forward; two
//! views of different sets give two nodes built differently; a node whose inputs of one type
//! hold different sets is refused, and so is a view requesting what none of its readers reads.
use mr_testing::{recorded, unopened};
use std::sync::OnceLock;

use mr_core::{
    Access, ApiType, Builds, Category, Component, Domain, DynNode, Extent, Feature, FnDecl, Graph, Io,
    Kind, Knobs, Library, Options, Out, Port, Program, Read, Stored, Value, Write,
};
use mr_parts::planted;
use mr_parts::planted::sight::Sight;

const SIZE: [u32; 2] = [16, 12];
const PIXELS: u32 = SIZE[0] * SIZE[1];
/// The planted kind of information the planted features concern, carried by a list.
const LOOK: Kind = Kind { name: "look", doc: "planted" };
const SHINE: Feature = Feature { name: "shine", doc: "planted", concerns: &[LOOK] };
const GLEAM: Feature = Feature { name: "gleam", doc: "planted", concerns: &[LOOK] };

/// The library's native API and its API holding words, by their facts.
static APIS: OnceLock<(&'static str, &'static str)> = OnceLock::new();

fn apis() -> (&'static str, &'static str) {
    *APIS.get().expect("set by `library`")
}

// ---- The planted types.

fn sight(name: &'static str) -> Port {
    planted::sight::sight(name, apis().0, apis().1)
}

fn list_upload(v: &Value) -> Vec<u32> {
    v.downcast_ref::<Vec<u32>>().expect("a list").clone()
}

fn list_download(w: &[u32], _: Option<Value>) -> Value {
    Box::new(w.to_vec())
}

/// A list of words over the frame (or a size), one `u32` per element, carrying the planted kind.
fn list(name: &'static str) -> Port {
    static TYPES: OnceLock<[ApiType; 1]> = OnceLock::new();
    Port::of::<Vec<u32>>(name)
        .stored(Stored {
            types: TYPES.get_or_init(|| [ApiType { api: apis().1, name: "u32", decls: "" }]),
            ..Stored::new(1, list_upload, list_download)
        })
        .code(apis().0, planted::grid::CODE)
        .category(Category::new("Vec<u32>", "A planted list of words.").carrying(&[LOOK]))
}

/// Words over the frame carrying no kind of information: no feature concerns them.
struct Marks(Vec<u32>);

fn marks(name: &'static str) -> Port {
    static TYPES: OnceLock<[ApiType; 1]> = OnceLock::new();
    let upload = |v: &Value| v.downcast_ref::<Marks>().expect("marks").0.clone();
    let download = |w: &[u32], _: Option<Value>| -> Value { Box::new(Marks(w.to_vec())) };
    Port::of::<Marks>(name)
        .stored(Stored {
            types: TYPES.get_or_init(|| [ApiType { api: apis().1, name: "u32", decls: "" }]),
            ..Stored::new(1, upload, download)
        })
        .code(apis().0, planted::grid::CODE)
}

// ---- The planted components.

fn component(
    inputs: Vec<Port>,
    outputs: Vec<Port>,
    f: FnDecl,
    new: impl Fn(&Knobs) -> Box<dyn DynNode> + Send + Sync + 'static,
    scalar: &'static str,
    wgsl: &'static str,
) -> Component {
    let mut code = vec![];
    if !scalar.is_empty() {
        code.push((apis().0, scalar));
    }
    if !wgsl.is_empty() {
        code.push((apis().1, wgsl));
    }
    Component { inputs, outputs, functions: vec![f], code, ..Component::new("A planted part.", mr_core::node_maker(new)) }
}

const FRAME: Extent = Extent { input: 0, shape: planted::frame };

/// A function over the frame (stated from input 0) reading inputs `reads` at its own index.
fn over_frame(name: &'static str, reads: &[usize]) -> FnDecl {
    FnDecl {
        reads: reads.iter().map(|&input| Read::Input { input, how: Access::AtOwn }).collect(),
        writes: vec![Write::Output { port: 0, how: Out::One }],
        pure: true,
        apis: vec![apis().0, apis().1],
        ..FnDecl::new(name, Domain::Grid(FRAME))
    }
}

struct Size;

impl DynNode for Size {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, SIZE.to_vec());
    }
}

fn once(name: &'static str, reads: &[usize]) -> FnDecl {
    FnDecl {
        reads: reads.iter().map(|&input| Read::Input { input, how: Access::AtAny }).collect(),
        writes: vec![Write::Output { port: 0, how: Out::One }],
        pure: true,
        apis: vec![apis().0],
        ..FnDecl::new(name, Domain::Once)
    }
}

fn size() -> Component {
    component(vec![], vec![list("size")], once("size", &[]), |_| Box::new(Size), "", "")
}

const RAMP: &str = "
fn $self.ramp(px: vec2<u32>, extent: vec2<u32>) -> u32 {
    return ((px.y * extent.x + px.x) * 7u + 3u) % 61u;
}
";

fn ramp() -> Component {
    component(vec![list("size")], vec![list("out")], over_frame("ramp", &[]), |_| Box::new(planted::Ramp), planted::RAMP, RAMP)
}

const GLINT: &str = "
fn $self.glint(px: vec2<u32>, extent: vec2<u32>, x: $type.x,
$with shine
    glow: $type.glow,
$end
$with gleam
    gleam: $type.gleam,
$end
) -> u32 {
    var out = x;
$with shine
    out += 2u * glow;
$end
$with gleam
    out += 100u * gleam;
$end
    return out;
}
";

fn glint_inputs() -> Vec<Port> {
    vec![list("size"), list("x"), list("glow").only_with(SHINE), list("gleam").only_with(GLEAM)]
}

/// `planted::glint` with an input `view` reading both features: made with those its view holds.
fn vglint() -> Component {
    let mut inputs = glint_inputs();
    inputs.push(sight("view").reads("shine").reads("gleam"));
    let f = over_frame("glint", &[1, 2, 3]);
    component(inputs, vec![list("out")], f, planted::glint::new, planted::glint::CODE, GLINT)
}

/// Its input `view` passed on whole, as its output holds it.
struct PassSight(fn(&mut Io));

impl DynNode for PassSight {
    fn call(&mut self, _: usize, io: &mut Io) {
        (self.0)(io)
    }
}

fn pass_as<const B: u32>(io: &mut Io) {
    let v = io.input::<Vec<Sight<B>>>(0).clone();
    io.put(0, v);
}

fn pass_sight() -> Component {
    let new = |k: &Knobs| -> Box<dyn DynNode> {
        let held = u32::from(k.input_holds(0, "shine")) | u32::from(k.input_holds(0, "gleam")) << 1;
        Box::new(PassSight([pass_as::<0>, pass_as::<1>, pass_as::<2>, pass_as::<3>][held as usize]))
    };
    component(vec![sight("view")], vec![sight("view").carries("view")], once("pass", &[0]), new, "", "")
}

/// A node over the frame with two views, reading neither (the ramp's words).
fn two_views() -> Component {
    let new = |_: &Knobs| -> Box<dyn DynNode> { Box::new(planted::Ramp) };
    let inputs = vec![list("size"), sight("a"), sight("b")];
    component(inputs, vec![list("out")], over_frame("ramp", &[]), new, planted::RAMP, RAMP)
}

/// `two_views` whose output's type carries no kind of information `shine` concerns (a
/// diagnostic's): asked nothing.
fn unshining() -> Component {
    let mut c = two_views();
    c.outputs[0] = marks("out");
    c
}

fn library(sources: &recorded::Sources) -> Library {
    let mut lib = recorded::recording(mr_parts::library(), sources, |_| true);
    let api = |native: bool| lib.apis().iter().find(|(_, a)| a.facts.native == native).expect("an API").0;
    APIS.get_or_init(|| (api(true), api(false)));
    lib.components_mut().extend([
        ("size", mr_core::component_maker(size)),
        ("ramp", mr_core::component_maker(ramp)),
        ("vglint", mr_core::component_maker(vglint)),
        ("pass_sight", mr_core::component_maker(pass_sight)),
        ("two_views", mr_core::component_maker(two_views)),
        ("unshining", mr_core::component_maker(unshining)),
    ]);
    lib
}

// ---- Running graphs.

/// Where the nodes run and how the edges between them are marked.
#[derive(Clone, Copy, Debug, PartialEq)]
enum How {
    CpuApart,
    CpuFused,
    GpuApart,
    GpuFused,
}

const HOWS: [How; 4] = [How::CpuApart, How::CpuFused, How::GpuApart, How::GpuFused];

/// `body` as `how` says: the readers of the frame (`ramp`, `glint`, `vglint`) in kernel `gpu`
/// on the GPU, `MARK` replaced by `fuse` or `apart`.
fn text(body: &str, how: How) -> String {
    let gpu = matches!(how, How::GpuApart | How::GpuFused);
    let mark = if matches!(how, How::CpuFused | How::GpuFused) { "fuse" } else { "apart" };
    let mut out = if gpu { "kernel gpu = gpu\n".to_string() } else { String::new() };
    for line in body.lines().map(str::trim) {
        let framed = ["= ramp", "= glint", "= vglint"].iter().any(|c| line.ends_with(c));
        match gpu && line.starts_with("node ") && framed {
            true => out += &format!("{line} in gpu\n"),
            false => out += &format!("{}\n", line.replace("MARK", mark)),
        }
    }
    out
}

fn reasons(e: &[mr_core::Invalid]) -> String {
    e.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; ")
}

/// `text` compiled and its sources built; `None` where a device does not open here.
fn compiled(text: &str) -> Option<(Program, String)> {
    let sources = recorded::Sources::default();
    let g = Graph::parse(text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    match Program::compile_with(&g, &library(&sources), Options { builds: Builds::Wait, ..Options::default() }) {
        Err(e) if unopened(&e) => None,
        Err(e) => panic!("{}\n{text}", reasons(&e)),
        Ok(p) => Some((p, std::mem::take(&mut *sources.lock().unwrap()).join("\n"))),
    }
}

fn refused(text: &str) -> String {
    let g = Graph::parse(text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    reasons(&Program::compile_with(&g, &library(&Default::default()), Options::default()).err().expect("refused"))
}

/// Each output's words of one frame, by name.
fn frame(p: &mut Program) -> Vec<(String, Vec<u32>)> {
    let mut out: Vec<_> = p.next_values().unwrap_or_else(|e| panic!("{e}")).into_iter().map(|o| (o.name, o.words.to_vec())).collect();
    out.sort();
    out
}

/// The parts the edge shown `edge` holds.
fn holds(p: &Program, edge: &str) -> Vec<&'static str> {
    let edges = p.edges();
    edges.iter().find(|e| e.edge == edge).unwrap_or_else(|| panic!("no edge `{edge}`")).parts.clone()
}

fn expect(shine: u32, gleam: u32) -> Vec<u32> {
    (0..PIXELS).map(|i| (i * 7 + 3) % 61).map(|v| v + 2 * shine * v + 100 * gleam * v).collect()
}

const FED: &str = "node z = size\nnode r = ramp\nedge z.size -> r.size\nedge z.size -> n.size\n\
    edge r.out -> n.x MARK\nedge r.out -> n.glow MARK\nedge r.out -> n.gleam MARK\n";

const WAYS: [(u32, u32); 4] = [(1, 1), (1, 0), (0, 1), (0, 0)];

// ---- The tests.

/// A view requesting both features, either or none gives the frames of what it requests, on the
/// CPU apart and fused and on the GPU, and the output says what the view leaves out; its edge's
/// type holds the features requested; the built source of a feature not requested holds none of
/// its work.
#[test]
fn a_view_requests_the_features_its_reader_is_made_with() {
    for how in HOWS {
        for (shine, gleam) in WAYS {
            let viewed = format!("{FED}input view : Vec<Sight<0>> shine={shine} gleam={gleam}\nnode n = vglint\nedge view -> n.view\noutput n = n.out\n");
            let Some((mut b, sources)) = compiled(&text(&viewed, how)) else {
                eprintln!("{how:?}: no device, skipped");
                continue;
            };
            let said = format!("{how:?} shine={shine} gleam={gleam}");
            assert_eq!(frame(&mut b), [("n".into(), expect(shine, gleam))], "{said}");
            let mut left_out = vec![];
            left_out.extend((gleam == 0).then_some("gleam"));
            left_out.extend((shine == 0).then_some("shine"));
            assert_eq!(b.features()[0].left_out, left_out, "{said}");
            let mut held = vec![];
            held.extend((shine == 1).then_some("shine"));
            held.extend((gleam == 1).then_some("gleam"));
            assert_eq!(holds(&b, "view.value -> n.view"), held, "{said}");
            let on = |f: u32| if f == 1 { "on" } else { "off" };
            match how {
                How::CpuApart => {}
                How::CpuFused => {
                    let module = format!("glint::holds::shine::{}::gleam::{}::", on(shine), on(gleam));
                    assert!(sources.contains(&module), "{said}: not of `{module}`:\n{sources}");
                }
                How::GpuApart | How::GpuFused => {
                    assert_eq!(sources.contains("glow"), shine == 1, "{said}:\n{sources}");
                    assert_eq!(sources.contains("100u * gleam"), gleam == 1, "{said}:\n{sources}");
                }
            }
        }
    }
}

/// Every edge carrying the view holds the set it states, through a node passing it on.
#[test]
fn a_passer_carries_the_features_forward() {
    let body = format!(
        "{FED}input view : Vec<Sight<0>> shine=1\nnode q = pass_sight\nnode n = vglint\nedge view -> q.view\n\
         edge q.view -> n.view\noutput n = n.out\n"
    );
    let Some((mut p, _)) = compiled(&text(&body, How::CpuApart)) else { return };
    assert_eq!(holds(&p, "view.value -> q.view"), ["shine"]);
    assert_eq!(holds(&p, "q.view -> n.view"), ["shine"]);
    assert_eq!(frame(&mut p), [("n".into(), expect(1, 0))]);
}

/// Two views of different sets give two nodes, each built with its view's set; nothing is
/// copied by the compiler.
#[test]
fn two_views_give_two_nodes_built_differently() {
    let body = "node z = size\nnode r = ramp\nnode m = vglint\nnode n = vglint\ninput lit : Vec<Sight<0>> shine=1\n\
        input plain : Vec<Sight<0>>\nedge z.size -> r.size\nedge z.size -> m.size\nedge z.size -> n.size\n\
        edge r.out -> m.x MARK\nedge r.out -> m.glow MARK\nedge r.out -> n.x MARK\nedge r.out -> n.glow MARK\n\
        edge lit -> m.view\nedge plain -> n.view\noutput m = m.out\noutput n = n.out\n";
    for how in HOWS {
        let Some((mut p, _)) = compiled(&text(body, how)) else { continue };
        assert_eq!(frame(&mut p), [("m".into(), expect(1, 0)), ("n".into(), expect(0, 0))], "{how:?}");
        assert!(p.edges().iter().all(|e| !e.edge.contains(" with ")), "{how:?}: a copy made");
    }
}

/// A node whose two inputs of one type hold different sets is refused at the node, with the
/// reason.
#[test]
fn a_node_given_two_sets_of_one_type_is_refused() {
    let body = "node z = size\nnode t = two_views\ninput lit : Vec<Sight<0>> shine=1\ninput plain : Vec<Sight<0>>\n\
        edge z.size -> t.size\nedge lit -> t.a\nedge plain -> t.b\noutput t = t.out\n";
    let e = refused(body);
    assert!(e.contains("t: its inputs of one type hold different sets") && e.contains("`a` holds shine and `b` holds none"), "{e}");
}

/// A view requesting a feature none of its readers reads is refused, with the reason.
#[test]
fn a_view_requesting_what_no_reader_supports_is_refused() {
    let body = "node z = size\nnode t = two_views\ninput v : Vec<Sight<0>> gleam=1\nedge z.size -> t.size\n\
        edge v -> t.a\nedge v -> t.b\noutput t = t.out\n";
    let e = refused(body);
    assert!(e.contains("v: requests `gleam`, which none of its readers supports"), "{e}");
    let g = Graph::parse(body).unwrap();
    let all = Program::compile_with(&g, &library(&Default::default()), Options::default()).err().expect("refused");
    assert!(all.iter().all(|i| i.unfit), "the wiring does not fit, not a fault: {e}");
    let bad = refused("node z = size\nnode n = vglint\ninput v : Vec<Sight<0>> shine=2\nedge v -> n.view\n");
    assert!(bad.contains("knob `shine` requests a feature, 1 (requested) or 0, not 2"), "{bad}");
}

/// Support holds per output: a view requesting a feature that one of its readers supports (`n`)
/// and another, further in (`t`, behind the passer `q`, reading nothing), does not, is refused at
/// the output `t`, naming the edges into the reader where support is lost (the passer `q` carries
/// the view on, so the loss is at `t`), though `n` supports it.
#[test]
fn a_request_an_inner_edge_cannot_support_is_refused_naming_it() {
    let body = "node z = size\nnode r = ramp\nnode n = vglint\nnode q = pass_sight\nnode t = two_views\n\
        input v : Vec<Sight<0>> shine=1\nedge z.size -> r.size\nedge z.size -> n.size\nedge z.size -> t.size\n\
        edge r.out -> n.x\nedge r.out -> n.glow\nedge v -> n.view\nedge v -> q.view\nedge q.view -> t.a\n\
        edge q.view -> t.b\noutput n = n.out\noutput t = t.out\n";
    let e = refused(body);
    assert!(e.contains("t: its view `v` requests `shine`, which this output does not support"), "{e}");
    assert!(e.contains("lost at `q.view -> t.a`, `q.view -> t.b`") && !e.contains("n: "), "{e}");
    let g = Graph::parse(body).unwrap();
    let all = Program::compile_with(&g, &library(&Default::default()), Options::default()).err().expect("refused");
    assert!(all.iter().all(|i| i.unfit), "the wiring does not fit, not a fault: {e}");
}

/// An output whose type carries no kind of information the feature requested concerns (a
/// diagnostic's) is asked nothing: it stands beside a view requesting it, where the same output
/// of a type carrying such a kind is refused (above).
#[test]
fn an_output_of_a_type_no_feature_concerns_is_asked_nothing() {
    let body = "node z = size\nnode r = ramp\nnode n = vglint\nnode q = pass_sight\nnode t = unshining\n\
        input v : Vec<Sight<0>> shine=1\nedge z.size -> r.size\nedge z.size -> n.size\nedge z.size -> t.size\n\
        edge r.out -> n.x\nedge r.out -> n.glow\nedge v -> n.view\nedge v -> q.view\nedge q.view -> t.a\n\
        edge q.view -> t.b\noutput n = n.out\noutput t = t.out\n";
    let g = Graph::parse(body).unwrap();
    let made = Program::compile_with(&g, &library(&Default::default()), Options::default());
    assert!(made.is_ok(), "{:?}", made.err());
}

/// A fact of the fusion rule as it is (`same_grid` in the compiler's fusion): two grids are one
/// when their extents are the same value (one slot), never by equal contents. Two views give two
/// nodes each fusing what it reads on its own grid; but where each view states the grid of what
/// follows it (as the spine's camera takes the frame from its view), two values of equal size
/// are two grids, and a reader over one does not fuse a writer over the other: "the writer ... is
/// not over the same grid". Shown with two sizes of equal contents.
#[test]
fn two_equal_extents_are_two_grids_to_fusion() {
    let views = "node z = size
node r = ramp
node m = vglint
node n = vglint
input lit : Vec<Sight<0>> shine=1
\
        input plain : Vec<Sight<0>>\nedge z.size -> r.size\nedge z.size -> m.size\nedge z.size -> n.size\n\
        edge r.out -> m.x MARK\nedge r.out -> m.glow MARK\nedge r.out -> n.x MARK\nedge r.out -> n.glow MARK\n\
        edge lit -> m.view\nedge plain -> n.view\noutput m = m.out\noutput n = n.out\n";
    let sizes = "node z = size\nnode y = size\nnode r = ramp\nnode n = vglint\ninput plain : Vec<Sight<0>>\n\
        edge z.size -> r.size\nedge y.size -> n.size\nedge r.out -> n.x\nedge plain -> n.view\noutput n = n.out\n";
    for how in [How::CpuFused, How::GpuFused] {
        let Some((p, _)) = compiled(&text(views, how)) else { continue };
        let said = |p: &Program, e: &str| p.edges().iter().find(|x| x.edge == e).map(|x| x.to_string()).unwrap_or_default();
        for e in ["r.out -> m.x", "r.out -> n.x"] {
            assert_eq!(said(&p, e), format!("{e}: fused"), "{how:?}");
        }
        let (p, _) = compiled(&text(sizes, how)).expect("opened once");
        assert!(said(&p, "r.out -> n.x").contains("the writer `r.ramp` is not over the same grid"), "{how:?}: {}", said(&p, "r.out -> n.x"));
    }
}
