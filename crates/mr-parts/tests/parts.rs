//! Parts of a type given on demand (`mr_core::Parts`), with planted types and parts (node
//! objects and scalar code in `mr_parts::planted::parts`): `One`, a word and the part `twice`;
//! `Two`, a word and the parts `a` and `b`; their providers count the extra work of each part.
//! A structure nobody reads the part in holds and computes none of it: the edges name no part, the
//! provider counts nothing, the built code (the scalar build's Rust, the WGSL) names only the
//! narrow element, and a gate carries the narrow element's bytes. One reader reading it: held
//! exactly on the edges leading there, through a passer, which narrows it again where its own
//! readers read none. A port read with and without it: one value, the provider run once. Of two
//! parts only the one read is computed and held. A part read only with a reader's feature is
//! held only with it on (its view requesting it). The demand crosses late, asynchronous, gated and iterated edges (a
//! value read after the rounds holds the part in every round, or in none), and open functions
//! (compiled into their callers on the GPU); a provider split over two devices joins the
//! element held. Frames are equal on the CPU apart and fused (the scalar build) and on the
//! GPU apart and fused. Where fused, a writer is computed in place in each reader, as the
//! element its slot holds. An edge observed on a running program holds every part from then
//! on: what gives it (a generator, an input, a producer, open functions, a node whose state is
//! the GPU's) and reads it goes on; where making a node anew crashes, in the frame or in any
//! producer, nothing changes anywhere.
use mr_testing::{ports::retain_inputs, recorded, sorted_words};
use mr_core::compile::said;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};

use mr_core::{
    Access, ApiType, Builds, Component, Domain, DynNode, EdgeHow, Extent, Feature, FnDecl,
    BuiltStructure, InputElement, Io,
    Library, Options, Out, Parts, Port, Program, Read, Stored, TypePart, Value, Write,
};
use mr_parts::planted;
use mr_parts::planted::within;
use mr_parts::planted::once;
use mr_parts::planted::parts::{self as p, Elem, One, Two, W};
use mr_core::structure::{Edge, Gate, Node, NodeSpec, Structure};
use mr_testing::{built, node_mut, on_gpu};

const SIZE: [u32; 2] = [16, 12];
const PIXELS: u64 = (SIZE[0] * SIZE[1]) as u64;
const SHINE: Feature = Feature { name: "shine", doc: "planted", concerns: &[] };

fn apis() -> (&'static str, &'static str) {
    mr_parts::planted::apis(&mr_parts::library())
}

/// The parts computed by the nodes of one library ([`Seen::counts`]).
type Counts = Arc<p::Counts>;
/// How a table's row marks an edge.
type Mark = fn(Edge<'_>);

/// What a library's back ends record and its planted nodes are told to do: one per library,
/// so tests run side by side.
#[derive(Default)]
struct Seen {
    /// The parts its planted nodes computed.
    counts: Counts,
    /// The sources its back ends built since the last [`Seen::recorded`].
    sources: recorded::Sources,
    /// How a call of the node object named crashes next: 0 none, else 10 times the node's
    /// number and 1 (giving its words), 2 (taking them), 3 (made), 4 (dropped).
    crash: AtomicU32,
    /// The number of the node whose next run is held until let go on, then crashes (0: none).
    hold: AtomicU32,
    /// Whether a run is held.
    held: AtomicBool,
    /// Whether a held run may go on.
    go_on: AtomicBool,
}

impl Seen {
    fn recorded(&self) -> Vec<String> {
        std::mem::take(&mut *self.sources.lock().unwrap())
    }

    fn crash(&self, node: u32, how: u32) {
        if self.crash.compare_exchange(10 * node + how, 0, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
            panic!("planted crash");
        }
    }

    /// Nothing held.
    fn let_go(&self) {
        self.hold.store(0, Ordering::SeqCst);
        self.go_on.store(true, Ordering::SeqCst);
    }

    fn hold_then_crash(&self, node: u32) {
        if self.hold.compare_exchange(node, 0, Ordering::SeqCst, Ordering::SeqCst).is_err() {
            return;
        }
        self.held.store(true, Ordering::SeqCst);
        let start = std::time::Instant::now();
        while !self.go_on.load(Ordering::SeqCst) {
            assert!(start.elapsed().as_secs() < 30, "nothing let the run go on");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("planted crash of a run");
    }
}

// ---- The planted types.

fn upload<E: Elem>(v: &Value) -> Vec<u32> {
    let mut out = vec![];
    v.downcast_ref::<Vec<E>>().expect("its elements").iter().for_each(|e| e.write(&mut out));
    out
}

fn download<E: Elem>(w: &[u32], _: Option<Value>, _: u32) -> Value {
    Box::new(w.chunks_exact(E::WORDS).map(E::read).collect::<Vec<E>>())
}

/// A grid of `E`, named `wgsl` in WGSL (declared by `decls`), its scalar code `scalar`.
fn grid<E: Elem>(types: &'static OnceLock<[ApiType; 1]>, wgsl: &'static str, decls: &'static str, scalar: &'static str) -> Port {
    Port::of::<Vec<E>>("")
        .stored(Stored {
            types: types.get_or_init(|| [ApiType { api: apis().1, name: wgsl, decls }]),
            ..Stored::new(E::WORDS, upload::<E>, download::<E>)
        })
        .splits_as_stored(mr_core::Across::Anywhere)
        .code(apis().0, scalar)
}

const ONE_PARTS: &[TypePart] = &[TypePart { name: "twice", doc: "2 v + 1, counted", needs: &[] }];
const TWO_PARTS: &[TypePart] = &[TypePart { name: "a", doc: "3 v, counted", needs: &[] }, TypePart { name: "b", doc: "v + 100, counted", needs: &[] }];

const ONE0: &str = "struct One0 { v: u32 }";
const ONE1: &str = "struct One1 { v: u32, twice: u32 }";

fn one_variant(held: u32) -> Port {
    static T0: OnceLock<[ApiType; 1]> = OnceLock::new();
    static T1: OnceLock<[ApiType; 1]> = OnceLock::new();
    let port = match held {
        0 => grid::<One<()>>(&T0, "One0", ONE0, p::one0::CODE),
        _ => grid::<One<W>>(&T1, "One1", ONE1, p::one1::CODE),
    };
    port.parts(Parts { parts: ONE_PARTS, variant: mr_core::variant(one_variant), stated: &[], members: false, input_knobs: &[] })
}

/// A port of `One` (as declared: holding no part).
fn one(name: &'static str) -> Port {
    Port { name, ..one_variant(0) }
}

fn two_variant(held: u32) -> Port {
    static T: [OnceLock<[ApiType; 1]>; 4] = [OnceLock::new(), OnceLock::new(), OnceLock::new(), OnceLock::new()];
    let port = match held {
        0 => grid::<Two<(), ()>>(&T[0], "Two0", "struct Two0 { v: u32 }", p::two0::CODE),
        1 => grid::<Two<W, ()>>(&T[1], "Two1", "struct Two1 { v: u32, a: u32 }", p::two1::CODE),
        2 => grid::<Two<(), W>>(&T[2], "Two2", "struct Two2 { v: u32, b: u32 }", p::two2::CODE),
        _ => grid::<Two<W, W>>(&T[3], "Two3", "struct Two3 { v: u32, a: u32, b: u32 }", p::two3::CODE),
    };
    port.parts(Parts { parts: TWO_PARTS, variant: mr_core::variant(two_variant), stated: &[], members: false, input_knobs: &[] })
}

fn two(name: &'static str) -> Port {
    Port { name, ..two_variant(0) }
}

/// The open type `Look`: `look(i, extent)`, the element of `One` at index i.
fn look_variant(held: u32) -> Port {
    static E: [OnceLock<[(&'static str, &'static str); 1]>; 2] = [OnceLock::new(), OnceLock::new()];
    let port = match held {
        0 => Port::of::<p::Looks<()>>("").code(apis().0, p::LOOK_CODE).code(apis().1, "struct One0 { v: u32 }").empty(mr_core::Empty {
            native: || Box::new(std::sync::Arc::new(Shifted(None)) as p::Looks<()>),
            code: E[0].get_or_init(|| [(apis().1, "fn $self.value.look(i: u32, extent: vec2<u32>) -> One0 { return One0(0u); }\n")]),
            offers: &[],
        }),
        _ => Port::of::<p::Looks<W>>("").code(apis().0, p::LOOK_CODE).code(apis().1, "struct One1 { v: u32, twice: u32 }").empty(mr_core::Empty {
            native: || Box::new(std::sync::Arc::new(Shifted(None)) as p::Looks<W>),
            code: E[1].get_or_init(|| [(apis().1, "fn $self.value.look(i: u32, extent: vec2<u32>) -> One1 { return One1(0u, 0u); }\n")]),
            offers: &[],
        }),
    };
    port.parts(Parts { parts: ONE_PARTS, variant: mr_core::variant(look_variant), stated: &[], members: false, input_knobs: &[] })
}

fn look(name: &'static str) -> Port {
    Port { name, ..look_variant(0) }
}

/// `look(i)`: the base word at i raised by a count, and its part; none: the empty value, 0.
struct Shifted(Option<u32>);

impl<T: p::Opt> p::Look<T> for Shifted {
    fn look(&self, i: u32, _: [u32; 2]) -> One<T> {
        self.0.map_or(One::default(), |n| One { v: base(i) + n, twice: T::make(|| 2 * (base(i) + n) + 1) })
    }
}

/// A list of words over the frame (or a size), one `u32` per element.
fn list(name: &'static str) -> Port {
    planted::list(name, apis())
}

// ---- The planted components.

fn component(inputs: Vec<Port>, outputs: Vec<Port>, f: FnDecl, new: impl Fn(&mr_core::Knobs) -> Box<dyn DynNode> + Send + Sync + 'static, scalar: &'static str, wgsl: &'static str) -> Component {
    let mut code = vec![];
    if !scalar.is_empty() {
        code.push((apis().0, scalar));
    }
    if !wgsl.is_empty() {
        code.push((apis().1, wgsl));
    }
    Component {
        inputs,
        outputs,
        functions: vec![f],
        code,
        ..Component::new("A planted part.", mr_core::node_maker(new))
    }
}

const FRAME: mr_core::GridSize = Extent { input: 0, shape: &planted::FRAME };

/// A function over the frame (stated from input 0) reading input 1 as `how` (none: no input).
fn over_frame(name: &'static str, how: Option<Access>, out: Out) -> FnDecl {
    FnDecl {
        reads: how.map(|how| Read::Input { input: 1, how }).into_iter().collect(),
        writes: vec![Write::Output { port: 0, how: out }],
        apis: vec![apis().0, apis().1],
        ..FnDecl::new(name, Domain::Grid(FRAME))
    }
}

const GIVE: &str = "
fn $self.give(px: vec2<u32>, extent: vec2<u32>) -> $type.out {
    let v = ((px.y * extent.x + px.x) * 7u + 3u) % 61u;
$holds out.twice
    return $type.out(v, 2u * v + 1u);
$else
    return $type.out(v);
$end
}
";

fn give(c: Counts) -> Component {
    let new = move |k: &mr_core::Knobs| p::new_give(k, &c);
    component(vec![list("size")], vec![one("out").gives("twice")], over_frame("give", None, Out::One), new, p::GIVE, GIVE)
}

const PASS: &str = "
fn $self.pass(px: vec2<u32>, extent: vec2<u32>, x: $type.x) -> $type.out {
$holds out.twice
    return $type.out(x.v, x.twice);
$else
    return $type.out(x.v);
$end
}
";

fn pass() -> Component {
    component(
        vec![list("size"), one("x")],
        vec![one("out").carries("x")],
        over_frame("pass", Some(Access::AtOwn), Out::One),
        p::new_pass,
        p::PASS,
        PASS,
    )
}

const PLAIN: &str = "
fn $self.plain(px: vec2<u32>, extent: vec2<u32>, x: $type.x) -> u32 {
    return x.v;
}
";

fn plain() -> Component {
    component(vec![list("size"), one("x")], vec![list("out")], over_frame("plain", Some(Access::AtOwn), Out::One), p::new_plain, p::PLAIN, PLAIN)
}

const SUM: &str = "
fn $self.sum(px: vec2<u32>, extent: vec2<u32>, x: $type.x) -> u32 {
$holds x.twice
    return x.v + x.twice;
$else
    return x.v;
$end
}
";

fn sum() -> Component {
    component(
        vec![list("size"), one("x").reads("twice")],
        vec![list("out")],
        over_frame("sum", Some(Access::AtOwn), Out::One),
        p::new_sum,
        p::SUM,
        SUM,
    )
}

const LIT: &str = "
fn $self.lit(px: vec2<u32>, extent: vec2<u32>, x: $type.x) -> u32 {
$holds x.twice
    return x.v + x.twice;
$else
    return x.v;
$end
}
";

/// `sum`, reading the part only with its feature `shine` (which its optional input `glow`
/// exists only with, and gives where bound), on where its input `view` holds it.
fn lit() -> Component {
    let mut f = over_frame("lit", Some(Access::AtOwn), Out::One);
    f.reads.push(Read::Input { input: 2, how: Access::AtAny });
    let view = planted::sight::sight("view", apis().0, apis().1).reads("shine");
    component(
        vec![list("size"), one("x").reads_with("twice", SHINE), list("glow").optional().only_with(SHINE), view],
        vec![list("out")],
        f,
        p::new_sum,
        p::LIT,
        LIT,
    )
}

/// `sum` reading at any index, its input taking an asynchronous edge (CPU only).
fn any() -> Component {
    component(
        vec![list("size"), one("x").reads("twice").asynchronous()],
        vec![list("out")],
        over_frame("any", Some(Access::AtAny), Out::One),
        p::new_any,
        "",
        "",
    )
}

/// `v` of input 1, read at any index (0 past the end); reads no part.
struct Any(bool);

impl DynNode for Any {
    fn call(&mut self, _: usize, io: &mut Io) {
        let x = elements(io, 1, self.0);
        let v: Vec<u32> = io.indices().map(|i| x.get(i as usize).map_or(0, |x| x.v)).collect();
        io.put(0, v);
    }
}

/// `plain` reading at any index, its input taking an asynchronous edge (CPU only).
fn any_plain() -> Component {
    component(
        vec![list("size"), one("x").asynchronous()],
        vec![list("out")],
        over_frame("any", Some(Access::AtAny), Out::One),
        |k| Box::new(Any(k.input_holds(1, "twice"))),
        "",
        "",
    )
}

/// Hands on its list, taking an asynchronous edge (CPU only).
struct Hand;

impl DynNode for Hand {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v = io.input::<Vec<u32>>(0).clone();
        io.put(0, v);
    }
}

fn hand() -> Component {
    let f = FnDecl {
        reads: vec![Read::Input { input: 0, how: Access::AtAny }],
        writes: vec![Write::Output { port: 0, how: Out::One }],
        apis: vec![apis().0],
        ..FnDecl::new("hand", Domain::Once)
    };
    component(vec![list("x").asynchronous()], vec![list("out")], f, |_| Box::new(Hand), "", "")
}

/// A count of its runs as state; its open functions over it (output `look`), and on `out` the
/// count itself: the part of both on demand.
struct Counting {
    counts: Counts,
    count: u32,
    out: bool,
    look: bool,
}

impl DynNode for Counting {
    fn call(&mut self, f: usize, io: &mut Io) {
        match (f, self.look) {
            (0, _) => {
                self.count += 1;
                put_elements(io, 0, self.out, &[One { v: self.count, twice: () }], |x| counted(&self.counts, x));
            }
            (_, true) => io.put(1, std::sync::Arc::new(Shifted(Some(self.count))) as p::Looks<W>),
            (_, false) => io.put(1, std::sync::Arc::new(Shifted(Some(self.count))) as p::Looks<()>),
        }
    }
    fn words_version(&self) -> u64 {
        self.count as u64
    }
    fn words(&self) -> Vec<Vec<u32>> {
        vec![vec![self.count]]
    }
    fn takes_words(&self) -> bool {
        true
    }
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        self.count = words[0][0];
    }
}

