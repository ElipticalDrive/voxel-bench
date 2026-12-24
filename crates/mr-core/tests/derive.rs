//! A function stating only its element function and its facts has its dynamic form made by the
//! system (`mr_core::derive`): over a grid, over items and once a frame, its node taken shared
//! or to write its state, inputs read at its own index, at any index, by calling their open
//! functions and optional ones left unconnected. Planted parts over a type of weights whose
//! form caps each weight: each made form's words equal those of its element function called as
//! the built form calls it, per index in order, then put in the form; and the form is applied
//! once per element written, not again by the made form.
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use mr_core::derive::Arg;
use mr_core::{
    Access, ApiDecl, ApiFacts, Backend, Cache, Component, Domain, DynNode, Extent, FnDecl, Form, FormCode, Graph,
    Io, Library, Need, Out, Port, Program, Reach, Read, Stored, Value, Write, derived,
};
use mr_core::structure::Structure;

/// An element of the planted type: a count and a weight.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Weight {
    n: u32,
    w: f32,
}

/// A grid of weights, one per index.
struct Weights(Vec<Weight>);

/// The extent of the grid the parts run over.
struct Size([u32; 2]);

const SIZE: [u32; 2] = [5, 3];
/// The form's cap, its knob's value where nothing sets it.
const CAP: f64 = 4.0;

/// Calls of the form's code, one per element put in the form.
static FORMED: AtomicUsize = AtomicUsize::new(0);

fn cap(e: &mut dyn std::any::Any, knobs: &[f64]) {
    FORMED.fetch_add(1, Ordering::SeqCst);
    let e = e.downcast_mut::<Weight>().expect("a weight");
    e.w = e.w.min(knobs[0] as f32);
}

fn capped(mut e: Weight) -> Weight {
    e.w = e.w.min(CAP as f32);
    e
}

fn weights_port(name: &'static str) -> Port {
    fn upload(v: &Value) -> Vec<u32> {
        v.downcast_ref::<Weights>().unwrap().0.iter().flat_map(|e| [e.n, e.w.to_bits()]).collect()
    }
    fn download(w: &[u32], _: Option<Value>, _: u32) -> Value {
        Box::new(Weights(w.as_chunks::<2>().0.iter().map(|c| Weight { n: c[0], w: f32::from_bits(c[1]) }).collect()))
    }
    fn elements(v: &Value) -> (&dyn std::any::Any, usize) {
        let all = &v.downcast_ref::<Weights>().unwrap().0;
        (all, all.len())
    }
    fn collect(_: [u32; 2], _: [u32; 2], e: Box<dyn std::any::Any>) -> Value {
        Box::new(Weights(*e.downcast::<Vec<Weight>>().unwrap()))
    }
    fn form(v: &mut Value, knobs: &[f64], code: mr_core::NativeForm) {
        v.downcast_mut::<Weights>().unwrap().0.iter_mut().for_each(|e| code(e, knobs));
    }
    Port::of::<Weights>(name).stored(Stored {
        elements: Some(elements),
        collect: Some(collect),
        form: Some(Form { name: "weight", apply: form, knobs: &[("cap", CAP)] }),
        ..Stored::new(2, upload, download)
    })
}

fn size_port(name: &'static str) -> Port {
    fn upload(v: &Value) -> Vec<u32> {
        v.downcast_ref::<Size>().unwrap().0.to_vec()
    }
    fn download(w: &[u32], _: Option<Value>, _: u32) -> Value {
        Box::new(Size([w[0], w[1]]))
    }
    Port::of::<Size>(name).stored(Stored::new(2, upload, download))
}

/// The extent stated by a size's words.
static SHAPE: mr_core::Shape = mr_core::Shape::new(|w| {
    [w[0], w[1]]
});

/// A type of open functions: a weight per count.
trait Lookup {
    fn weight(&self, n: u32) -> f32;
}

type Looked = Arc<dyn Lookup + Send + Sync>;

/// Read by calling it: as its edge type states, the carried value read as its trait object.
impl<'v> Arg<'v> for &'v (dyn Lookup + Send + Sync) {
    type Held = &'v (dyn Lookup + Send + Sync);
    fn hold(value: Option<&'v Value>, _: Access, _: Option<&'v Stored>) -> Self::Held {
        &**value.expect("connected").downcast_ref::<Looked>().expect("a lookup")
    }
    fn at(held: &Self::Held, _: usize) -> Self {
        *held
    }
}

