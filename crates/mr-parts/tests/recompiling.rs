//! Knobs needing recompilation (`InputKnob::recompiles`): the planted view's `precision`
//! (`planted::sight::PRECISION`) reaches the nodes its value is fed to at compile time. A planted node asking it (`planted::asked`) is
//! made and built differently at two values, on the CPU apart and fused and on the GPU; a change
//! of the value leaves stale exactly the nodes that asked it (`Program::incomplete`); two values
//! reaching one node are refused.
use mr_testing::{recorded, unopened};
use std::sync::OnceLock;

use mr_core::{
    Access, ApiType, Builds, Component, Domain, DynNode, Extent, FnDecl, Graph, Io, KnobDecl, Knobs,
    Library,
    Options, Out, Port, Program, Read, Stored, Value, Write,
};
use mr_parts::planted;
use mr_testing::{built, placed};

const SIZE: [u32; 2] = [16, 12];

/// The library's native API and its API holding words, by their facts.
static APIS: OnceLock<(&'static str, &'static str)> = OnceLock::new();

fn apis() -> (&'static str, &'static str) {
    *APIS.get().expect("set by `library`")
}

fn list_upload(v: &Value) -> Vec<u32> {
    v.downcast_ref::<Vec<u32>>().expect("a list").clone()
}

fn list_download(w: &[u32], _: Option<Value>) -> Value {
    Box::new(w.to_vec())
}

/// A list of words over the frame, one `u32` per element.
fn list(name: &'static str) -> Port {
    static TYPES: OnceLock<[ApiType; 1]> = OnceLock::new();
    Port::of::<Vec<u32>>(name)
        .stored(Stored {
            types: TYPES.get_or_init(|| [ApiType { api: apis().1, name: "u32", decls: "" }]),
            ..Stored::new(1, list_upload, list_download)
        })
        .code(apis().0, planted::grid::CODE)
}

/// A function over the frame (stated by input 0), reading inputs `reads` at its own index.
fn over_frame(name: &'static str, reads: &[usize]) -> FnDecl {
    FnDecl {
        reads: reads.iter().map(|&input| Read::Input { input, how: Access::AtOwn }).collect(),
        writes: vec![Write::Output { port: 0, how: Out::One }],
        pure: true,
        apis: vec![apis().0, apis().1],
        ..FnDecl::new(name, Domain::Grid(Extent { input: 0, shape: planted::frame }))
    }
}

const ASKED: &str = "
fn $self.asked(px: vec2<u32>, extent: vec2<u32>) -> u32 {
    return u32($knob.precision);
}
";

const PLAIN: &str = "
fn $self.plain(px: vec2<u32>, extent: vec2<u32>, x: $type.x) -> u32 {
    return x + 5u;
}
";

struct Size;

impl DynNode for Size {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, SIZE.to_vec());
    }
}

/// The frame's size, once.
fn size() -> Component {
    let f = FnDecl {
        writes: vec![Write::Output { port: 0, how: Out::One }],
        pure: true,
        apis: vec![apis().0],
        ..FnDecl::new("size", Domain::Once)
    };
    let new = |_: &Knobs| -> Box<dyn DynNode> { Box::new(Size) };
    Component { outputs: vec![list("size")], functions: vec![f], ..Component::new("A planted part.", mr_core::node_maker(new)) }
}

fn view(name: &'static str) -> Port {
    planted::sight::sight(name, apis().0, apis().1)
}

fn component(inputs: Vec<Port>, f: FnDecl, new: fn(&Knobs) -> Box<dyn DynNode>, scalar: &'static str, wgsl: &'static str) -> Component {
    let code = vec![(apis().0, scalar), (apis().1, wgsl)];
    Component { inputs, outputs: vec![list("out")], functions: vec![f], code, ..Component::new("A planted part.", mr_core::node_maker(new)) }
}

/// Asks `precision` of its view.
fn asker() -> Component {
    component(vec![list("size"), view("view")], over_frame("asked", &[]), planted::asked::new, planted::asked::CODE, ASKED)
}

/// Adds 5 to its input `x` over the frame, asking no knob: the knob reaches it, a change
/// leaves it current.
fn plain_view() -> Component {
    let new = |_: &Knobs| -> Box<dyn DynNode> { Box::new(planted::asked::Plain) };
    let code = planted::asked::PLAIN;
    component(vec![list("size"), view("view"), list("x")], over_frame("plain", &[2]), new, code, PLAIN)
}

/// Asks `precision` of two views.
fn two_views() -> Component {
    let inputs = vec![list("size"), view("a"), view("b")];
    component(inputs, over_frame("asked", &[]), planted::asked::new, planted::asked::CODE, ASKED)
}

/// [`asker`] with a knob of its own named `name`.
fn owning(name: &'static str) -> Component {
    Component { knobs: vec![KnobDecl { name, ..KnobDecl::NONE }], ..asker() }
}

fn library(sources: &recorded::Sources) -> Library {
    let mut lib = recorded::recording(mr_parts::library(), sources, |_| true);
    let api = |native: bool| lib.apis().iter().find(|(_, a)| a.facts.native == native).expect("an API").0;
    APIS.get_or_init(|| (api(true), api(false)));
    lib.components_mut().extend([
        ("size", mr_core::component_maker(size)),
        ("asker", mr_core::component_maker(asker)),
        ("plain_view", mr_core::component_maker(plain_view)),
        ("two_asking", mr_core::component_maker(two_views)),
        ("owning_precision", mr_core::component_maker(|| owning("precision"))),
        ("owning_other", mr_core::component_maker(|| owning("other"))),
    ]);
    lib
}