const COUNTING: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.state: array<u32>;
fn $self.count() -> $type.out {
    $self.state[0] += 1u;
    let v = $self.state[0];
$holds out.twice
    return $type.out(v, 2u * v + 1u);
$else
    return $type.out(v);
$end
}
$holds look.twice
fn $self.look.look(i: u32, extent: vec2<u32>) -> One1 {
$else
fn $self.look.look(i: u32, extent: vec2<u32>) -> One0 {
$end
    let v = (i * 7u + 3u) % 61u + $self.state[0];
$holds look.twice
    return One1(v, 2u * v + 1u);
$else
    return One0(v);
$end
}
";

fn counting(c: Counts) -> Component {
    let count = FnDecl {
        reads: vec![Read::State],
        writes: vec![Write::State, Write::Output { port: 0, how: Out::One }],
        apis: vec![apis().0, apis().1],
        pure: false,
        ..FnDecl::new("count", Domain::Once)
    };
    let mut c = component(vec![], vec![one("out").gives("twice"), look("look").gives("twice")], count, move |k| {
        Box::new(Counting { counts: c.clone(), count: 0, out: k.output_holds(0, "twice"), look: k.output_holds(1, "twice") })
    }, "", COUNTING);
    c.functions.push(FnDecl {
        reads: vec![Read::State],
        writes: vec![Write::Output { port: 1, how: Out::Callable }],
        apis: vec![apis().0, apis().1],
        ..FnDecl::new("looks", Domain::Open)
    });
    c
}

/// Node `N`: what it takes, `v` of its first element and its part (0 and none where nothing
/// arrived), given on; a state (its runs), copied as words.
struct Relay<const N: u32> {
    seen: Arc<Seen>,
    runs: u32,
    takes: bool,
    gives: bool,
}

impl<const N: u32> DynNode for Relay<N> {
    fn call(&mut self, _: usize, io: &mut Io) {
        self.seen.hold_then_crash(N);
        self.runs += 1;
        let x: Vec<One<Option<u32>>> = elements(io, 0, self.takes);
        let x = x.into_iter().next().unwrap_or(One { v: 0, twice: self.takes.then_some(0) });
        put_elements(io, 0, self.gives, &[x], carried);
    }
    fn words(&self) -> Vec<Vec<u32>> {
        self.seen.crash(N, 1);
        vec![vec![self.runs]]
    }
    fn takes_words(&self) -> bool {
        true
    }
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        self.seen.crash(N, 2);
        self.runs = words[0][0];
    }
}

impl<const N: u32> Drop for Relay<N> {
    fn drop(&mut self) {
        self.seen.crash(N, 4);
    }
}

fn relay<const N: u32>(seen: Arc<Seen>) -> Component {
    let f = FnDecl {
        reads: vec![Read::State, Read::Input { input: 0, how: Access::AtAny }],
        writes: vec![Write::State, Write::Output { port: 0, how: Out::One }],
        apis: vec![apis().0],
        ..FnDecl::new("relay", Domain::Once)
    };
    let new = move |k: &mr_core::Knobs| -> Box<dyn DynNode> {
        seen.crash(N, 3);
        Box::new(Relay::<N> { seen: seen.clone(), runs: 0, takes: k.input_holds(0, "twice"), gives: k.output_holds(0, "twice") })
    };
    component(vec![one("x").asynchronous()], vec![one("out").carries("x")], f, new, "", "")
}

/// How often the node `kept` gave its value, and its output with the part or without: kept
/// in its state, copied as words where `WORDS`; the parts it computed.
struct Kept<const WORDS: bool>(u32, bool, Counts);

impl<const WORDS: bool> DynNode for Kept<WORDS> {
    fn call(&mut self, _: usize, io: &mut Io) {
        self.0 += 1;
        put_elements(io, 0, self.1, &[One { v: self.0, twice: () }], |x| counted(&self.2, x));
    }
    fn words(&self) -> Vec<Vec<u32>> {
        vec![vec![self.0]]
    }
    fn takes_words(&self) -> bool {
        WORDS
    }
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        self.0 = words[0][0];
    }
}

/// A source counting its frames, the part on demand.
fn kept<const WORDS: bool>(c: Counts) -> Component {
    let f = FnDecl {
        reads: vec![Read::State],
        writes: vec![Write::State, Write::Output { port: 0, how: Out::One }],
        apis: vec![apis().0],
        ..FnDecl::new("count", Domain::Once)
    };
    component(vec![], vec![one("out").gives("twice")], f, move |k| Box::new(Kept::<WORDS>(0, k.output_holds(0, "twice"), c.clone())), "", "")
}

const GIVE_TWO: &str = "
fn $self.give_two(px: vec2<u32>, extent: vec2<u32>) -> $type.out {
    let v = ((px.y * extent.x + px.x) * 7u + 3u) % 61u;
$holds out.a
$holds out.b
    return $type.out(v, 3u * v, v + 100u);
$else
    return $type.out(v, 3u * v);
$end
$else
$holds out.b
    return $type.out(v, v + 100u);
$else
    return $type.out(v);
$end
$end
}
";

fn give_two(c: Counts) -> Component {
    let new = move |k: &mr_core::Knobs| p::new_give_two(k, &c);
    component(vec![list("size")], vec![two("out").gives("a").gives("b")], over_frame("give_two", None, Out::One), new, p::GIVE_TWO, GIVE_TWO)
}

const READ_A: &str = "
fn $self.read_a(px: vec2<u32>, extent: vec2<u32>, x: $type.x) -> u32 {
    return x.v + x.a;
}
";

fn read_a() -> Component {
    component(
        vec![list("size"), two("x").reads("a")],
        vec![list("out")],
        over_frame("read_a", Some(Access::AtOwn), Out::One),
        p::new_read_a,
        p::READ_A,
        READ_A,
    )
}

const READ_BOTH_A: &str = "
fn $self.read_both_a(px: vec2<u32>, extent: vec2<u32>, x: $type.x, y: $type.y) -> u32 {
    return x.v + x.a + y.v + y.a;
}
";

/// `read_a` over two inputs, each read at its own index.
fn read_both_a() -> Component {
    let mut f = over_frame("read_both_a", Some(Access::AtOwn), Out::One);
    f.reads.push(Read::Input { input: 2, how: Access::AtOwn });
    component(vec![list("size"), two("x").reads("a"), two("y").reads("a")], vec![list("out")], f, p::new_read_both_a, p::READ_BOTH_A, READ_BOTH_A)
}

/// `v` of input 1, its code taking no part (scalar code only).
fn take_none() -> Component {
    let mut f = over_frame("take_none", Some(Access::AtOwn), Out::One);
    f.apis = vec![apis().0];
    component(vec![list("size"), two("x")], vec![list("out")], f, p::new_take_none, p::TAKE_NONE, "")
}

/// A word of input 1 + `v` + `a` of input 2, and + `b` where `BOTH` (scalar code only).
fn beside<const BOTH: bool>() -> Component {
    let mut f = over_frame("beside", Some(Access::AtOwn), Out::One);
    f.reads.push(Read::Input { input: 2, how: Access::AtOwn });
    f.apis = vec![apis().0];
    let y = two("y").reads("a");
    let y = if BOTH { y.reads("b") } else { y };
    component(vec![list("size"), list("x"), y], vec![list("out")], f, |k| p::new_beside(k, BOTH), p::BESIDE, "")
}