struct Halves;
impl Lookup for Halves {
    fn weight(&self, n: u32) -> f32 {
        0.5 + n as f32 / 8.0
    }
}

/// Planted sources and the open provider: hand calls, not under test.
struct Source(u8);
impl DynNode for Source {
    fn call(&mut self, _: usize, io: &mut Io) {
        match self.0 {
            0 => io.put(0, Size(SIZE)),
            1 => io.put(0, Weights(start())),
            _ => io.put::<Looked>(0, Arc::new(Halves)),
        }
    }
}

/// The source's weights, before their form.
fn start() -> Vec<Weight> {
    (0..SIZE[0] * SIZE[1]).map(|i| Weight { n: i, w: i as f32 * 0.375 - 1.0 }).collect()
}

/// A node over a grid; its scale a knob.
struct Scale(f32);

/// Over a grid: the weight at its index, scaled, looked up and moved by its index; an optional
/// second weight added where connected.
#[inline]
fn scaled(node: &Scale, at: [u32; 2], extent: [u32; 2], e: &Weight, more: Option<&Weight>, look: &(dyn Lookup + Send + Sync)) -> Weight {
    let w = e.w * node.0 * look.weight(e.n) + (at[0] + at[1] * extent[0]) as f32 / 16.0;
    Weight { n: e.n + 1, w: w + more.map_or(0.0, |m| m.w) }
}

/// A node over items, counting the calls it saw.
struct Counter(u32);

/// Over items: each item counted, its weight moved by its place among them.
#[inline]
fn counted(node: &mut Counter, i: u32, count: u32, _: [u32; 2], e: &Weight) -> Weight {
    node.0 += 1;
    Weight { n: e.n * 2 + node.0, w: e.w + (count - i) as f32 * 0.25 }
}

struct Plain;

/// Once a frame: the sum of every weight, read whole.
#[inline]
fn total(_: &Plain, all: &Weights) -> Weight {
    Weight { n: all.0.len() as u32, w: all.0.iter().map(|e| e.w).sum() }
}

/// The nodes of the made forms have no call of their own: called, the test fails.
macro_rules! made_only {
    ($($node:ty),*) => {$(
        impl DynNode for $node {
            fn call(&mut self, _: usize, _: &mut Io) {
                unreachable!("its dynamic form is made by the system")
            }
        }
    )*};
}
made_only!(Scale, Counter, Plain);

fn source(out: Port, f: FnDecl, kind: u8) -> Component {
    Component {
        outputs: vec![out],
        functions: vec![FnDecl { apis: vec!["native"], ..f }],
        ..Component::new("A planted source.", mr_core::node_maker(move |_| Box::new(Source(kind))))
    }
}

fn lib() -> Library {
    let grid = Domain::Grid(Extent { input: 3, shape: &SHAPE });
    let one = |port| vec![Write::Output { port, how: Out::One }];
    let size = move || source(size_port("out"), FnDecl { writes: one(0), pure: false, ..FnDecl::new("size", Domain::Once) }, 0);
    let weights = move || source(weights_port("out"), FnDecl { writes: one(0), pure: false, ..FnDecl::new("weights", Domain::Once) }, 1);
    let lookup = move || {
        let f = FnDecl { writes: vec![Write::Output { port: 0, how: Out::Callable }], pure: false, ..FnDecl::new("lookup", Domain::Open) };
        source(Port::of::<Looked>("out"), f, 2)
    };
    let scale = move || Component {
        inputs: vec![
            weights_port("weights"),
            Port { need: Need::Optional, ..weights_port("more") },
            Port::of::<Looked>("lookup"),
            size_port("size"),
        ],
        outputs: vec![weights_port("out")],
        knobs: vec![mr_core::KnobDecl { name: "scale", default: 1.5, doc: "the scale", ..mr_core::KnobDecl::NONE }],
        functions: vec![FnDecl {
            reads: vec![
                Read::Input { input: 0, how: Access::AtOwn },
                Read::Input { input: 1, how: Access::AtOwn },
                Read::Input { input: 2, how: Access::Calls },
            ],
            writes: one(0),
            apis: vec!["native"],
            dynamic: Some(derived!(scaled)),
            ..FnDecl::new("scaled", grid)
        }],
        ..Component::new("Weights scaled.", mr_core::node_maker(|k| Box::new(Scale(k.get("scale") as f32))))
    };
    let count = move || Component {
        inputs: vec![weights_port("weights")],
        outputs: vec![weights_port("out")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtOwn }, Read::State],
            writes: vec![Write::State, Write::Output { port: 0, how: Out::One }],
            apis: vec!["native"],
            dynamic: Some(derived!(counted)),
            pure: false,
            ..FnDecl::new("counted", Domain::Items { input: 0 })
        }],
        ..Component::new("Weights counted.", mr_core::node_maker(|_| Box::new(Counter(0))))
    };
    let total = move || Component {
        inputs: vec![weights_port("weights")],
        outputs: vec![weights_port("out")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: one(0),
            apis: vec!["native"],
            dynamic: Some(derived!(total)),
            ..FnDecl::new("total", Domain::Once)
        }],
        ..Component::new("Weights summed.", mr_core::node_maker(|_| Box::new(Plain)))
    };
    Library::new(
        vec![
            ("size", mr_core::component_maker(size)),
            ("weights", mr_core::component_maker(weights)),
            ("lookup", mr_core::component_maker(lookup)),
            ("scale", mr_core::component_maker(scale)),
            ("count", mr_core::component_maker(count)),
            ("total", mr_core::component_maker(total)),
        ],
        vec![],
        vec![("native", api())],
    )
}