/// Where the nodes run and whether the CPU's first frame is their dynamic form or the build.
#[derive(Clone, Copy, Debug, PartialEq)]
enum How {
    CpuApart,
    CpuFused,
    Gpu,
}

fn graph(precision: u32, how: How) -> Graph {
    built(|s| {
        let gpu = (how == How::Gpu).then(|| s.kernel(&["gpu"]));
        let view = s.input("Vec<Sight<0>>").named("view").field("precision", f64::from(precision));
        let z = s.node("size").named("z");
        let a = placed(s.node("asker").named("a"), gpu);
        let p = placed(s.node("plain_view").named("p"), gpu);
        a.read("size", z.out("size"));
        p.read("size", z.out("size"));
        a.read("view", view);
        p.read("view", view);
        p.read("x", a.out("out")).fuse();
        s.output(p.out("out")).named("p");
    })
}

fn reasons(e: &[mr_core::Invalid]) -> String {
    e.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; ")
}

/// `g` compiled and its sources built; `None` where a device does not open here.
fn compiled(g: &Graph, builds: Builds) -> Option<(Program, String)> {
    let sources = recorded::Sources::default();
    match Program::compile_with(g, &library(&sources), Options { builds, ..Options::default() }) {
        Err(e) if unopened(&e) => None,
        Err(e) => panic!("{}\n{g}", reasons(&e)),
        Ok(p) => Some((p, std::mem::take(&mut *sources.lock().unwrap()).join("\n"))),
    }
}

/// Each output's words of one frame, by name.
fn frame(p: &mut Program) -> Vec<(String, Vec<u32>)> {
    let mut out: Vec<_> = p.next_values().unwrap_or_else(|e| panic!("{e}")).into_iter().map(|o| (o.name, o.words.to_vec())).collect();
    out.sort();
    out
}

fn expect(precision: u32) -> Vec<(String, Vec<u32>)> {
    let n = (SIZE[0] * SIZE[1]) as usize;
    vec![("p".into(), vec![precision + 5; n])]
}

/// At two values of `precision` the node asking it gives that value (its reader adds 5), made apart on the CPU and
/// built in the scalar and the WGSL code from `$knob.precision`, whose built sources differ by
/// it; the node not asking it is built the same.
#[test]
fn a_node_asking_a_recompiling_knob_is_built_differently_at_two_values() {
    for how in [How::CpuApart, How::CpuFused, How::Gpu] {
        let builds = if how == How::CpuApart { Builds::Background } else { Builds::Wait };
        for precision in [8, 12] {
            let Some((mut p, sources)) = compiled(&graph(precision, how), builds) else {
                eprintln!("{how:?}: no device, skipped");
                continue;
            };
            let said = format!("{how:?} precision={precision}");
            assert_eq!(frame(&mut p), expect(precision), "{said}");
            let code = match how {
                How::CpuApart => continue,
                How::CpuFused => format!("Asked::<{precision}>::asked"),
                How::Gpu => format!("return u32({precision});"),
            };
            assert!(sources.contains(&code), "{said}: no `{code}` in\n{sources}");
            assert!(!sources.contains("$knob"), "{said}:\n{sources}");
        }
    }
}

/// A change of `precision` leaves stale the node that asked it and no other, also not the one
/// it reaches without asking; at its own value nothing is stale.
#[test]
fn a_change_of_the_knob_leaves_stale_only_the_nodes_asking_it() {
    let Some((p, _)) = compiled(&graph(8, How::CpuApart), Builds::Background) else { return };
    assert_eq!(p.incomplete("precision", 12.0), ["a"]);
    assert!(p.incomplete("precision", 8.0).is_empty());
    assert!(p.incomplete("headroom", 3.0).is_empty(), "nothing asked the headroom");
}

/// Two values of `precision` reaching one node are refused at the node, with both values.
#[test]
fn two_values_reaching_one_node_are_refused() {
    let g = built(|s| {
        let a = s.input("Vec<Sight<0>>").named("a").field("precision", 8);
        let b = s.input("Vec<Sight<0>>").named("b").field("precision", 12);
        let (z, t) = (s.node("size").named("z"), s.node("two_asking").named("t"));
        t.read("size", z.out("size"));
        t.read("a", a);
        t.read("b", b);
        s.output(t.out("out")).named("t");
    });
    let e = reasons(&Program::compile_with(&g, &library(&Default::default()), Options::default()).err().expect("refused"));
    assert!(e.contains("t: two values of the knob `precision` reach it, 8 and 12"), "{e}");
}

/// A recompiling knob reaching a node with a knob of its own of that name is refused at the
/// node, naming the knob, the input it comes by and the component owning the other; of another
/// name it compiles.
#[test]
fn a_recompiling_knob_of_the_name_of_a_nodes_own_knob_is_refused() {
    let compile = |component: &str| {
        let g = built(|s| {
            let view = s.input("Vec<Sight<0>>").named("view").field("precision", 8);
            let (z, o) = (s.node("size").named("z"), s.node(component).named("o"));
            o.read("size", z.out("size"));
            o.read("view", view);
            s.output(o.out("out")).named("o");
        });
        Program::compile_with(&g, &library(&Default::default()), Options::default())
    };
    let e = reasons(&compile("owning_precision").err().expect("refused"));
    let said = "o: the knob `precision` needing recompilation reaches it by its input(s) `view`";
    assert!(e.contains(said) && e.contains("`owning_precision` has a knob `precision` of its own"), "{e}");
    if let Err(e) = compile("owning_other") {
        assert!(unopened(&e), "{}", reasons(&e));
    }
}