const LOOKS: &str = "
$holds out.twice
fn $self.out.look(i: u32, extent: vec2<u32>) -> One1 {
$else
fn $self.out.look(i: u32, extent: vec2<u32>) -> One0 {
$end
    let v = (i * 7u + 3u) % 61u;
$holds out.twice
    return One1(v, 2u * v + 1u);
$else
    return One0(v);
$end
}
";

/// The provider of `Look`; `scalar`: its scalar code (none: it runs alone, compiled into no
/// native caller).
fn looks(c: Counts, scalar: &'static str) -> Component {
    let f = FnDecl {
        writes: vec![Write::Output { port: 0, how: Out::Callable }],
        apis: vec![apis().0, apis().1],
        ..FnDecl::new("looks", Domain::Open)
    };
    component(vec![], vec![look("out").gives("twice")], f, move |k| p::new_looks(k, &c), scalar, LOOKS)
}

const SAMPLE_PLAIN: &str = "
fn $self.sample(px: vec2<u32>, extent: vec2<u32>) -> u32 {
    return $x.look(px.y * extent.x + px.x, extent).v;
}
";

const SAMPLE_SUM: &str = "
fn $self.sample(px: vec2<u32>, extent: vec2<u32>) -> u32 {
    let e = $x.look(px.y * extent.x + px.x, extent);
    return e.v + e.twice;
}
";

fn sample_plain() -> Component {
    let f = over_frame("sample", Some(Access::Calls), Out::One);
    component(vec![list("size"), look("x").asynchronous()], vec![list("out")], f, |k| p::new_sample(k, false), "", SAMPLE_PLAIN)
}

fn sample_sum() -> Component {
    let f = over_frame("sample", Some(Access::Calls), Out::One);
    component(vec![list("size"), look("x").reads("twice")], vec![list("out")], f, |k| p::new_sample(k, true), "", SAMPLE_SUM)
}

/// A reader of `x`, open functions, beside `read_a` of a second input (scalar code only).
fn beside_a(name: &'static str, x: Port, new: fn(&mr_core::Knobs) -> Box<dyn DynNode>, code: &'static str) -> Component {
    let mut f = over_frame(name, Some(Access::Calls), Out::One);
    f.reads.push(Read::Input { input: 2, how: Access::AtOwn });
    f.apis = vec![apis().0];
    component(vec![list("size"), x, two("y").reads("a")], vec![list("out")], f, new, code, "")
}

/// `sample_plain`'s, and `sample_sum`'s.
fn sample_plain_a() -> Component {
    beside_a("sample_plain_a", look("x"), p::new_sample_plain_a, p::SAMPLE_PLAIN_A)
}

fn sample_sum_a() -> Component {
    beside_a("sample_sum_a", look("x").reads("twice"), p::new_sample_sum_a, p::SAMPLE_SUM_A)
}

// ---- Items over rounds.

/// The items `roots` gives.
const ROOTS: [u32; 3] = [40, 27, 13];

/// The elements of input `i` of `io`, whose value holds the part or not.
fn elements(io: &Io, i: usize, held: bool) -> Vec<One<Option<u32>>> {
    if held {
        io.input::<Vec<One<W>>>(i).iter().map(|x| One { v: x.v, twice: Some(x.twice.0) }).collect()
    } else {
        io.input::<Vec<One<()>>>(i).iter().map(|x| One { v: x.v, twice: None }).collect()
    }
}

/// Writes `all` to output `o` of `io`, holding the part or not, each one's computed by `twice`.
fn put_elements<T>(io: &mut Io, o: usize, held: bool, all: &[One<T>], twice: impl Fn(&One<T>) -> u32) {
    if held {
        io.put(o, all.iter().map(|x| One { v: x.v, twice: W(twice(x)) }).collect::<Vec<_>>());
    } else {
        io.put(o, all.iter().map(|x| One { v: x.v, twice: () }).collect::<Vec<_>>());
    }
}

/// The part of `x`, counted in `counts`.
fn counted<T>(counts: &p::Counts, x: &One<T>) -> u32 {
    counts.twice.fetch_add(1, Ordering::Relaxed);
    2 * x.v + 1
}

fn carried(x: &One<Option<u32>>) -> u32 {
    x.twice.expect("the input holds what the output carrying it holds")
}

/// [`ROOTS`], the part on demand, counted.
struct Roots(bool, Counts);

impl DynNode for Roots {
    fn call(&mut self, _: usize, io: &mut Io) {
        put_elements(io, 0, self.0, &ROOTS.map(|v| One { v, twice: () }), |x| counted(&self.1, x));
    }
}

fn roots(c: Counts) -> Component {
    let f = FnDecl {
        writes: vec![Write::Output { port: 0, how: Out::One }],
        apis: vec![apis().0],
        ..FnDecl::new("roots", Domain::Once)
    };
    component(vec![], vec![one("out").gives("twice")], f, move |k| Box::new(Roots(k.output_holds(0, "twice"), c.clone())), "", "")
}

/// A function over the items of input 0.
fn over_items(name: &'static str, writes: Vec<Write>) -> FnDecl {
    FnDecl {
        reads: vec![Read::Input { input: 0, how: Access::AtOwn }],
        writes,
        apis: vec![apis().0, apis().1],
        ..FnDecl::new(name, Domain::Items { input: 0 })
    }
}

/// Over its items v: `next` v / 2 for v >= 2, the part computed; `seen` the item, carried.
struct Halve {
    counts: Counts,
    read: bool,
    next: bool,
    seen: bool,
}

impl DynNode for Halve {
    fn call(&mut self, _: usize, io: &mut Io) {
        let items = elements(io, 0, self.read);
        let next: Vec<One<()>> = items.iter().filter(|x| x.v >= 2).map(|x| One { v: x.v / 2, twice: () }).collect();
        put_elements(io, 0, self.next, &next, |x| counted(&self.counts, x));
        put_elements(io, 1, self.seen, &items, carried);
    }
}

const HALVE: &str = "
fn $self.halve(i: u32, count: u32, area: vec2<u32>, x: $type.in) {
    if (x.v >= 2u) {
$holds next.twice
        $emit.next($type.next(x.v / 2u, 2u * (x.v / 2u) + 1u));
$else
        $emit.next($type.next(x.v / 2u));
$end
    }
$holds seen.twice
    $emit.seen($type.seen(x.v, x.twice));
$else
    $emit.seen($type.seen(x.v));
$end
}
";

fn halve(c: Counts) -> Component {
    let emit = |port| Write::Output { port, how: Out::Emit };
    let new = move |k: &mr_core::Knobs| -> Box<dyn DynNode> {
        Box::new(Halve { counts: c.clone(), read: k.input_holds(0, "twice"), next: k.output_holds(0, "twice"), seen: k.output_holds(1, "twice") })
    };
    component(vec![one("in").starts_as("first"), one("first").optional()], vec![one("next").gives("twice"), one("seen").carries("in")], over_items("halve", vec![Write::Output { port: 0, how: Out::Work }, emit(1)]), new, "", HALVE)
}

/// Its items again, carried.
struct Again(bool, bool);

impl DynNode for Again {
    fn call(&mut self, _: usize, io: &mut Io) {
        let items = elements(io, 0, self.0);
        put_elements(io, 0, self.1, &items, carried);
    }
}

const AGAIN: &str = "
fn $self.again(i: u32, count: u32, area: vec2<u32>, x: $type.x) {
$holds out.twice
    $emit.out($type.out(x.v, x.twice));
$else
    $emit.out($type.out(x.v));
$end
}
";

fn again() -> Component {
    let new = |k: &mr_core::Knobs| -> Box<dyn DynNode> { Box::new(Again(k.input_holds(0, "twice"), k.output_holds(0, "twice"))) };
    component(vec![one("x")], vec![one("out").carries("x")], over_items("again", vec![Write::Output { port: 0, how: Out::Work }]), new, "", AGAIN)
}

/// Per item v, or v + the part where that is read.
struct Word {
    held: bool,
    reads: bool,
}

impl DynNode for Word {
    fn call(&mut self, _: usize, io: &mut Io) {
        let items = elements(io, 0, self.held);
        io.put(0, items.iter().map(|x| if self.reads { x.v + x.twice.expect("read, so held") } else { x.v }).collect::<Vec<u32>>());
    }
}

const ITEM_PLAIN: &str = "
fn $self.word(i: u32, count: u32, area: vec2<u32>, x: $type.x) -> u32 {
    return x.v;
}
";

const ITEM_SUM: &str = "
fn $self.word(i: u32, count: u32, area: vec2<u32>, x: $type.x) -> u32 {
    return x.v + x.twice;
}
";

fn item_plain() -> Component {
    let new = |k: &mr_core::Knobs| -> Box<dyn DynNode> { Box::new(Word { held: k.input_holds(0, "twice"), reads: false }) };
    component(vec![one("x")], vec![list("out")], over_items("word", vec![Write::Output { port: 0, how: Out::One }]), new, "", ITEM_PLAIN)
}

fn item_sum() -> Component {
    let new = |k: &mr_core::Knobs| -> Box<dyn DynNode> { Box::new(Word { held: k.input_holds(0, "twice"), reads: true }) };
    let x = one("x").reads("twice");
    component(vec![x], vec![list("out")], over_items("word", vec![Write::Output { port: 0, how: Out::One }]), new, "", ITEM_SUM)
}

fn table_port(name: &'static str) -> Port {
    Port::of::<once::Value>(name).code(apis().0, once::OPEN)
}

/// A table of open functions, compiled into its callers (scalar code only).
fn table() -> Component {
    let f = FnDecl {
        writes: vec![Write::Output { port: 0, how: Out::Callable }],
        apis: vec![apis().0],
        ..FnDecl::new("table", Domain::Open)
    };
    component(vec![], vec![table_port("table")], f, |_| Box::new(once::Giver), once::GIVE, "")
}

/// Per item `v`, its code taking no part, + what a table gives at its index (scalar code only).
fn item_pick() -> Component {
    let mut f = over_items("item_pick", vec![Write::Output { port: 0, how: Out::One }]);
    f.reads.push(Read::Input { input: 1, how: Access::Calls });
    f.apis = vec![apis().0];
    component(vec![one("x"), table_port("p")], vec![list("out")], f, p::new_item_pick, p::ITEM_PICK, "")
}

fn library(seen: &Arc<Seen>) -> Library {
    let mut lib = recorded::recording(mr_parts::library(), &seen.sources, |_| true);
    let (r1, r2) = (seen.clone(), seen.clone());
    // A component counting the parts its nodes compute in this library's counts.
    let counting_in = |make: fn(Counts) -> Component| {
        let c = seen.counts.clone();
        mr_core::component_maker(move || make(c.clone()))
    };
    lib.components_mut().extend([
        ("size", mr_core::component_maker(|| planted::size(&SIZE, apis()))),
        ("give", counting_in(give)),
        ("pass", mr_core::component_maker(pass)),
        ("plain", mr_core::component_maker(plain)),
        ("sum", mr_core::component_maker(sum)),
        ("lit", mr_core::component_maker(lit)),
        ("any", mr_core::component_maker(any)),
        ("any_plain", mr_core::component_maker(any_plain)),
        ("kept", counting_in(kept::<true>)),
        ("stuck", counting_in(kept::<false>)),
        ("counting", counting_in(counting)),
        ("hand", mr_core::component_maker(hand)),
        ("relay1", mr_core::component_maker(move || relay::<1>(r1.clone()))),
        ("relay2", mr_core::component_maker(move || relay::<2>(r2.clone()))),
        ("give_two", counting_in(give_two)),
        ("read_a", mr_core::component_maker(read_a)),
        ("read_both_a", mr_core::component_maker(read_both_a)),
        ("take_none", mr_core::component_maker(take_none)),
        ("beside_a", mr_core::component_maker(beside::<false>)),
        ("beside_both", mr_core::component_maker(beside::<true>)),
        ("looks", counting_in(|c| looks(c, ""))),
        ("looks_built", counting_in(|c| looks(c, p::LOOKS))),
        ("looks_fixed", counting_in(|c| looks(c, p::LOOKS_FIXED))),
        ("sample_plain", mr_core::component_maker(sample_plain)),
        ("sample_sum", mr_core::component_maker(sample_sum)),
        ("sample_plain_a", mr_core::component_maker(sample_plain_a)),
        ("sample_sum_a", mr_core::component_maker(sample_sum_a)),
        ("roots", counting_in(roots)),
        ("halve", counting_in(halve)),
        ("again", mr_core::component_maker(again)),
        ("item_plain", mr_core::component_maker(item_plain)),
        ("item_sum", mr_core::component_maker(item_sum)),
        ("table", mr_core::component_maker(table)),
        ("item_pick", mr_core::component_maker(item_pick)),
    ]);
    lib
}

// ---- Sources recorded by wrapping every API's back end.

// ---- Running structures.

/// Where a structure's nodes run and how its edges between them are marked.
#[derive(Clone, Copy, Debug)]
enum How {
    CpuApart,
    CpuFused,
    GpuApart,
    GpuFused,
}

const HOWS: [How; 4] = [How::CpuApart, How::CpuFused, How::GpuApart, How::GpuFused];

fn as_how(how: How, body: impl FnOnce(&Structure)) -> BuiltStructure {
    let mut g = built(body);
    if matches!(how, How::GpuApart | How::GpuFused) {
        on_gpu(&mut g, |n| n.component != "size" && n.component != "roots");
    }
    g
}

/// Marks `e` `fuse` or `apart` as `how` says.
fn marked(how: How, e: Edge) {
    match how {
        How::CpuFused | How::GpuFused => e.fuse(),
        How::CpuApart | How::GpuApart => e.apart(),
    };
}

/// A node of each `(id, component)` of `made`.
fn nodes_of<'s, const N: usize>(s: &'s Structure, made: [(&str, &str); N]) -> [Node<'s>; N] {
    made.map(|(id, component)| s.node(component).named(id))
}

/// Feeds the size `z` gives to each of `readers`.
fn sizes<'s>(z: Node<'s>, readers: &[Node<'s>]) {
    for n in readers {
        n.read("size", z.out("size"));
    }
}

/// `to` reading on its input `x` what `from` gives.
fn takes<'s>(to: Node<'s>, from: Node<'s>) -> Edge<'s> {
    to.read("x", from.out("out"))
}

/// The output of each of `shown`, under the name given.
fn shows<'s>(s: &'s Structure, shown: &[(&str, Node<'s>)]) {
    for &(name, n) in shown {
        s.output(n.out("out")).named(name);
    }
}

/// `g` compiled, the sources built for it; `None` where a device does not open here.
fn compiled(seen: &Arc<Seen>, g: &BuiltStructure) -> Option<(Program, Vec<String>)> {
    let p = mr_testing::made(g, &library(seen), Options { builds: Builds::Wait, ..Options::default() })?;
    Some((p, seen.recorded()))
}

fn refused(seen: &Arc<Seen>, g: &BuiltStructure) -> String {
    let e = Program::compile_with(g, &library(seen), Options::default()).err().expect("refused");
    said(&e)
}

/// The parts each edge of `p` holds, by the edge as shown (`A.x -> B.y`).
fn held(p: &Program) -> Vec<(String, Vec<&'static str>)> {
    let mut out: Vec<_> = p.edges().iter().map(|e| (e.edge.clone(), e.parts.clone())).collect();
    out.sort();
    out
}

fn holds(p: &Program, edge: &str) -> Vec<&'static str> {
    held(p).into_iter().find(|(e, _)| e == edge).unwrap_or_else(|| panic!("no edge `{edge}`: {:?}", held(p))).1
}

/// `g` and `h`, of `give_two`, read by `r` of `read_both_a`, `x` from `g` marked as `how` says
/// and `y` from `h` apart; `r` and `g` shown, and `h` where `both`.
fn twins(s: &Structure, how: How, both: bool) {
    let made = [("z", "size"), ("g", "give_two"), ("h", "give_two"), ("r", "read_both_a")];
    let [z, g, h, r] = nodes_of(s, made);
    sizes(z, &[g, h, r]);
    marked(how, takes(r, g));
    r.read("y", h.out("out")).apart();
    shows(s, &[("r", r), ("g", g)]);
    if both {
        shows(s, &[("h", h)]);
    }
}

/// `kept`, `k`, relayed by `a` and then `last` into `r` over asynchronous edges, the edge into
/// `r` asynchronous where `into`.
fn relayed(last: &str, into: bool) -> BuiltStructure {
    built(|s| {
        let made = [("k", "kept"), ("a", "relay1"), (last, "relay2"), ("z", "size")];
        let [k, a, b, z] = nodes_of(s, made);
        let r = s.node("any_plain").named("r");
        sizes(z, &[r]);
        takes(a, k).asynchronous();
        takes(b, a).asynchronous();
        let read = takes(r, b);
        if into {
            read.asynchronous();
        }
        shows(s, &[("r", r)]);
    })
}

fn base(i: u32) -> u32 {
    (i * 7 + 3) % 61
}

/// The frame's words: `f` of each pixel's base word.
fn expect(f: impl Fn(u32) -> u32) -> Vec<u32> {
    (0..PIXELS as u32).map(|i| f(base(i))).collect()
}

fn calls_of(p: &Program, node: &str) -> usize {
    p.calls().iter().filter(|c| c.starts_with(&format!("{node}."))).count()
}

// ---- The tests.

/// `g` read by `r` and through the passer `q` by `s`, none reading the part.
fn nobody(s: &Structure, how: How) {
    let [z, g, r, q, t] = nodes_of(s, [("z", "size"), ("g", "give"), ("r", "plain"), ("q", "pass"), ("s", "plain")]);
    sizes(z, &[g, r, q, t]);
    for (to, from) in [(r, g), (q, g), (t, q)] {
        marked(how, takes(to, from));
    }
    shows(s, &[("r", r), ("s", t)]);
}