struct Host;
impl Backend for Host {
    fn call(&self, node: &mut dyn DynNode, f: usize, io: &mut Io) {
        node.call(f, io);
    }
}

fn api() -> ApiDecl {
    ApiDecl {
        facts: ApiFacts { native: true, shader: false, allocates: true, fuses: false, ties: &[], repeats: &[], band: u32::MAX },
        reaches: || vec![Reach { device: "host", host: true }],
        open: mr_core::opener(|_| Ok(Box::new(Host))),
        cache: Cache::None("a test's"),
        forms: &[("weight", FormCode::Native(cap))],
        combines: &[],
    }
}

/// The graph the test runs.
fn built() -> Graph {
    let s = Structure::default();
    program(&s);
    s.graph().unwrap_or_else(|e| panic!("{e}"))
}

fn program(s: &Structure) {
    let size = s.node("size");
    let w = s.node("weights").named("w");
    let look = s.node("lookup").named("look");
    let s_2 = s.node("scale").named("s");
    let c = s.node("count").named("c");
    let t = s.node("total").named("t");
    s_2.read("size", size.out("out"));
    s_2.read("weights", w.out("out"));
    s_2.read("lookup", look.out("out"));
    c.read("weights", w.out("out"));
    t.read("weights", s_2.out("out"));
    s.output(s_2.out("out")).named("scaled");
    s.output(c.out("out")).named("counted");
    s.output(t.out("out")).named("total");
}

fn words(v: &[Weight]) -> Vec<u32> {
    v.iter().flat_map(|e| [e.n, e.w.to_bits()]).collect()
}

#[test]
fn a_made_dynamic_form_equals_its_element_function_called_per_index_and_is_formed_once() {
    let mut p = Program::compile(&built(), &lib()).unwrap_or_else(|e| panic!("{e:?}"));
    FORMED.store(0, Ordering::SeqCst);
    let frame = p.next_values().unwrap();
    let got = |name: &str| frame.iter().find(|o| o.name == name).unwrap_or_else(|| panic!("{name}")).words.to_vec();
    // The element functions called as the built form calls them, each value put in the form.
    let given: Vec<Weight> = start().into_iter().map(capped).collect();
    let mut scaled_ = vec![];
    for y in 0..SIZE[1] {
        for x in 0..SIZE[0] {
            let e = &given[(y * SIZE[0] + x) as usize];
            scaled_.push(capped(scaled(&Scale(1.5), [x, y], SIZE, e, None, &Halves)));
        }
    }
    let mut node = Counter(0);
    let n = given.len() as u32;
    let counted_: Vec<Weight> = (0..n).map(|i| capped(counted(&mut node, i, n, [0, 0], &given[i as usize]))).collect();
    let total_ = vec![capped(total(&Plain, &Weights(scaled_.clone())))];
    assert!(scaled_.iter().any(|e| e.w == CAP as f32) && scaled_.iter().any(|e| e.w < CAP as f32), "the form acts");
    assert_eq!(got("scaled"), words(&scaled_), "over a grid");
    assert_eq!(got("counted"), words(&counted_), "over items, writing state");
    assert_eq!(got("total"), words(&total_), "once a frame");
    // Every element written once put in the form: the source's, the grid's, the items', the sum.
    assert_eq!(FORMED.load(Ordering::SeqCst), 3 * n as usize + 1);
}