#[test]
fn nobody_reading_the_part_holds_or_computes_none_of_it() {
    let seen = Arc::<Seen>::default();
    let mut gpu_seen = false;
    for how in HOWS {
        let Some((mut prog, sources)) = compiled(&seen, &as_how(how, |s| nobody(s, how))) else {
            eprintln!("{how:?}: no GPU, skipped");
            continue;
        };
        seen.counts.twice.store(0, Ordering::Relaxed);
        for _ in 0..2 {
            assert_eq!(sorted_words(&mut prog), [("r".into(), expect(|v| v)), ("s".into(), expect(|v| v))], "{how:?}");
        }
        assert_eq!(seen.counts.twice.load(Ordering::Relaxed), 0, "{how:?}: the part computed");
        assert!(held(&prog).iter().all(|(_, parts)| parts.is_empty()), "{how:?}: {:?}", held(&prog));
        assert!(prog.edges().iter().all(|e| !e.to_string().contains("holds")), "{how:?}");
        // The built code names only the narrow element.
        let all = sources.join("\n");
        for trace in ["One1", "one1", "twice"] {
            assert!(!all.contains(trace), "{how:?}: `{trace}` in a built source:\n{all}");
        }
        match how {
            How::CpuApart => {}
            How::CpuFused => assert!(all.contains("one0::at"), "{how:?}: no scalar build:\n{all}"),
            How::GpuApart | How::GpuFused => {
                gpu_seen = true;
                assert!(all.contains("One0"), "{how:?}:\n{all}");
            }
        }
    }
    eprintln!("GPU run: {gpu_seen}");
}

/// The structure of [`one_reader_reading_it_holds_it_exactly_on_the_edges_leading_there`].
fn one_reader(s: &Structure, how: How) {
    let made = [("z", "size"), ("g", "give"), ("p", "pass"), ("s", "sum"), ("r", "plain")];
    let [z, g, p, sum, r] = nodes_of(s, made);
    let made = [("q", "pass"), ("t", "plain"), ("h", "give"), ("k", "pass"), ("u", "plain")];
    let [q, t, h, k, u] = nodes_of(s, made);
    sizes(z, &[g, p, sum, r, q, t, h, k, u]);
    for (to, from) in [(p, g), (sum, p), (r, g), (q, g), (t, q), (k, h), (u, k)] {
        marked(how, takes(to, from));
    }
    shows(s, &[("s", sum), ("r", r), ("t", t), ("u", u)]);
}

#[test]
fn one_reader_reading_it_holds_it_exactly_on_the_edges_leading_there() {
    let seen = Arc::<Seen>::default();
    let want = vec![
        ("r".to_string(), expect(|v| v)),
        ("s".to_string(), expect(|v| 3 * v + 1)),
        ("t".to_string(), expect(|v| v)),
        ("u".to_string(), expect(|v| v)),
    ];
    for how in HOWS {
        let Some((mut prog, sources)) = compiled(&seen, &as_how(how, |s| one_reader(s, how))) else { continue };
        seen.counts.twice.store(0, Ordering::Relaxed);
        let mut runs = 0u64;
        for _ in 0..2 {
            assert_eq!(sorted_words(&mut prog), want, "{how:?}");
            // A frame reading what the one before read runs nothing again.
            runs += prog.ran().iter().any(|c| c.starts_with("g.")) as u64;
        }
        let held = held(&prog);
        let with: Vec<&str> = held.iter().filter(|(_, p)| p == &["twice"]).map(|(e, _)| e.as_str()).collect();
        assert_eq!(with, ["g.out -> p.x", "g.out -> q.x", "g.out -> r.x", "p.out -> s.x"], "{how:?}: {held:?}");
        assert!(held.iter().all(|(_, p)| p.is_empty() || p == &["twice"]));
        if matches!(how, How::CpuApart) {
            // Computed by `g` alone, once per pixel in a frame it runs; nothing of it on `h`'s
            // side.
            assert_eq!(seen.counts.twice.load(Ordering::Relaxed), runs * PIXELS, "{how:?}");
            assert!(runs > 0, "{how:?}: `g` never ran");
        } else if matches!(how, How::GpuApart | How::GpuFused) {
            let all = sources.join("\n");
            assert!(all.contains("One1") && all.contains("One0"), "{how:?}");
        }
        if matches!(how, How::CpuFused) {
            let all = sources.join("\n");
            assert!(all.contains("one1::") && all.contains("one0::"), "{all}");
        }
    }
}

#[test]
fn a_port_read_both_ways_gives_one_value_and_runs_its_provider_once() {
    let seen = Arc::<Seen>::default();
    for how in HOWS {
        let both = as_how(how, |s| {
            let [z, g, sum, r] = nodes_of(s, [("z", "size"), ("g", "give"), ("s", "sum"), ("r", "plain")]);
            sizes(z, &[g, sum, r]);
            marked(how, takes(sum, g));
            marked(how, takes(r, g));
            shows(s, &[("s", sum), ("r", r)]);
        });
        let Some((mut prog, _)) = compiled(&seen, &both) else { continue };
        seen.counts.twice.store(0, Ordering::Relaxed);
        assert_eq!(sorted_words(&mut prog), [("r".into(), expect(|v| v)), ("s".into(), expect(|v| 3 * v + 1))], "{how:?}");
        assert_eq!((holds(&prog, "g.out -> s.x"), holds(&prog, "g.out -> r.x")), (vec!["twice"], vec!["twice"]), "{how:?}");
        assert!(prog.calls().iter().all(|c| !c.contains(" with")), "{how:?}: a copy made: {:?}", prog.calls());
        if matches!(how, How::CpuApart) {
            assert_eq!(calls_of(&prog, "g"), 1, "{:?}", prog.calls());
            assert_eq!(seen.counts.twice.load(Ordering::Relaxed), PIXELS);
        }
    }
}

/// Two inputs read at their own index, each holding more than the reader takes (both shown
/// whole), one fused, one not: the built function gives what the node object gives, each
/// value taken through the `at` of the type holding the part read, narrowed to it. (The
/// planted element function takes any set, so the frame alone does not tell narrowing apart.)
#[test]
fn inputs_read_at_their_own_index_are_narrowed_in_a_build() {
    let seen = Arc::<Seen>::default();
    let mut frames = vec![];
    for how in [How::CpuApart, How::CpuFused] {
        let body = as_how(how, |s| twins(s, how, true));
        let Some((mut prog, sources)) = compiled(&seen, &body) else { unreachable!() };
        assert_eq!(holds(&prog, "h.out -> r.y"), ["a", "b"], "{how:?}");
        let f = sorted_words(&mut prog);
        assert_eq!(f.iter().find(|o| o.0 == "r").expect("r").1, expect(|v| 8 * v), "{how:?}");
        frames.push(f);
        if matches!(how, How::CpuFused) {
            let all = sources.join("\n");
            // `y`, held with both parts, narrowed to `a` and read at its index as holding it
            // (`x`, fused, is computed in place).
            assert!(all.contains("read_both_a") && all.contains("two3::narrow(v, 1)") && all.contains("two1::at("), "{all}");
        }
    }
    assert_eq!(frames[0], frames[1], "built and unbuilt");
}

/// A fused input computed in place holding more than its reader takes (its writer's output
/// shown whole): the built function narrows the element by its type's `to`, pinned by the `at`
/// of the type holding the part read, and gives what the node object gives.
#[test]
fn an_element_computed_in_place_is_narrowed_in_a_build() {
    let seen = Arc::<Seen>::default();
    let mut frames = vec![];
    for how in [How::CpuApart, How::CpuFused] {
        let body = as_how(how, |s| twins(s, how, false));
        let Some((mut prog, sources)) = compiled(&seen, &body) else { unreachable!() };
        assert_eq!(holds(&prog, "g.out -> r.x"), ["a", "b"], "{how:?}");
        let f = sorted_words(&mut prog);
        assert_eq!(f.iter().find(|o| o.0 == "r").expect("r").1, expect(|v| 8 * v), "{how:?}");
        frames.push(f);
        if matches!(how, How::CpuFused) {
            let all = sources.join("\n");
            assert!(all.contains("two3::to(&a") && all.contains("typed(::"), "{all}");
            assert!(!all.contains("two3::narrow("), "the element alone is narrowed: {all}");
        }
    }
    assert_eq!(frames[0], frames[1], "built and unbuilt");
}

/// A caller of open functions held with more parts than it takes (its writer, stating no scalar
/// code, runs alone; another caller takes the part), built for a fused read of another input:
/// the built caller narrows the value by its type's `narrow` before calling it through the
/// `open` of the type holding the parts taken, and gives what the node objects alone give.
#[test]
fn an_open_value_is_narrowed_before_it_is_called_in_a_build() {
    let seen = Arc::<Seen>::default();
    let g = built(|s| {
        let made = [("z", "size"), ("l", "looks"), ("s", "sample_sum"), ("g", "give_two")];
        let [z, l, sum, g] = nodes_of(s, made);
        let r = s.node("sample_plain_a").named("r");
        sizes(z, &[sum, g, r]);
        takes(sum, l);
        takes(r, l);
        r.read("y", g.out("out")).fuse();
        shows(s, &[("s", sum), ("r", r)]);
    });
    let mut frames = vec![];
    for fuse in [false, true] {
        let options = Options { fuse, builds: Builds::Wait, ..Options::default() };
        let mut prog = Program::compile_with(&g, &library(&seen), options).unwrap_or_else(|e| panic!("{e:?}"));
        let sources = seen.recorded();
        assert_eq!(holds(&prog, "l.out -> r.x"), ["twice"], "fuse {fuse}");
        // Called at run time, not compiled in (its writer states no scalar code), saying why.
        let edge = prog.edges().iter().find(|e| e.edge == "l.out -> r.x").expect("the edge").clone();
        match (fuse, &edge.how) {
            (false, EdgeHow::Called(Some(why))) => assert_eq!(why, "fusion is off"),
            (true, EdgeHow::Called(Some(why))) => assert!(why.contains("looks"), "{why}"),
            _ => panic!("not called, or without its reason: {edge}"),
        }
        assert!(edge.to_string().contains("not compiled in: "), "{edge}");
        let f = sorted_words(&mut prog);
        assert_eq!(f.iter().find(|o| o.0 == "r").expect("r").1, expect(|v| 5 * v), "fuse {fuse}");
        frames.push(f);
        if fuse {
            let all = sources.join("\n");
            let wanted = ["sample_plain_a(", "look::narrow(v, 0)", "look::open(n"];
            assert!(wanted.iter().all(|w| all.contains(w)), "{all}");
        }
    }
    assert_eq!(frames[0], frames[1], "built and unbuilt");
}

/// `looks` (a component) held with its part and called by two readers built for a fused read
/// each: `s` takes the part, `r` takes none.
fn asked_twice(looks: &'static str) -> BuiltStructure {
    built(|s| {
        let made = [("z", "size"), ("l", looks), ("g", "give_two"), ("r", "sample_plain_a"), ("s", "sample_sum_a")];
        let [z, l, g, r, sum] = nodes_of(s, made);
        sizes(z, &[g, r, sum]);
        for n in [r, sum] {
            takes(n, l);
            n.read("y", g.out("out")).fuse();
        }
        shows(s, &[("r", r), ("s", sum)]);
    })
}

/// Open functions compiled into two callers, held with more parts than one of them takes: each
/// caller asks the provider's own value for the set it takes, nothing put around it, and gives
/// what the node objects alone give.
#[test]
fn open_functions_compiled_in_answer_the_set_each_caller_takes() {
    let seen = Arc::<Seen>::default();
    let g = asked_twice("looks_built");
    for fuse in [false, true] {
        let options = Options { fuse, builds: Builds::Wait, ..Options::default() };
        let mut prog = Program::compile_with(&g, &library(&seen), options).unwrap_or_else(|e| panic!("{e:?}"));
        let all = seen.recorded().join("\n");
        assert_eq!(holds(&prog, "l.out -> r.x"), ["twice"], "fuse {fuse}");
        for e in ["l.out -> r.x", "l.out -> s.x"] {
            let edge = prog.edges().iter().find(|x| x.edge == e).expect("the edge");
            assert_eq!(matches!(edge.how, EdgeHow::CompiledIn), fuse, "{edge}");
        }
        let f = sorted_words(&mut prog);
        assert_eq!(named(&f, "r"), &expect(|v| 5 * v), "fuse {fuse}");
        assert_eq!(named(&f, "s"), &expect(|v| 7 * v + 1), "fuse {fuse}");
        if fuse {
            assert!(all.contains("sample_plain_a(") && all.contains("sample_sum_a(") && all.contains("::looks("), "{all}");
            assert!(!all.contains("look::"), "nothing of the type is put around the value: {all}");
        }
    }
}

/// A provider whose own open functions are fixed to one set of parts is refused by its name
/// where a caller they are compiled into asks another.
#[test]
fn open_functions_fixed_to_one_set_are_refused_by_their_providers_name() {
    let seen = Arc::<Seen>::default();
    let options = Options { builds: Builds::Wait, ..Options::default() };
    let e = Program::compile_with(&asked_twice("looks_fixed"), &library(&seen), options).err().expect("refused");
    let e = said(&e);
    assert!(e.contains("r.sample_plain_a") && e.contains("the open functions of `l.looks` compiled in"), "{e}");
    assert!(e.contains("every set of parts asked"), "{e}");
}

/// A function over items held with more parts than it takes (their writer's output shown
/// whole), built for the open functions compiled into it: its items are narrowed once, and it
/// runs over the narrowed ones, counted by the `len` of the type holding the parts taken.
#[test]
fn the_items_a_build_runs_over_are_the_narrowed_ones() {
    let seen = Arc::<Seen>::default();
    let g = built(|s| {
        let [z, g, t, r] = nodes_of(s, [("z", "size"), ("g", "give"), ("t", "table"), ("r", "item_pick")]);
        sizes(z, &[g]);
        takes(r, g);
        r.read("p", t.out("table"));
        shows(s, &[("g", g), ("r", r)]);
    });
    let mut frames = vec![];
    for fuse in [false, true] {
        let options = Options { fuse, builds: Builds::Wait, ..Options::default() };
        let mut prog = Program::compile_with(&g, &library(&seen), options).unwrap_or_else(|e| panic!("{e:?}"));
        let all = seen.recorded().join("\n");
        assert_eq!(holds(&prog, "g.out -> r.x"), ["twice"], "fuse {fuse}");
        let f = sorted_words(&mut prog);
        let want: Vec<u32> = (0..PIXELS as u32).map(|i| base(i) + 7 * i + 3).collect();
        assert_eq!(named(&f, "r"), &want, "fuse {fuse}");
        frames.push(f);
        if fuse {
            assert!(all.contains("item_pick(") && all.contains("one0::len(n"), "{all}");
            assert_eq!(all.matches("one1::narrow(v, 0)").count(), 1, "narrowed once: {all}");
        }
    }
    assert_eq!(frames[0], frames[1], "built and unbuilt");
}

/// Two readers of one value in one build (the one computed in place in the other), the first
/// taking no part of the two held, the other one of them or both: each has the value in the
/// form its own code takes.
#[test]
fn readers_of_one_value_in_a_build_each_have_the_form_they_take() {
    let seen = Arc::<Seen>::default();
    /// A reader, its words by the base word, and what its build holds.
    type Case = (&'static str, fn(u32) -> u32, &'static [&'static str]);
    let cases: [Case; 2] = [
        ("beside_a", |v| 5 * v, &["two3::narrow(v, 0)", "two3::narrow(v, 1)", "two0::at(n", "two1::at(n"]),
        ("beside_both", |v| 6 * v + 100, &["two3::narrow(v, 0)", "two0::at(n", "two3::at(b"]),
    ];
    for (reader, want, wanted) in cases {
        let mut frames = vec![];
        for how in [How::CpuApart, How::CpuFused] {
            let g = as_how(how, |s| {
                let [z, g, b, r] = nodes_of(s, [("z", "size"), ("g", "give_two"), ("b", "take_none"), ("r", reader)]);
                sizes(z, &[g, b, r]);
                takes(b, g).apart();
                marked(how, takes(r, b));
                r.read("y", g.out("out")).apart();
                shows(s, &[("g", g), ("r", r)]);
            });
            let Some((mut prog, sources)) = compiled(&seen, &g) else { unreachable!() };
            assert_eq!(holds(&prog, "g.out -> b.x"), ["a", "b"], "{reader} {how:?}");
            let f = sorted_words(&mut prog);
            assert_eq!(named(&f, "r"), &expect(want), "{reader} {how:?}");
            frames.push(f);
            if matches!(how, How::CpuFused) {
                let all = sources.join("\n");
                assert!(all.contains("take_none(") && wanted.iter().all(|w| all.contains(w)), "{reader}: {all}");
            }
        }
        assert_eq!(frames[0], frames[1], "{reader}: built and unbuilt");
    }
}

#[test]
fn of_two_parts_only_the_one_read_is_computed_and_held() {
    let seen = Arc::<Seen>::default();
    fn body<'s>(s: &'s Structure, how: How) -> Node<'s> {
        let [z, g, r] = nodes_of(s, [("z", "size"), ("g", "give_two"), ("r", "read_a")]);
        sizes(z, &[g, r]);
        marked(how, takes(r, g));
        shows(s, &[("r", r)]);
        g
    }
    for how in HOWS {
        let read = as_how(how, |s| {
            body(s, how);
        });
        let Some((mut prog, sources)) = compiled(&seen, &read) else { continue };
        seen.counts.a.store(0, Ordering::Relaxed);
        seen.counts.b.store(0, Ordering::Relaxed);
        assert_eq!(sorted_words(&mut prog), [("r".into(), expect(|v| 4 * v))], "{how:?}");
        assert_eq!(holds(&prog, "g.out -> r.x"), ["a"], "{how:?}");
        let all = sources.join("\n");
        assert!(!all.contains("Two3") && !all.contains("Two2") && !all.contains("two3") && !all.contains("two2"), "{how:?}:\n{all}");
        match how {
            How::CpuApart => assert_eq!((seen.counts.a.load(Ordering::Relaxed), seen.counts.b.load(Ordering::Relaxed)), (PIXELS, 0)),
            How::CpuFused => {
                // Computed in place where fused (as fusion computes a writer), `b` nowhere.
                assert!(seen.counts.a.load(Ordering::Relaxed) >= PIXELS && seen.counts.b.load(Ordering::Relaxed) == 0);
                assert!(all.contains("two1::"), "{all}");
            }
            _ => assert!(all.contains("Two1"), "{how:?}:\n{all}"),
        }
    }
    // Shown whole, the value holds both.
    let whole = as_how(How::CpuApart, |s| {
        let g = body(s, How::CpuApart);
        shows(s, &[("g", g)]);
    });
    let Some((mut prog, _)) = compiled(&seen, &whole) else { unreachable!() };
    seen.counts.b.store(0, Ordering::Relaxed);
    let f = sorted_words(&mut prog);
    assert_eq!(f[0].1.len() as u64, 3 * PIXELS, "the shown value holds v, a and b");
    assert_eq!(holds(&prog, "g.out -> r.x"), ["a", "b"]);
    assert_eq!(seen.counts.b.load(Ordering::Relaxed), PIXELS);
}

#[test]
fn a_part_read_only_with_a_feature_is_held_only_with_it_on() {
    let seen = Arc::<Seen>::default();
    // `glow` bound: an optional input existing only with a feature gives it only where bound.
    for how in HOWS {
        // The view requesting the feature: on; not requesting it: off.
        for (shine, parts, want) in [(1, vec!["twice"], expect(|v| 3 * v + 1)), (0, vec![], expect(|v| v))] {
            let viewed = as_how(how, |s| {
                let v = s.input("Vec<Sight<0>>").named("v").field("shine", shine);
                let [z, g, l] = nodes_of(s, [("z", "size"), ("g", "give"), ("l", "lit")]);
                sizes(z, &[g, l]);
                l.read("glow", z.out("size"));
                marked(how, takes(l, g));
                l.read("view", v);
                shows(s, &[("l", l)]);
            });
            let Some((mut prog, sources)) = compiled(&seen, &viewed) else { continue };
            seen.counts.twice.store(0, Ordering::Relaxed);
            assert_eq!(sorted_words(&mut prog), [("l".into(), want)], "{how:?} shine={shine}");
            assert_eq!(holds(&prog, "g.out -> l.x"), parts, "{how:?} shine={shine}");
            let all = sources.join("\n");
            if parts.is_empty() {
                assert!(!all.contains("One1") && !all.contains("one1"), "{how:?} shine={shine}:\n{all}");
                assert_eq!(seen.counts.twice.load(Ordering::Relaxed), 0);
            }
        }
    }
}

#[test]
fn the_demand_crosses_a_late_edge() {
    let seen = Arc::<Seen>::default();
    for how in [How::CpuApart, How::GpuApart] {
        let late = as_how(how, |s| {
            let [z, g, sum] = nodes_of(s, [("z", "size"), ("g", "give"), ("s", "sum")]);
            sizes(z, &[g, sum]);
            takes(sum, g).late();
            shows(s, &[("s", sum)]);
        });
        let Some((mut prog, _)) = compiled(&seen, &late) else { continue };
        assert_eq!(holds(&prog, "g.out -> s.x"), ["twice"], "{how:?}");
        sorted_words(&mut prog);
        assert_eq!(sorted_words(&mut prog), [("s".into(), expect(|v| 3 * v + 1))], "{how:?}");
    }
}

/// Every item of the rounds (each root halved down to 1), and those `next` emits of them.
fn items_of_the_rounds() -> (Vec<u32>, Vec<u32>) {
    let seen: Vec<u32> = ROOTS.iter().flat_map(|&r| std::iter::successors(Some(r), |v| (*v >= 2).then_some(v / 2))).collect();
    let next = seen.iter().filter(|v| **v >= 2).map(|v| v / 2).collect();
    (seen, next)
}

#[test]
fn the_demand_crosses_an_iterated_edge() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let state = Arc::<Seen>::default();
    let (seen, next) = items_of_the_rounds();
    let sorted = |mut v: Vec<u32>| {
        v.sort();
        v
    };
    // A cycle of one function and of two; what is read after the rounds carried round by round,
    // or computed in each (`next` itself, which the cycle reads too).
    // `two`: `a`, carrying, is in the cycle.
    let cycles = [(false, &["r.out -> t.first", "t.next -> t.in"][..]), (true, &["r.out -> t.first", "t.next -> a.x", "a.out -> t.in"])];
    for (two, edges) in cycles {
        let cycle = if two { "through `a`, " } else { "" };
        for (port, items) in [("seen", &seen), ("next", &next)] {
            for how in [How::CpuApart, How::GpuApart] {
                let ran = |readers: &[&str]| {
                    let body = as_how(how, |s| {
                        let [r, t] = nodes_of(s, [("r", "roots"), ("t", "halve")]);
                        if two {
                            let a = s.node("again").named("a");
                            t.read("first", r.out("out"));
                            a.read("x", t.out("next"));
                            t.read("in", a.out("out")).iterated();
                        } else {
                            t.read("first", r.out("out"));
                            t.read("in", t.out("next")).iterated();
                        }
                        for &c in readers {
                            let reader = s.node(c).named(c);
                            reader.read("x", t.out(port));
                            shows(s, &[(c, reader)]);
                        }
                    });
                    let (mut prog, sources) = compiled(&state, &body)?;
                    let after: Vec<String> = readers.iter().map(|c| format!("t.{port} -> {c}.x")).collect();
                    for _ in 0..2 {
                        state.counts.twice.store(0, Ordering::Relaxed);
                        for (name, words) in sorted_words(&mut prog) {
                            let of = |v: &u32| if name == "item_sum" { 3 * v + 1 } else { *v };
                            assert_eq!(sorted(words), sorted(items.iter().map(of).collect()), "{how:?} {cycle}{name}");
                        }
                    }
                    let what = format!("{how:?} {readers:?} of {port}, {cycle}{:?}", held(&prog));
                    let all: Vec<&str> = edges.iter().copied().chain(after.iter().map(String::as_str)).collect();
                    let held: Vec<bool> = all.iter().map(|e| holds(&prog, e) == ["twice"]).collect();
                    Some((held, state.counts.twice.load(Ordering::Relaxed), sources.join("\n"), what))
                };
                let Some((held, computed, all, what)) = ran(&["item_plain"]) else {
                    eprintln!("{how:?}: no GPU, skipped");
                    continue;
                };
                assert!(held.iter().all(|h| !h) && computed == 0, "{what}");
                assert!(!all.contains("One1") && !all.contains("twice"), "{what}:\n{all}");
                for readers in [&["item_sum"][..], &["item_sum", "item_plain"]] {
                    let (held, computed, all, what) = ran(readers).expect("opened before");
                    // On every edge of the cycle (what the fed input starts as is held
                    // alike) and after it; but the passer narrows `next` again, its readers in
                    // the cycle reading no part.
                    let narrowed = port == "next" && two;
                    let want: Vec<bool> = edges.iter().map(|e| !narrowed || *e == "t.next -> a.x").chain(readers.iter().map(|_| true)).collect();
                    assert_eq!(held, want, "{what}");
                    if matches!(how, How::CpuApart) {
                        // Once per item holding it: each round's, and the roots'.
                        assert_eq!(computed as usize, if narrowed { next.len() } else { seen.len() }, "{what}");
                    } else {
                        // `seen`, where nothing reads it, stays narrow.
                        assert!(all.contains("One1") && all.contains("One0") == (port == "next"), "{what}:\n{all}");
                    }
                }
            }
        }
    }
}

#[test]
fn the_demand_crosses_an_asynchronous_edge() {
    let seen = Arc::<Seen>::default();
    let body = built(|s| {
        let made = [("y", "size"), ("z", "size"), ("g", "give"), ("a", "any")];
        let [y, z, g, a] = nodes_of(s, made);
        sizes(y, &[g]);
        sizes(z, &[a]);
        takes(a, g).asynchronous();
        shows(s, &[("a", a)]);
    });
    let (mut prog, _) = compiled(&seen, &body).unwrap();
    assert_eq!(holds(&prog, "g.out -> a.x"), ["twice"]);
    let want = expect(|v| 3 * v + 1);
    let start = std::time::Instant::now();
    while sorted_words(&mut prog)[0].1 != want {
        assert!(start.elapsed().as_secs() < 30, "the producer's values never arrived holding the part");
    }
}

#[test]
fn the_demand_crosses_a_gate_which_carries_the_bytes_held() {
    let seen = Arc::<Seen>::default();
    let bytes = |reader: &str| {
        let body = built(|s| {
            let [z, g, r] = nodes_of(s, [("z", "size"), ("g", "give"), ("r", reader)]);
            sizes(z, &[g, r]);
            takes(r, g).gate(Gate::default().knob("piece", 100_000_000));
            shows(s, &[("r", r)]);
        });
        let (mut prog, _) = compiled(&seen, &body).unwrap();
        let shown = prog.edges().iter().find(|e| e.edge == "g.out -> r.x").map(|e| (e.parts.clone(), e.to_string())).unwrap();
        let before = prog.traffic().relayed();
        let mut out = vec![];
        for _ in 0..3 {
            out = sorted_words(&mut prog);
        }
        (prog.traffic().relayed() - before, shown, out)
    };
    let (narrow, (none, _), plain) = bytes("plain");
    let (wide, (parts, text), sum) = bytes("sum");
    assert_eq!((none, parts), (vec![], vec!["twice"]));
    assert!(text.contains("holds twice") && text.contains("through gate"), "{text}");
    assert_eq!((plain[0].1.clone(), sum[0].1.clone()), (expect(|v| v), expect(|v| 3 * v + 1)));
    assert_eq!(wide - narrow, 3 * PIXELS * 4, "a word more per element crossed: {narrow} against {wide}");
}

#[test]
fn open_functions_carry_the_demand_into_their_callers() {
    let seen = Arc::<Seen>::default();
    let want = vec![("n".to_string(), expect(|v| v)), ("r".to_string(), expect(|v| v)), ("s".to_string(), expect(|v| 3 * v + 1))];
    for how in [How::CpuApart, How::GpuApart] {
        let called = as_how(how, |s| {
            let made = [("z", "size"), ("l", "looks"), ("s", "sample_sum"), ("r", "sample_plain")];
            let [z, l, sum, r] = nodes_of(s, made);
            let [m, n] = nodes_of(s, [("m", "looks"), ("n", "sample_plain")]);
            sizes(z, &[sum, r, n]);
            takes(sum, l);
            takes(r, l);
            takes(n, m);
            shows(s, &[("s", sum), ("r", r), ("n", n)]);
        });
        let Some((mut prog, sources)) = compiled(&seen, &called) else { continue };
        assert_eq!(sorted_words(&mut prog), want, "{how:?}");
        assert_eq!(
            (holds(&prog, "l.out -> s.x"), holds(&prog, "l.out -> r.x"), holds(&prog, "m.out -> n.x")),
            (vec!["twice"], vec!["twice"], vec![]),
            "{how:?}"
        );
        if matches!(how, How::GpuApart) {
            // `n`'s shader, calling `m`'s look, holds nothing of the part.
            let n: Vec<&String> = sources.iter().filter(|s| s.contains("One0") || s.contains("One1")).collect();
            assert!(n.iter().any(|s| s.contains("One0") && !s.contains("One1") && !s.contains("twice")), "{n:?}");
            assert!(n.iter().any(|s| s.contains("One1") && s.contains("e.twice")), "{n:?}");
        }
    }
}

/// A value an input node gives holds the parts its readers read, as any provider's: the caller
/// sets it as the element held (read through a passer, gated, late, by a producer; none read:
/// the element without).
#[test]
fn an_input_node_gives_the_parts_its_readers_read() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let seen = Arc::<Seen>::default();
    // `s`, of component `reader`, reading `i`: through the passer `p` where `passed` (the edge
    // into `s` marked as `how` says), else the edge from `i` marked by `mark`.
    let body = |how: How, reader: &str, passed: bool, mark: fn(Edge<'_>)| {
        as_how(how, |s| {
            let i = s.input("Vec<One<()>>").named("i");
            let [z, sum] = nodes_of(s, [("z", "size"), ("s", reader)]);
            sizes(z, &[sum]);
            if passed {
                let p = s.node("pass").named("p");
                sizes(z, &[p]);
                p.read("x", i);
                marked(how, takes(sum, p));
            } else {
                mark(sum.read("x", i));
            }
            shows(s, &[("s", sum)]);
        })
    };
    let wide: Vec<u32> = (0..PIXELS as u32).flat_map(|i| [base(i), 1000 + i]).collect();
    let narrow: Vec<u32> = (0..PIXELS as u32).map(base).collect();
    let read: Vec<u32> = (0..PIXELS as u32).map(|i| base(i) + 1000 + i).collect();
    for how in HOWS {
        let timings: [(bool, Mark, i32); 4] = [
            (false, |_| {}, 0),
            (true, |_| {}, 0),
            (false, |e| _ = e.gate(Gate::default()), 0),
            (false, |e| _ = e.late(), 1),
        ];
        for (passed, mark, late) in timings {
            for (reader, given, want) in [("sum", &wide, &read), ("plain", &narrow, &narrow)] {
                let body = body(how, reader, passed, mark);
                let Some((mut prog, _)) = compiled(&seen, &body) else { continue };
                let element = InputElement::of("Vec<One<()>>", if reader == "sum" { &["twice"] } else { &[] });
                assert_eq!(prog.input_element("i"), Ok(&element), "{how:?}, {body}");
                prog.set_input("i", &element, given.clone()).unwrap();
                for _ in 0..late {
                    sorted_words(&mut prog);
                }
                assert_eq!(sorted_words(&mut prog), [("s".into(), want.clone())], "{how:?}, {body}");
                let held = held(&prog).into_iter().filter(|(e, _)| e.starts_with("i.value") || e.starts_with("p.")).all(|(_, p)| p == if reader == "sum" { vec!["twice"] } else { vec![] });
                assert!(held, "{how:?}, {body}: {:?}", self::held(&prog));
            }
        }
    }
    // Part of an element is refused, and an element without the part, or with it where none
    // reads it; the empty value holds it too; an asynchronous edge (the
    // caller is the producer) carries the element held.
    let direct = |reader| body(How::CpuApart, reader, false, |_| {});
    let (mut prog, _) = compiled(&seen, &direct("any")).unwrap();
    let (with, without) = (InputElement::of("Vec<One<()>>", &["twice"]), InputElement::of("Vec<One<()>>", &[]));
    assert!(prog.set_input("i", &with, vec![1]).unwrap_err().contains("elements of 2 words"));
    let refused = |p: &mut Program, given: &InputElement| p.set_input("i", given, wide.clone()).unwrap_err();
    assert_eq!(refused(&mut prog, &without), "input node `i` holds `Vec<One<()>>` with twice, given `Vec<One<()>>`");
    let (mut narrow, _) = compiled(&seen, &direct("plain")).unwrap();
    // A value with parts besides is dropped by the fields the stored forms name; these name none.
    assert_eq!(refused(&mut narrow, &with), "`Vec<One<()>>` with twice names no fields to take `Vec<One<()>>`'s words by");
    let produced = body(How::CpuApart, "any", false, |e| _ = e.asynchronous());
    let (mut prog, _) = compiled(&seen, &produced).unwrap();
    assert_eq!(refused(&mut prog, &without), "input node `i` holds `Vec<One<()>>` with twice, given `Vec<One<()>>`");
    prog.set_input("i", &with, wide.clone()).unwrap();
    assert_eq!(sorted_words(&mut prog), [("s".to_string(), read.clone())]);
}

/// Observes, under `seen`, the edge of `p` (compiled from `g`) that `from` is the source of,
/// or no longer.
fn observe(p: &mut Program, g: &BuiltStructure, from: &str, on: bool) -> Result<(), String> {
    let k = g.edges.iter().position(|e| e.from.to_string() == from).unwrap_or_else(|| panic!("no edge from {from}"));
    p.observe(k, on.then_some("seen"))
}

/// The output `name` of a frame's.
fn named<'a>(frame: &'a [(String, Vec<u32>)], name: &str) -> &'a Vec<u32> {
    &frame.iter().find(|o| o.0 == name).unwrap_or_else(|| panic!("no output {name}")).1
}

/// An edge whose readers read no part, observed while the program runs, then no longer: it
/// holds every part, then none; the frames stay as they were, of a generator and of what
/// carries its value alike.
#[test]
fn a_generator_s_edge_observed_while_running_holds_all_parts() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let seen = Arc::<Seen>::default();
    let body = |how: How, passed: bool| {
        as_how(how, |s| {
            let [z, g] = nodes_of(s, [("z", "size"), ("g", "give")]);
            let p = passed.then(|| s.node("pass").named("p"));
            let r = s.node("plain").named("r");
            sizes(z, &[g, r]);
            match p {
                Some(p) => {
                    sizes(z, &[p]);
                    marked(how, takes(p, g));
                    marked(how, takes(r, p));
                }
                None => marked(how, takes(r, g)),
            }
            shows(s, &[("r", r)]);
        })
    };
    let wide: Vec<u32> = (0..PIXELS as u32).flat_map(|i| [base(i), 2 * base(i) + 1]).collect();
    for how in HOWS {
        for (passed, from) in [(false, "g.out"), (true, "g.out"), (true, "p.out")] {
            let text = body(how, passed);
            let Some((mut p, _)) = compiled(&seen, &text) else { continue };
            for round in 0..2 {
                let at = format!("{how:?} {from} round {round}, passed: {passed}");
                for _ in 0..2 {
                    assert_eq!(sorted_words(&mut p), [("r".into(), expect(|v| v))], "{at}");
                }
                observe(&mut p, &text, from, true).unwrap_or_else(|e| panic!("{at}: {e}"));
                for _ in 0..2 {
                    let got = sorted_words(&mut p);
                    assert_eq!((named(&got, "r"), named(&got, "seen")), (&expect(|v| v), &wide), "{at}");
                }
                assert!(held(&p).iter().any(|(e, parts)| e.starts_with(from) && parts == &["twice"]), "{at}: {:?}", held(&p));
                observe(&mut p, &text, from, false).unwrap_or_else(|e| panic!("{at}: {e}"));
                assert!(held(&p).iter().all(|(_, parts)| parts.is_empty()), "{at}: {:?}", held(&p));
            }
        }
    }
}

/// A node whose values hold other parts from now on is made anew with its state; one whose
/// state no words are taken of is not, and the observation is refused, the program as it was.
/// The value a late edge held before is none of the parts now held: the empty value for a frame.
#[test]
fn a_node_made_anew_by_an_observation_keeps_its_state() {
    let seen = Arc::<Seen>::default();
    let text = |node: &str, late: bool| {
        built(|s| {
            let [z, k, r] = nodes_of(s, [("z", "size"), ("k", node), ("r", "any_plain")]);
            sizes(z, &[r]);
            let read = takes(r, k);
            if late {
                read.late();
            }
            shows(s, &[("r", r)]);
        })
    };
    let first = |p: &mut Program| named(&sorted_words(p), "r")[0];
    let plain = text("kept", false);
    let (mut p, _) = compiled(&seen, &plain).unwrap();
    assert_eq!([first(&mut p), first(&mut p)], [1, 2]);
    observe(&mut p, &plain, "k.out", true).unwrap();
    let got = sorted_words(&mut p);
    assert_eq!((named(&got, "r")[0], named(&got, "seen")), (3, &vec![3, 7]));
    observe(&mut p, &plain, "k.out", false).unwrap();
    assert_eq!(first(&mut p), 4);
    let late = text("kept", true);
    let (mut p, _) = compiled(&seen, &late).unwrap();
    assert_eq!([first(&mut p), first(&mut p), first(&mut p)], [0, 1, 2]);
    observe(&mut p, &late, "k.out", true).unwrap();
    assert_eq!([first(&mut p), first(&mut p), first(&mut p)], [0, 4, 5]);
    let stuck = text("stuck", false);
    let (mut p, _) = compiled(&seen, &stuck).unwrap();
    assert_eq!(first(&mut p), 1);
    let why = observe(&mut p, &stuck, "k.out", true).expect_err("its state was lost");
    assert!(why.contains("`k` would be made anew"), "{why}");
    assert_eq!(first(&mut p), 2);
}

/// An input's edge observed while the program runs: the input holds every part, and tells so;
/// the value set before is none of it (the empty value until set again); no longer observed,
/// it holds none again. Read in the frame, or by a program of its own (the caller the
/// producer), where what waited is dropped.
#[test]
fn an_input_s_edge_observed_while_running_holds_all_parts() {
    let seen = Arc::<Seen>::default();
    let free = seen.clone();
    within(std::time::Duration::from_secs(60), move || free.let_go(), move || {
        let wide: Vec<u32> = (0..PIXELS as u32).flat_map(|i| [base(i), 1000 + i]).collect();
        let narrow: Vec<u32> = (0..PIXELS as u32).map(base).collect();
        let (with, without) = (InputElement::of("Vec<One<()>>", &["twice"]), InputElement::of("Vec<One<()>>", &[]));
        let marks: [(&str, Mark); 3] = [
            ("", |_| {}),
            ("gate", |e| _ = e.gate(Gate::default())),
            ("async", |e| _ = e.asynchronous()),
        ];
        for (mark, set) in marks {
            let text = built(|s| {
                let i = s.input("Vec<One<()>>").named("i");
                let [z, sum] = nodes_of(s, [("z", "size"), ("s", "any_plain")]);
                sizes(z, &[sum]);
                set(sum.read("x", i));
                shows(s, &[("s", sum)]);
            });
            let (mut p, _) = compiled(&seen, &text).unwrap();
            for round in 0..2 {
                let at = format!("{mark}, round {round}");
                assert_eq!(p.input_element("i"), Ok(&without), "{at}");
                p.set_input("i", &without, narrow.clone()).unwrap();
                assert_eq!(sorted_words(&mut p), [("s".into(), narrow.clone())], "{at}");
                // Waiting on the asynchronous edge.
                p.set_input("i", &without, narrow.clone()).unwrap();
                observe(&mut p, &text, "i.value", true).unwrap_or_else(|e| panic!("{at}: {e}"));
                assert_eq!(p.input_element("i"), Ok(&with), "{at}");
                for _ in 0..2 {
                    let got = sorted_words(&mut p);
                    assert_eq!((named(&got, "s"), named(&got, "seen")), (&vec![0; narrow.len()], &vec![]), "{at}");
                }
                assert!(p.set_input("i", &without, narrow.clone()).is_err(), "{at}");
                p.set_input("i", &with, wide.clone()).unwrap();
                let got = sorted_words(&mut p);
                assert_eq!((named(&got, "s"), named(&got, "seen")), (&narrow, &wide), "{at}");
                observe(&mut p, &text, "i.value", false).unwrap_or_else(|e| panic!("{at}: {e}"));
            }
        }
    });
}

/// An edge from or within a producer, observed while it runs: the producer, compiled anew on
/// its thread, gives every part from then on, what it gave before read as nothing.
#[test]
fn a_producer_s_edge_observed_while_running_holds_all_parts() {
    let seen = Arc::<Seen>::default();
    let wide: Vec<u32> = (0..PIXELS as u32).flat_map(|i| [base(i), 2 * base(i) + 1]).collect();
    let body = built(|s| {
        let made = [("y", "size"), ("z", "size"), ("g", "give"), ("p", "pass")];
        let [y, z, g, p] = nodes_of(s, made);
        let a = s.node("any_plain").named("a");
        sizes(y, &[g, p]);
        sizes(z, &[a]);
        takes(p, g);
        takes(a, p).asynchronous();
        shows(s, &[("a", a)]);
    });
    for from in ["g.out", "p.out"] {
        let (mut p, _) = compiled(&seen, &body).unwrap();
        // Frames until the output's value, and the observed one's, are seen.
        let arrives = |p: &mut Program, seen: bool, at: &str| {
            let (mut value, mut shown) = (false, !seen);
            let start = std::time::Instant::now();
            while !(value && shown) {
                assert!(start.elapsed().as_secs() < 30, "{at}: never arrived");
                let got = sorted_words(p);
                let a = named(&got, "a");
                assert!(*a == expect(|v| v) || a.iter().all(|v| *v == 0), "{at}: {a:?}");
                value |= *a == expect(|v| v);
                if seen {
                    let s = named(&got, "seen");
                    assert!(s.is_empty() || *s == wide, "{at}: {s:?}");
                    shown |= *s == wide;
                }
            }
        };
        for round in 0..3 {
            arrives(&mut p, false, &format!("{from}, round {round}"));
            observe(&mut p, &body, from, true).unwrap_or_else(|e| panic!("{from}: {e}"));
            arrives(&mut p, true, &format!("{from} observed, round {round}"));
            observe(&mut p, &body, from, false).unwrap_or_else(|e| panic!("{from}: {e}"));
        }
    }
}

/// What the handle of the observed open functions gives in one frame beside `r`, what their
/// reader gave: the same value at each index, with its part; or the empty value, 0.
fn seen_through_the_handle(p: &Program, r: &[u32], at: &str) {
    let h = p.handle("seen").unwrap_or_else(|e| panic!("{at}: {e}"));
    let look = h.downcast_ref::<p::Looks<W>>().unwrap_or_else(|| panic!("{at}: not the functions with the part"));
    for (i, &v) in r.iter().enumerate() {
        let x = look.look(i as u32, SIZE);
        assert_eq!((x.v, x.twice.0), (v, if r[0] == 0 { 0 } else { 2 * v + 1 }), "{at}, {i}");
    }
}

/// Open functions on an edge whose reader reads no part, observed while the program runs, then
/// no longer: they hold every part, then none, over a state that goes on (counted natively or
/// on the GPU, called natively or there); a late edge's are empty for a frame, as no functions
/// of the parts now held were there the frame before.
#[test]
fn open_functions_observed_while_running_hold_all_parts_over_the_state_they_had() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let seen = Arc::<Seen>::default();
    let body = |how: How, timing: fn(Edge<'_>)| {
        as_how(how, |s| {
            let made = [("z", "size"), ("k", "counting"), ("s", "sample_plain")];
            let [z, k, sum] = nodes_of(s, made);
            sizes(z, &[sum]);
            timing(sum.read("x", k.out("look")));
            shows(s, &[("s", sum)]);
        })
    };
    let timings: [(u32, &str, Mark); 3] = [
        (0, "", |_| {}),
        (1, "late", |e| _ = e.late()),
        (0, "gate", |e| _ = e.gate(Gate::default())),
    ];
    for how in [How::CpuApart, How::GpuApart] {
        for (late, timing, mark) in timings {
            for placed in [[true, true], [true, false], [false, true]] {
                // Where the node and its reader run.
                let mut text = body(how, mark);
                for (id, here) in ["k", "s"].into_iter().zip(placed) {
                    if !here {
                        node_mut(&mut text, id).unit = None;
                    }
                }
                let Some((mut p, _)) = compiled(&seen, &text) else { continue };
                // The count the reader's functions are over in frame `n` (from 1), 0 empty.
                let mut n = 0;
                let mut step = |p: &mut Program, empty: bool, at: &str| {
                    n += 1;
                    let count = if empty { 0 } else { n - late };
                    let want = if count == 0 { vec![0; PIXELS as usize] } else { expect(|v| v + count) };
                    let got = sorted_words(p);
                    assert_eq!(*named(&got, "s"), want, "{at}, frame {n}");
                    want
                };
                for round in 0..2 {
                    let at = format!("{how:?}, {placed:?}, {timing}, round {round}");
                    step(&mut p, late == 1 && round > 0, &at);
                    step(&mut p, false, &at);
                    observe(&mut p, &text, "k.look", true).unwrap_or_else(|e| panic!("{at}: {e}"));
                    assert!(held(&p).iter().any(|(e, parts)| e.starts_with("k.look") && parts == &["twice"]), "{at}: {:?}", held(&p));
                    let handed = p.handles().into_iter().all(|(_, h)| h.is_ok());
                    for k in 0..3 {
                        let r = step(&mut p, late == 1 && k == 0, &at);
                        if handed {
                            seen_through_the_handle(&p, &r, &at);
                        }
                    }
                    observe(&mut p, &text, "k.look", false).unwrap_or_else(|e| panic!("{at}: {e}"));
                    assert!(held(&p).iter().all(|(_, parts)| parts.is_empty()), "{at}: {:?}", held(&p));
                }
            }
        }
    }
}

/// Open functions between programs or within a producer, observed while it runs: each value
/// arrives in order over the state that goes on, with every part; none of the parts before
/// is called.
#[test]
fn open_functions_of_a_producer_observed_while_running_hold_all_parts() {
    let seen = Arc::<Seen>::default();
    // `k`'s look crossing into `s`, or called within the producer `r`, whose words `h` passes on.
    let body = |how: How, inside: bool| {
        let mut g = as_how(how, |s| {
            if inside {
                let made = [("z", "size"), ("k", "counting"), ("r", "sample_plain"), ("h", "hand")];
                let [z, k, r, h] = nodes_of(s, made);
                sizes(z, &[r]);
                r.read("x", k.out("look"));
                takes(h, r).asynchronous();
                s.output(h.out("out")).named("s");
            } else {
                let made = [("y", "size"), ("z", "size"), ("k", "counting"), ("s", "sample_plain")];
                let [_, z, k, sum] = nodes_of(s, made);
                sizes(z, &[sum]);
                sum.read("x", k.out("look")).asynchronous();
                shows(s, &[("s", sum)]);
            }
        });
        let here = |n: &mut NodeSpec| n.component == "hand" || n.component == "counting";
        g.nodes.iter_mut().filter_map(|n| here(n).then_some(n)).for_each(|n| n.unit = None);
        g
    };
    for how in [How::CpuApart, How::GpuApart] {
        for inside in [false, true] {
            let text = body(how, inside);
            let Some((mut p, _)) = compiled(&seen, &text) else { continue };
            let mut last = 0;
            let mut arrive = |p: &mut Program, seen: bool, at: &str| {
                let start = std::time::Instant::now();
                let (mut came, mut shown) = (0, 0);
                while came < 3 || (seen && shown < 2) {
                    assert!(start.elapsed().as_secs() < 30, "{at}: {came} came, {shown} shown");
                    let got = sorted_words(p);
                    let r = named(&got, "s");
                    let count = r.first().map_or(0, |v| v.saturating_sub(base(0)));
                    if count > 0 {
                        assert_eq!(*r, expect(|v| v + count), "{at}");
                        assert!(count > last, "{at}: {count} after {last}");
                        last = count;
                        came += 1;
                    }
                    if !seen {
                        continue;
                    }
                    let h = p.handle("seen").unwrap_or_else(|e| panic!("{at}: {e}"));
                    let look = h.downcast_ref::<p::Looks<W>>().unwrap_or_else(|| panic!("{at}: not the functions with the part"));
                    let x = look.look(0, SIZE);
                    assert_eq!(x.twice.0, if x.v == 0 { 0 } else { 2 * x.v + 1 }, "{at}");
                    assert!(inside || x.v == if count > 0 { base(0) + count } else { 0 }, "{at}: {x:?} beside {count}");
                    shown += u32::from(x.v != 0);
                }
            };
            for round in 0..2 {
                let at = format!("{how:?}, inside {inside}, round {round}");
                arrive(&mut p, false, &at);
                observe(&mut p, &text, "k.look", true).unwrap_or_else(|e| panic!("{at}: {e}"));
                arrive(&mut p, true, &format!("{at}, observed"));
                observe(&mut p, &text, "k.look", false).unwrap_or_else(|e| panic!("{at}: {e}"));
            }
        }
    }
}

/// A node whose state is the GPU's, made anew as its values hold other parts, goes on from that
/// state, read as a value (in the frame and late) and by open functions called natively.
#[test]
fn a_node_whose_state_is_the_gpus_is_made_anew_with_it() {
    let seen = Arc::<Seen>::default();
    for (late, timing) in [(0, ""), (1, "late")] {
        let text = built(|s| {
            let gpu = s.unit(&["gpu"]);
            let z = s.node("size").named("z");
            let k = s.node("counting").named("k").within(gpu);
            let [r, sum] = nodes_of(s, [("r", "any_plain"), ("s", "sample_plain")]);
            sizes(z, &[r, sum]);
            let read = takes(r, k);
            if late == 1 {
                read.late();
            }
            sum.read("x", k.out("look"));
            shows(s, &[("r", r), ("s", sum)]);
        });
        let Some((mut p, _)) = compiled(&seen, &text) else { return eprintln!("SKIPPED: no GPU") };
        let mut n = 0;
        let mut step = |p: &mut Program, empty: bool, observed: bool, at: &str| {
            n += 1;
            let got = sorted_words(p);
            let count = if empty { 0 } else { n - late };
            assert_eq!(named(&got, "r")[0], count, "{at}, frame {n}");
            assert_eq!(*named(&got, "s"), expect(|v| v + n), "{at}, frame {n}");
            if observed && count > 0 {
                assert_eq!(*named(&got, "seen"), [count, 2 * count + 1], "{at}, frame {n}");
            }
        };
        for round in 0..2 {
            let at = format!("{timing}, round {round}");
            for k in 0..2 {
                step(&mut p, late == 1 && k == 0, false, &at);
            }
            observe(&mut p, &text, "k.out", true).unwrap_or_else(|e| panic!("{at}: {e}"));
            for k in 0..3 {
                step(&mut p, late == 1 && k == 0, true, &at);
            }
            observe(&mut p, &text, "k.out", false).unwrap_or_else(|e| panic!("{at}: {e}"));
        }
    }
}

/// An observation changing what two producers and the frame hold, where making a node of one
/// of them anew with its state crashes: refused, every one of them as it was (no value lost,
/// the edges as before), and made where it crashes no more. Where a node crashes when the
/// object running before is dropped, all have taken over: the next frame gives the crash.
#[test]
fn an_observation_changes_every_producer_or_none() {
    let seen = Arc::<Seen>::default();
    let free = seen.clone();
    // Over twenty steps, each failing after 30 s of its own.
    within(std::time::Duration::from_secs(240), move || free.let_go(), move || {
        // `k`'s producer is read by that of `a`, whose values reach `b` in the frame.
        let text = &relayed("b", false);
        let arrive = |p: &mut Program, last: &mut u32, each: bool, at: &str| {
            let start = std::time::Instant::now();
            let mut came = 0;
            while came < 3 {
                assert!(start.elapsed().as_secs() < 30, "{at}: after {last}");
                let v = named(&sorted_words(p), "r")[0];
                if v > 0 {
                    assert!(if each { v == *last + 1 } else { v > *last }, "{at}: {v} after {last}");
                    *last = v;
                    came += 1;
                }
            }
        };
        for node in [1, 2] {
            for how in [1, 2, 3] {
                let at = format!("node {node}, crash {how}");
                let (mut p, _) = compiled(&seen, text).unwrap();
                let mut last = 0;
                for on in [true, false] {
                    arrive(&mut p, &mut last, false, &at);
                    let before = held(&p);
                    seen.crash.store(10 * node + how, Ordering::SeqCst);
                    let why = observe(&mut p, text, "b.out", on).expect_err("made anew");
                    assert!(why.contains("planted crash"), "{at}: {why}");
                    assert_eq!(seen.crash.load(Ordering::SeqCst), 0, "{at}");
                    assert_eq!(held(&p), before, "{at}");
                    arrive(&mut p, &mut last, true, &format!("{at}, refused"));
                    observe(&mut p, text, "b.out", on).unwrap_or_else(|e| panic!("{at}: {e}"));
                    assert!(held(&p) != before, "{at}");
                }
                arrive(&mut p, &mut last, false, &at);
            }
        }
        let (mut p, _) = compiled(&seen, text).unwrap();
        arrive(&mut p, &mut 0, false, "first");
        seen.crash.store(14, Ordering::SeqCst);
        observe(&mut p, text, "b.out", true).unwrap();
        assert!(held(&p).iter().filter(|(e, _)| !e.starts_with("z.")).all(|(_, parts)| parts == &["twice"]), "{:?}", held(&p));
        let start = std::time::Instant::now();
        let failure = loop {
            match p.next_values() {
                Ok(_) => assert!(start.elapsed().as_secs() < 30, "the crash was not shown"),
                Err(f) => break f,
            }
        };
        assert!(failure.reason.contains("planted crash"), "{failure}");
    });
}

/// An observation asked while a run of one of two producers is under way, which then crashes:
/// refused saying why, the program as it was, and failed by that crash.
#[test]
fn an_observation_is_refused_where_a_run_under_way_fails() {
    let seen = Arc::<Seen>::default();
    let free = seen.clone();
    within(std::time::Duration::from_secs(60), move || free.let_go(), move || {
        let text = &relayed("c", true);
        for (node, at) in [(1, "a.relay"), (2, "c.relay")] {
            let (mut p, _) = compiled(&seen, text).unwrap();
            seen.held.store(false, Ordering::SeqCst);
            seen.go_on.store(false, Ordering::SeqCst);
            seen.hold.store(node, Ordering::SeqCst);
            let start = std::time::Instant::now();
            while !seen.held.load(Ordering::SeqCst) {
                assert!(start.elapsed().as_secs() < 30, "{at}: no run");
                sorted_words(&mut p);
            }
            let before = held(&p);
            let asked = p.asked_in_runs();
            let asked_before = asked.count();
            let go_on = seen.clone();
            std::thread::spawn(move || {
                // Once the observation waits for the run to end (30 s bound a hang).
                let start = std::time::Instant::now();
                while asked.count() == asked_before && start.elapsed().as_secs() < 30 {
                    std::thread::yield_now();
                }
                go_on.go_on.store(true, Ordering::SeqCst);
            });
            let why = observe(&mut p, text, "c.out", true).expect_err("the run failed");
            assert!(why.contains(at) && why.contains("planted crash of a run"), "{why}");
            assert_eq!(held(&p), before, "{at}");
            assert!(p.edges().iter().all(|e| e.observed.is_none()), "{at}");
            // A producer's failure reaches the frame through the producer reading it.
            let failure = loop {
                match p.next_values() {
                    Ok(_) => assert!(start.elapsed().as_secs() < 30, "{at}: the crash was not shown"),
                    Err(f) => break f,
                }
            };
            assert!(failure.at == at && failure.reason.contains("planted crash of a run"), "{failure}");
            assert!(observe(&mut p, text, "c.out", true).unwrap_err().contains("planted crash of a run"), "{at}");
        }
    });
}

/// A reader of a part bound to an input node of another type, or of a type the library has
/// not: refused for the type.
#[test]
fn an_input_of_another_type_is_refused_for_the_type() {
    let seen = Arc::<Seen>::default();
    for (ty, why) in [("Vec<u32>", "mismatched types"), ("NoSuchType", "no stored type `NoSuchType`")] {
        let e = refused(&seen, &built(|s| {
            let i = s.input(ty).named("i");
            let [z, sum] = nodes_of(s, [("z", "size"), ("s", "sum")]);
            sizes(z, &[sum]);
            sum.read("x", i);
            shows(s, &[("s", sum)]);
        }));
        assert!(e.contains(why) && !e.contains("on demand"), "{e}");
    }
}

#[test]
fn a_provider_split_over_two_devices_joins_the_element_held() {
    let seen = Arc::<Seen>::default();
    for reader in ["sum", "plain"] {
        let body = built(|s| {
            let both = s.unit(&["cpu", "gpu"]).named("both");
            let z = s.node("size").named("z");
            let g = s.node("give").named("g").within(both).on(&["cpu", "gpu"]);
            let sum = s.node(reader).named("s");
            sizes(z, &[g, sum]);
            takes(sum, g);
            shows(s, &[("s", sum)]);
        });
        let Some((mut prog, sources)) = compiled(&seen, &body) else {
            eprintln!("no GPU: skipped");
            return;
        };
        let want = if reader == "sum" { expect(|v| 3 * v + 1) } else { expect(|v| v) };
        assert_eq!(sorted_words(&mut prog), [("s".into(), want)], "{reader}");
        let all = sources.join("\n");
        assert_eq!(all.contains("One1"), reader == "sum", "{reader}:\n{all}");
    }
}

/// A reader of a part bound to a node whose port states no part (`give` with its output
/// holding none): refused as not fitting (the wiring asks what the giver does not offer), not
/// as a fault.
#[test]
fn a_part_not_given_on_demand_is_refused_as_unfit() {
    let seen = Arc::<Seen>::default();
    let mut lib = library(&seen);
    let c = seen.counts.clone();
    lib.components_mut().push((
        "bare",
        mr_core::component_maker(move || Component { outputs: vec![one("out")], ..give(c.clone()) }),
    ));
    let g = built(|s| {
        let [z, b, sum] = nodes_of(s, [("z", "size"), ("b", "bare"), ("s", "sum")]);
        sizes(z, &[b, sum]);
        takes(sum, b);
        shows(s, &[("s", sum)]);
    });
    let e = Program::compile_with(&g, &lib, Options::default()).err().expect("refused");
    let said = said(&e);
    assert!(said.contains("does not give on demand"), "{said}");
    assert!(e.iter().all(|i| i.unfit), "{said}");
}

/// A reader of a part bound to a node of no known component: refused for the component, not
/// for a part nobody gives.
#[test]
fn an_unknown_giver_is_refused_for_itself_not_for_the_part() {
    let seen = Arc::<Seen>::default();
    let unknown = built(|s| {
        let [z, g, sum] = nodes_of(s, [("z", "size"), ("g", "no_such_component"), ("s", "sum")]);
        sizes(z, &[sum]);
        takes(sum, g);
        shows(s, &[("s", sum)]);
    });
    let why = refused(&seen, &unknown);
    assert!(why.contains("no_such_component") && !why.contains("on demand"), "{why}");
}

/// The library's first technique with `has`: never a reference, whose copy planted beside it
/// would be a second one, nothing saying which judges.
fn technique(has: impl Fn(&Component) -> bool) -> Option<Component> {
    let of = mr_core::meta::meanings(&mr_parts::library());
    of.into_iter().find(|(_, c, m)| *m == Some(mr_core::Meaning::Compared) && has(c)).map(|(_, c, _)| c)
}

/// A technique of the library reading a part only with a feature, changed by `change`; it states no
/// rounding, which may be one without a feature the change takes away.
fn reading_with(change: impl FnOnce(&mut Component)) -> Component {
    let with = |p: &Port| p.reads.iter().any(|(_, f)| f.is_some());
    let mut c = technique(|c| c.inputs.iter().any(with)).expect("a part read only with a feature");
    c.loss = mr_core::Loss::Design;
    change(&mut c);
    c
}

/// A part its providers give on demand, read only with a feature, declares that feature, as a
/// port existing only with it does: also one nothing else declares, or one its ports exist with
/// no longer. A part its input nodes state, read only with a feature none of the component's
/// ports declares, is refused, naming port, part and feature.
#[test]
fn a_part_read_with_a_feature_declares_it() {
    fn undeclared() -> Component {
        reading_with(|c| c.inputs.iter_mut().flat_map(|p| &mut p.reads).for_each(|(_, f)| *f = f.map(|_| SHINE)))
    }
    fn of_others() -> Component {
        // Its optional inputs existing only with a feature go (they count to no node type, and
        // would once they exist always); the others exist always.
        reading_with(|c| {
            retain_inputs(c, |p| p.only_with.is_empty() || p.need != mr_core::Need::Optional);
            c.inputs.iter_mut().chain(&mut c.outputs).for_each(|p| p.only_with.clear())
        })
    }
    fn as_read() -> Component {
        reading_with(|_| ())
    }
    fn stated() -> Component {
        let of_view = |p: &Port| p.reads.iter().any(|(r, _)| p.parts.as_ref().is_some_and(|t| t.stated.contains(r)));
        let mut c = technique(|c| c.inputs.iter().any(of_view)).expect("a stated part read");
        let p = c.inputs.iter_mut().find(|p| of_view(p)).expect("found");
        let stated = p.parts.as_ref().expect("parts").stated;
        p.reads.iter_mut().filter(|(r, _)| stated.contains(r)).for_each(|(_, f)| *f = Some(SHINE));
        c
    }
    let said = |make: fn() -> Component| {
        let mut lib = mr_parts::library();
        lib.components_mut().push(("planted", mr_core::component_maker(make)));
        mr_core::meta::refused(&lib)
    };
    let read = |c: &Component| -> (&'static str, &'static str, Feature) {
        c.inputs.iter().find_map(|p| p.reads.iter().find_map(|(part, f)| f.map(|f| (p.name, *part, f)))).expect("a read")
    };
    for make in [as_read, undeclared, of_others] {
        assert_eq!(said(make), Vec::<String>::new(), "a part given on demand");
        let c = make();
        let (port, _, feature) = read(&c);
        let p = c.inputs.iter().find(|p| p.name == port).expect("its port");
        assert!(p.features().contains(&feature), "{port} declares {}", feature.name);
    }
    let c = stated();
    let of_view = |p: &&Port| p.reads.iter().any(|(_, f)| *f == Some(SHINE));
    let p = c.inputs.iter().find(of_view).expect("the stated part read");
    let part = p.reads.iter().find(|(_, f)| *f == Some(SHINE)).expect("read").0;
    let why = format!("input `{}` reads the part `{part}` only with `shine`, a feature none of its ports declares", p.name);
    let said = said(stated);
    assert!(said.len() == 1 && said[0].contains("`planted`") && said[0].contains(&why), "{said:?}");
}

/// A feature an input declares by reading a part given on demand only with it is supported by
/// an output written from that input only where every input of its node existing only with the
/// feature is fed: an optional one left unbound leaves the feature unsupported, bound gives it.
/// A feature nothing existing only with it needs (here the read's feature planted as one no port
/// exists only with) is supported by the read alone.
#[test]
fn a_feature_read_with_is_supported_only_where_what_exists_with_it_is_fed() {
    use mr_core::features::supported_by;
    let lib = mr_parts::library();
    // A component, an output, the input reading a part on demand with a feature, the feature.
    let found = lib.components().iter().map(|(_, c)| c()).find_map(|c| {
        let (i, f) = c.inputs.iter().enumerate().find_map(|(i, input)| {
            let needed = |f: &Feature| c.inputs.iter().any(|o| o.need == mr_core::Need::Optional && o.exists_with() == [*f]);
            input.read_with().into_iter().find(needed).filter(|_| input.need != mr_core::Need::Optional).map(|f| (i, f))
        })?;
        let p = (0..c.outputs.len()).find(|&p| c.functions.iter().any(|g| g.writes_output(p) && g.reads_input(i)))?;
        Some((c, p, i, f))
    });
    let (mut c, p, i, f) = found.expect("a part read on demand with a feature an optional input exists only with");
    assert!(!supported_by(&c, p, |_| false).contains(f.name), "{}: its optional input unbound", f.name);
    assert!(supported_by(&c, p, |_| true).contains(f.name), "{}: every input bound", f.name);
    c.inputs[i].reads.iter_mut().filter(|(_, g)| *g == Some(f)).for_each(|(_, g)| *g = Some(SHINE));
    assert!(supported_by(&c, p, |_| false).contains(SHINE.name), "a feature nothing exists only with");
}

/// An optional input existing with two features together, left unbound, takes away the one it adds
/// to the other: where another input exists with the first alone, the node does that one all the
/// same; where each has an input of its own, or neither, both are lost.
#[test]
fn an_input_of_two_features_left_unbound_loses_the_one_it_adds() {
    use mr_core::{Port, features::supported_by};
    const OTHER: Feature = Feature { name: "other", ..SHINE };
    let word = |name| Port::of::<u32>(name);
    let supports = |more: Vec<Port>, bound: bool| {
        let both = word("both").only_with(SHINE).only_with(OTHER).optional();
        let inputs: Vec<Port> = more.into_iter().chain([both]).collect();
        let reads = (0..inputs.len()).map(|input| Read::Input { input, how: Access::AtAny }).collect();
        let writes = vec![Write::Output { port: 0, how: mr_core::Out::One }];
        let functions = vec![FnDecl { reads, writes, ..FnDecl::new("f", Domain::Once) }];
        let c = Component { inputs, outputs: vec![word("out")], functions, ..mr_parts::library().component("face_shade").unwrap() };
        Vec::from_iter(supported_by(&c, 0, |_| bound))
    };
    let [shine, other] = [SHINE, OTHER].map(|f| move || word(f.name).only_with(f));
    assert_eq!(supports(vec![shine()], false), [SHINE.name], "the first has an input alone");
    assert!(supports(vec![shine(), other()], false).is_empty(), "each has an input alone");
    assert!(supports(vec![], false).is_empty(), "neither has");
    for more in [vec![shine()], vec![shine(), other()], vec![]] {
        assert_eq!(supports(more, true), [OTHER.name, SHINE.name], "bound");
    }
}

/// Hits are one type for every set of their parts, and so is every node object reading or
/// giving them: made holding none of the parts, every one and each alone (2 + n sets, n the
/// parts declared), each is of one type, so the code over hits is built once, not once per set
/// (a part more would double it).
#[test]
fn hits_and_their_node_objects_are_one_type_for_every_set_of_parts() {
    use mr_core::AsAny;
    let lib = mr_parts::library();
    // The field of hits: what the shipped spine's walk of rays gives, so this file names no part.
    let spine = mr_testing::structure("spine");
    let end = &spine.edges.iter().find(|e| e.from.port == "hits").expect("hits in the spine").from;
    let giver = lib.component(&spine.nodes.iter().find(|n| n.id == end.node).expect("a node").component).expect("listed");
    let field = giver.outputs.into_iter().find(|p| p.name == end.port).expect("its output");
    let parts = field.parts.clone().expect("a type stating parts");
    let names: Vec<&'static str> = parts.parts.iter().map(|p| p.name).collect();
    let n = names.len() as u32;
    let sets: Vec<u32> = [0, (1 << n) - 1].into_iter().chain((0..n).map(|k| 1 << k)).collect();
    let held = |bits: u32| -> Vec<&'static str> {
        names.iter().enumerate().filter(|(k, _)| bits >> k & 1 == 1).map(|(_, &p)| p).collect()
    };
    let one = |mut types: Vec<std::any::TypeId>| {
        types.sort_unstable();
        types.dedup();
        types.len() == 1
    };
    let ports = sets.iter().map(|&b| field.holding(b).typed()).collect();
    assert!(one(ports), "a type of hits per set of {names:?}");
    let of_hits = |p: &Port| {
        p.parts.as_ref().is_some_and(|ps| ps.parts.iter().map(|t| t.name).eq(names.iter().copied()))
    };
    let mut holding = 0;
    for (name, make) in lib.components() {
        let c = make();
        let ins: Vec<usize> = (0..c.inputs.len()).filter(|&i| of_hits(&c.inputs[i])).collect();
        let outs: Vec<usize> = (0..c.outputs.len()).filter(|&o| of_hits(&c.outputs[o])).collect();
        if ins.is_empty() && outs.is_empty() {
            continue;
        }
        holding += 1;
        let made = |bits: u32| {
            let at = |ports: &[usize]| {
                ports.iter().flat_map(|&i| held(bits).into_iter().map(move |p| (i, p))).collect()
            };
            let (held_in, held_out) = (at(&ins), at(&outs));
            let knobs = mr_core::Knobs { held_in, held_out, ..mr_core::Knobs::checked(&c) };
            (c.new)(&knobs).as_any().type_id()
        };
        let types = sets.iter().map(|&b| made(b)).collect();
        assert!(one(types), "component `{name}`: a type of node object per set of {names:?}");
    }
    assert!(holding >= 40, "the library's components reading or giving hits: {holding}");
}
