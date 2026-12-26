//! Optional functions of an edge type, chosen at compile time, and adapters. With planted parts:
//! a type of open functions (a table of values, `get(k)`) stating the optional `zero(lo, hi)`
//! (are all values in `lo..hi` zero?) with a default and an adapter, and `top()` with no
//! adapter; a provider offering `zero` and one not; a reader with code with `zero` and code
//! without (which code is built follows the provider: its calls of `get` on the CPU, its shader
//! on the GPU, where the other code leaves no trace), a reader requiring `zero` (the
//! provider's own or the adapter, equal results, also on a work group and in a frame with no
//! value yet), a reader requiring `top` of a provider lacking it refused, and one requiring `rest`
//! where the API its code runs in has no adapter. With the library: the spine's walk over a storage offering `empty` and
//! one not (each storage's own `empty` is the component checks'), on the CPU and the GPU, fused and not, equal to the spine as shipped, the choice reported
//! per edge and seen in the shader.
use mr_testing::{structure, recorded, stored_words, unopened};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use mr_core::{
    Access, Builds, Component, Domain, DynNode, Extent, FnDecl, FnGiven, Given, BuiltStructure, Io, Library,
    Options, Out, Port, Read, TypeFn, Write,
};
use mr_parts::{image::Image, planted};
use mr_core::structure::Structure;
use mr_testing::placed;
use mr_testing::built;

/// The planted table's values; `get(k)` is 0 past them.
const DATA: [u32; 16] = [0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 9];
const N: u32 = DATA.len() as u32;

/// What the planted providers count and the recording back end records: one per library, so
/// tests run side by side.
#[derive(Default)]
struct Seen {
    /// Calls of `get` on the CPU.
    gets: AtomicU64,
    /// The sources of the shaders the text API built since the last call of [`Seen::recorded`].
    sources: recorded::Sources,
}

impl Seen {
    fn recorded(&self) -> Vec<String> {
        std::mem::take(&mut *self.sources.lock().unwrap())
    }
}

trait Table {
    fn get(&self, k: u32) -> u32;
    /// Optional: `true` only if every value in `lo..hi` is 0; the default cannot say.
    fn zero(&self, lo: u32, hi: u32) -> bool {
        let _ = (lo, hi);
        false
    }
    /// Optional: `true` only if every value from `k` on is 0; the default cannot say.
    fn rest(&self, k: u32) -> bool {
        let _ = k;
        false
    }
}

type TableValue = Arc<dyn Table + Send + Sync>;

fn apis() -> (&'static str, &'static str) {
    mr_parts::planted::apis(&mr_parts::library())
}

/// What `zero`'s adapter answers: every value asked.
fn zero_adapted(t: &(dyn Table + Send + Sync), lo: u32, hi: u32) -> bool {
    (lo..hi.min(N)).all(|k| t.get(k) == 0)
}

/// A table giving `zero` by its adapter.
struct Zeroed(TableValue);

impl Table for Zeroed {
    fn get(&self, k: u32) -> u32 {
        self.0.get(k)
    }
    fn zero(&self, lo: u32, hi: u32) -> bool {
        zero_adapted(&*self.0, lo, hi)
    }
    fn rest(&self, k: u32) -> bool {
        self.0.rest(k)
    }
}

/// The table `v` giving `zero` by its adapter, natively.
fn zeroed(v: &mr_core::Value) -> mr_core::Value {
    Box::new(Arc::new(Zeroed(v.downcast_ref::<TableValue>().expect("a table").clone())) as TableValue)
}

const ZERO_DEFAULT: &str = "fn $self.PORT.zero(lo: u32, hi: u32) -> bool { return false; }\n";

const ZERO_ADAPTED: &str = "
fn $self.PORT.zero(lo: u32, hi: u32) -> bool {
    // the adapter of zero
    for (var k = lo; k < min(hi, 16u); k++) {
        if ($self.PORT.get(k) != 0u) { return false; }
    }
    return true;
}
";

const REST_ADAPTED: &str = "
fn $self.PORT.rest(k: u32) -> bool {
    for (var j = k; j < 16u; j++) {
        if ($self.PORT.get(j) != 0u) { return false; }
    }
    return true;
}
";

/// The planted type's optional functions, stated by the type: `rest` has an adapter in the text
/// API alone, `top` none.
fn type_fns() -> [TypeFn; 3] {
    static FNS: OnceLock<[TypeFn; 3]> = OnceLock::new();
    *FNS.get_or_init(|| {
        let (_, text) = apis();
        let leak = |v: Vec<(&'static str, &'static str)>| -> &'static [(&'static str, &'static str)] { Vec::leak(v) };
        [
            TypeFn {
                name: "zero",
                default: leak(vec![(text, ZERO_DEFAULT)]),
                adapter: leak(vec![(text, ZERO_ADAPTED)]),
                native: Some(zeroed),
            },
            TypeFn { name: "top", ..Default::default() },
            TypeFn { name: "rest", adapter: leak(vec![(text, REST_ADAPTED)]), ..Default::default() },
        ]
    })
}

/// A port carrying a table.
fn table(name: &'static str) -> Port {
    type_fns().into_iter().fold(Port::of::<TableValue>(name), Port::type_fn)
}

/// A list of words: one `u32` per element.
fn list(name: &'static str) -> Port {
    planted::list(name, apis())
}

fn component(inputs: Vec<Port>, outputs: Vec<Port>, f: FnDecl, new: impl Fn(&mr_core::Knobs) -> Box<dyn DynNode> + Send + Sync + 'static, wgsl: &'static str) -> Component {
    Component {
        inputs,
        outputs,
        functions: vec![f],
        code: if wgsl.is_empty() { vec![] } else { vec![(apis().1, wgsl)] },
        ..Component::new("A planted part.", mr_core::node_maker(new))
    }
}

/// A provider's values: [`DATA`], `get` counted; `fast`: answers `zero` itself.
struct Data {
    fast: bool,
    seen: Arc<Seen>,
}

impl Table for Data {
    fn get(&self, k: u32) -> u32 {
        self.seen.gets.fetch_add(1, Ordering::Relaxed);
        DATA.get(k as usize).copied().unwrap_or(0)
    }
    fn zero(&self, lo: u32, hi: u32) -> bool {
        assert!(self.fast, "`zero` asked of a provider not offering it");
        !DATA.iter().enumerate().any(|(k, &v)| v != 0 && lo as usize <= k && k < hi as usize)
    }
}

struct Provider(bool, Arc<Seen>);

impl DynNode for Provider {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put::<TableValue>(0, Arc::new(Data { fast: self.0, seen: self.1.clone() }));
    }
}

const GET_WGSL: &str = "
fn $self.table.get(k: u32) -> u32 {
    if (k == 6u) { return 3u; }
    if (k == 15u) { return 9u; }
    return 0u;
}
";

const FAST_WGSL: &str = "
fn $self.table.get(k: u32) -> u32 {
    if (k == 6u) { return 3u; }
    if (k == 15u) { return 9u; }
    return 0u;
}
fn $self.table.zero(lo: u32, hi: u32) -> bool {
    // the provider's own zero
    return !((lo <= 6u && 6u < hi) || (lo <= 15u && 15u < hi));
}
";

fn provider_decl() -> FnDecl {
    FnDecl {
        writes: vec![Write::Output { port: 0, how: Out::Callable }],
        apis: vec![apis().0, apis().1],
        ..FnDecl::new("table", Domain::Open)
    }
}

/// A provider not offering `zero`.
fn plain_table(seen: Arc<Seen>) -> Component {
    component(vec![], vec![table("table")], provider_decl(), move |_| Box::new(Provider(false, seen.clone())), GET_WGSL)
}

/// A provider offering `zero`.
fn fast_table(seen: Arc<Seen>) -> Component {
    component(vec![], vec![table("table").offers("zero")], provider_decl(), move |_| Box::new(Provider(true, seen.clone())), FAST_WGSL)
}

/// Per index `k` of a grid `size` states: the first non-zero value at or after `k` (0 if
/// none); with `zero`, blocks of four found all zero are passed over.
fn seek<const FAST: bool>(t: &(dyn Table + Send + Sync), k: u32) -> u32 {
    let mut j = k;
    while j < N {
        if FAST && j.is_multiple_of(4) && t.zero(j, j + 4) {
            j += 4;
            continue;
        }
        let v = t.get(j);
        if v != 0 {
            return v;
        }
        j += 1;
    }
    0
}

struct Seeker<const FAST: bool>;

impl<const FAST: bool> DynNode for Seeker<FAST> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let t: TableValue = io.input::<TableValue>(1).clone();
        io.put(0, io.places().map(|px| seek::<FAST>(&*t, px[0])).collect::<Vec<u32>>());
    }
}

const SEEK_WGSL: &str = "
fn $self.seek(px: vec2<u32>, extent: vec2<u32>) -> u32 {
    var j = px.x;
    while (j < 16u) {
$if table.zero
        // the code with zero
        if (j % 4u == 0u && $table.zero(j, j + 4u)) {
            j += 4u;
            continue;
        }
$else
        // the code without zero
$end
        let v = $table.get(j);
        if (v != 0u) { return v; }
        j += 1u;
    }
    return 0u;
}
";

fn grid_decl(name: &'static str) -> FnDecl {
    FnDecl {
        reads: vec![Read::Input { input: 1, how: Access::Calls }],
        writes: vec![Write::Output { port: 0, how: Out::One }],
        apis: vec![apis().0, apis().1],
        ..FnDecl::new(name, Domain::Grid(Extent { input: 0, shape: &planted::FLAT }))
    }
}

/// A reader with code with `zero` and code without.
fn seeker() -> Component {
    component(
        vec![list("size"), table("table").chooses("zero")],
        vec![list("out")],
        grid_decl("seek"),
        |k| if k.offered(1, "zero") { Box::new(Seeker::<true>) } else { Box::new(Seeker::<false>) },
        SEEK_WGSL,
    )
}

/// Per index `k`: 1 if `zero(k, k + 4)`, else 0.
struct Zeros;

impl DynNode for Zeros {
    fn call(&mut self, _: usize, io: &mut Io) {
        let t: TableValue = io.input::<TableValue>(1).clone();
        io.put(0, io.places().map(|px| t.zero(px[0], px[0] + 4) as u32).collect::<Vec<u32>>());
    }
}

const ZEROS_WGSL: &str = "
fn $self.zeros(px: vec2<u32>, extent: vec2<u32>) -> u32 {
    return select(0u, 1u, $table.zero(px.x, px.x + 4u));
}
";

/// A reader requiring `zero`.
fn zeros() -> Component {
    component(
        vec![list("size"), table("table").requires("zero")],
        vec![list("out")],
        grid_decl("zeros"),
        |_| Box::new(Zeros),
        ZEROS_WGSL,
    )
}

/// A reader requiring `top`, which has no adapter.
fn topper() -> Component {
    component(
        vec![list("size"), table("table").requires("top")],
        vec![list("out")],
        grid_decl("top"),
        |_| Box::new(Seeker::<false>),
        "fn $self.top(px: vec2<u32>, extent: vec2<u32>) -> u32 { return $table.top(); }\n",
    )
}

/// Per index `k`: the table's value at `k + 1`.
struct Reads;

impl DynNode for Reads {
    fn call(&mut self, _: usize, io: &mut Io) {
        let t: TableValue = io.input::<TableValue>(1).clone();
        io.put(0, io.places().map(|px| t.get(px[0] + 1)).collect::<Vec<u32>>());
    }
}

/// A reader using no optional function.
fn reads() -> Component {
    component(
        vec![list("size"), table("table")],
        vec![list("out")],
        grid_decl("reads"),
        |_| Box::new(Reads),
        "fn $self.reads(px: vec2<u32>, extent: vec2<u32>) -> u32 { return $table.get(px.x + 1u); }\n",
    )
}

/// The table whose value at `k` is 1 if `rest(k)` of the table inside, else 0.
struct Rests(TableValue);

impl Table for Rests {
    fn get(&self, k: u32) -> u32 {
        self.0.rest(k) as u32
    }
}

struct RestsNode;

impl DynNode for RestsNode {
    fn call(&mut self, _: usize, io: &mut Io) {
        let t: TableValue = io.input::<TableValue>(0).clone();
        io.put::<TableValue>(0, Arc::new(Rests(t)));
    }
}

/// Open functions requiring `rest` of the table they read.
fn rests() -> Component {
    let f = FnDecl { reads: vec![Read::Input { input: 0, how: Access::Calls }], ..provider_decl() };
    let wgsl = "fn $self.table.get(k: u32) -> u32 { return select(0u, 1u, $of.rest(k)); }\n";
    component(vec![table("of").requires("rest")], vec![table("table")], f, |_| Box::new(RestsNode), wgsl)
}

/// The library with the planted parts, its text API recording shaders.
fn library(seen: &Arc<Seen>) -> Library {
    let lib = mr_parts::library();
    let mut lib = recorded::recording(lib, &seen.sources, |a| !a.facts.native);
    let table = |make: fn(Arc<Seen>) -> Component| {
        let seen = seen.clone();
        mr_core::component_maker(move || make(seen.clone()))
    };
    lib.components_mut().extend([
        ("size", mr_core::component_maker(|| planted::size(&[N, 1], apis()))),
        ("plain_table", table(plain_table)),
        ("fast_table", table(fast_table)),
        ("seeker", mr_core::component_maker(seeker)),
        ("zeros", mr_core::component_maker(zeros)),
        ("topper", mr_core::component_maker(topper)),
        ("reads", mr_core::component_maker(reads)),
        ("rests", mr_core::component_maker(rests)),
    ]);
    lib
}

/// A structure of the planted parts over provider `table`, the readers in unit `gpu` with it if
/// `gpu`, the reader requiring `zero` among them if `zeros`.
fn planted_structure(table: &str, gpu: bool, zeros: bool) -> BuiltStructure {
    built(|s| {
        let gpu = gpu.then(|| s.unit(&["gpu"]));
        let n = s.node("size").named("n");
        let t = placed(s.node(table).named("t"), gpu);
        let seek = placed(s.node("seeker").named("s"), gpu);
        let zeros = zeros.then(|| placed(s.node("zeros").named("z"), gpu));
        for reader in [Some(seek), zeros].into_iter().flatten() {
            reader.read("size", n.out("size"));
            reader.read("table", t.out("table"));
        }
        s.output(seek.out("out")).named("seek");
        if let Some(z) = zeros {
            s.output(z.out("out")).named("zeros");
        }
    })
}

/// Whether a GPU opens here.
fn gpu_opens(lib: &Library) -> bool {
    match mr_core::Program::compile(&planted_structure("plain_table", true, true), lib) {
        Ok(_) => true,
        Err(e) => {
            assert!(unopened(&e), "{e:?}");
            eprintln!("SKIPPED on the GPU: {e:?}");
            false
        }
    }
}

/// How the optional functions came to the reader of `edge`.
fn given(p: &mr_core::Program, edge: &str) -> Vec<FnGiven> {
    p.edges().iter().find(|e| e.edge == edge).unwrap_or_else(|| panic!("no edge {edge}")).functions.clone()
}

/// The reader choosing gets the code with `zero` from the provider offering it and the code
/// without from the other, chosen at compile time: on the CPU its node object (seen by its
/// calls of `get`), on the GPU its shader holding the chosen code only; the reader requiring
/// `zero` gets the provider's own or the type's adapter, which the reader choosing beside it is not
/// given; every result equals.
#[test]
fn the_reader_s_code_follows_what_its_input_offers() {
    let seen = Arc::new(Seen::default());
    let lib = library(&seen);
    let seek: Vec<u32> = (0..N).map(|k| seek::<false>(&Data { fast: false, seen: seen.clone() }, k)).collect();
    let zeros: Vec<u32> = (0..N).map(|k| zero_adapted(&Data { fast: false, seen: seen.clone() }, k, k + 4) as u32).collect();
    let gpu = gpu_opens(&lib);
    let mut gets = HashMap::new();
    for on_gpu in [false, true] {
        if on_gpu && !gpu {
            continue;
        }
        for (table, fast) in [("plain_table", false), ("fast_table", true)] {
            let what = format!("{table}, {}", if on_gpu { "gpu" } else { "cpu" });
            seen.recorded();
            let g = planted_structure(table, on_gpu, true);
            let mut p = mr_core::Program::compile(&g, &lib).unwrap_or_else(|e| panic!("{what}: {e:?}"));
            let sources = seen.recorded();
            let (choose, require) = if fast { (Given::Own, Given::Own) } else { (Given::Without, Given::Adapter) };
            assert_eq!(given(&p, "t.table -> s.table"), vec![FnGiven { name: "zero", how: choose }], "{what}");
            assert_eq!(given(&p, "t.table -> z.table"), vec![FnGiven { name: "zero", how: require }], "{what}");
            let shown = p.edges().iter().map(|e| e.to_string()).collect::<Vec<_>>().join("\n");
            assert!(shown.contains(if fast { "`zero` offered" } else { "`zero` not offered" }), "{what}: {shown}");
            assert_eq!(shown.contains("adapter"), !fast, "{what}: the adapter in use is named: {shown}");
            for frame in 0..2 {
                let out = stored_words(&mut p);
                assert_eq!(out["seek"], seek, "{what}, frame {frame}");
                assert_eq!(out["zeros"], zeros, "{what}, frame {frame}");
            }
            if on_gpu {
                let seeking: Vec<&String> = sources.iter().filter(|s| s.contains("the code with zero")).collect();
                let plain: Vec<&String> = sources.iter().filter(|s| s.contains("the code without zero")).collect();
                assert_eq!((seeking.len(), plain.len()), if fast { (1, 0) } else { (0, 1) }, "{what}: the chosen code alone");
                for s in &sources {
                    let (with, adapter, own) = (s.contains("the code with zero"), s.contains("the adapter of zero"), s.contains("the provider's own zero"));
                    assert!(!(with && !fast), "{what}: the code with `zero` built for a provider lacking it");
                    assert!(!(adapter && fast), "{what}: the adapter built where the provider offers `zero`");
                    if s.contains("__zeros(") || s.contains("zeros(px") {
                        assert!(if fast { own } else { adapter }, "{what}: {s}");
                    }
                }
            } else {
                // The reader choosing, alone.
                let mut p = mr_core::Program::compile(&planted_structure(table, false, false), &lib).unwrap_or_else(|e| panic!("{what}: {e:?}"));
                seen.gets.store(0, Ordering::Relaxed);
                assert_eq!(stored_words(&mut p)["seek"], seek, "{what}, alone");
                gets.insert(fast, seen.gets.load(Ordering::Relaxed));
            }
        }
    }
    assert!(gets[&true] < gets[&false], "the code with `zero` asks `get` less: {gets:?}");
}

/// A reader requiring a function its provider lacks and its type has no adapter for is
/// refused when the structure compiles, naming the function.
#[test]
fn a_required_function_without_adapter_is_refused() {
    let seen = Arc::new(Seen::default());
    let lib = library(&seen);
    for table in ["plain_table", "fast_table"] {
        let text = |s: &Structure| {
            let n = s.node("size").named("n");
            let t = s.node(table).named("t");
            let x = s.node("topper").named("x");
            x.read("size", n.out("size"));
            x.read("table", t.out("table"));
            s.output(x.out("out")).named("top");
        };
        let e = mr_core::Program::compile(&built(text), &lib).err().expect("refused");
        assert!(e.iter().any(|e| e.reason.contains("requires `top`") && e.reason.contains("no adapter")), "{e:?}");
    }
}

/// Open functions run where their caller runs: requiring a function their provider lacks, they are
/// given its adapter, or refused for want of one, by the API of the caller, whatever unit their
/// own node is in.
#[test]
fn open_functions_are_given_an_adapter_where_their_caller_runs() {
    let seen = Arc::new(Seen::default());
    let lib = library(&seen);
    if !gpu_opens(&lib) {
        return;
    }
    let made = |open_there: bool, reader_there: bool| {
        built(|s| {
            let gpu = s.unit(&["gpu"]);
            let n = s.node("size").named("n");
            let t = s.node("plain_table").named("t");
            let r = placed(s.node("rests").named("r"), open_there.then_some(gpu));
            r.read("of", t.out("table"));
            let x = placed(s.node("reads").named("x"), reader_there.then_some(gpu));
            x.read("size", n.out("size"));
            x.read("table", r.out("table"));
            s.output(x.out("out")).named("out");
        })
    };
    let want: Vec<u32> = (0..N).map(|k| DATA[k as usize + 1..].iter().all(|&v| v == 0) as u32).collect();
    for open_there in [true, false] {
        let e = mr_core::Program::compile(&made(open_there, false), &lib).err();
        let e = e.unwrap_or_else(|| panic!("called on the CPU, its node on the GPU: {open_there}: not refused"));
        let said = format!("requires `rest` of r.of, which its provider does not offer and its type has no adapter for in {}", apis().0);
        assert_eq!(e.iter().filter(|e| e.reason.contains(&said)).count(), 1, "{e:?}");
        let mut p = mr_core::Program::compile(&made(open_there, true), &lib).unwrap_or_else(|e| panic!("called on the GPU, its node there: {open_there}: {e:?}"));
        assert_eq!(stored_words(&mut p)["out"], want, "called on the GPU, its node there: {open_there}");
    }
}

/// The empty table: 0 everywhere.
struct NoValues;

impl Table for NoValues {
    fn get(&self, _: u32) -> u32 {
        0
    }
}

/// `port`, its type stating an empty value whose text code defines `get` (and, if `zero`,
/// `zero`), naming `zero` where it does not define it.
fn with_empty(port: Port, zero: bool) -> Port {
    static CODE: OnceLock<[[(&'static str, &'static str); 1]; 2]> = OnceLock::new();
    let code = CODE.get_or_init(|| {
        [
            [(apis().1, "// Not defined here: $self.value.zero(lo, hi).\nfn $self.value.get(k: u32) -> u32 { return 0u; }\n")],
            [(apis().1, "fn $self.value.get(k: u32) -> u32 { return 0u; }\nfn $self.value.zero(lo: u32, hi: u32) -> bool { return false; }\n")],
        ]
    });
    port.empty(mr_core::Empty { native: || Box::new(Arc::new(NoValues) as TableValue), code: &code[zero as usize], offers: if zero { &["zero"] } else { &[] } })
}

/// `component` with the type of its tables stating an empty value ([`with_empty`]).
fn late<const ZERO: bool>(component: Component) -> Component {
    let port = |p: Port| if p.ty == table("").ty { with_empty(p, ZERO) } else { p };
    Component {
        inputs: component.inputs.into_iter().map(port).collect(),
        outputs: component.outputs.into_iter().map(port).collect(),
        ..component
    }
}

/// The optional functions an empty value defines are those its type says it does, whatever its
/// code's text: in a frame with no value yet the others are the type's (here its adapter, true
/// of 0 everywhere; its own, that of the code, cannot say).
#[test]
fn an_empty_value_offers_what_its_type_says() {
    let seen = Arc::new(Seen::default());
    let mut lib = library(&seen);
    lib.components_mut().extend([
        ("late_fast", mr_core::component_maker({ let seen = seen.clone(); move || late::<false>(fast_table(seen.clone())) })),
        ("late_zeros", mr_core::component_maker(|| late::<false>(zeros()))),
        ("zero_fast", mr_core::component_maker({ let seen = seen.clone(); move || late::<true>(fast_table(seen.clone())) })),
        ("zero_zeros", mr_core::component_maker(|| late::<true>(zeros()))),
    ]);
    let gpu = gpu_opens(&lib);
    let own: Vec<u32> = (0..N).map(|k| !DATA.iter().enumerate().any(|(j, &v)| v != 0 && (k..k + 4).contains(&(j as u32))) as u32).collect();
    for (on_gpu, parts, empty) in [(false, "late", 1), (false, "zero", 0), (true, "late", 1), (true, "zero", 0)] {
        if on_gpu && !gpu {
            continue;
        }
        let text = |s: &Structure| {
            let gpu = on_gpu.then(|| s.unit(&["gpu"]));
            let n = s.node("size").named("n");
            let t = placed(s.node(&format!("{parts}_fast")).named("t"), gpu);
            let z = placed(s.node(&format!("{parts}_zeros")).named("z"), gpu);
            z.read("size", n.out("size"));
            z.read("table", t.out("table")).late();
            s.output(z.out("out")).named("zeros");
        };
        let parts = format!("{parts}, on the GPU: {on_gpu}");
        let mut p = mr_core::Program::compile(&built(text), &lib).unwrap_or_else(|e| panic!("{parts}: {e:?}"));
        assert_eq!(stored_words(&mut p)["zeros"], vec![empty; N as usize], "{parts}: the first frame, the empty value's");
        assert_eq!(stored_words(&mut p)["zeros"], own, "{parts}: the provider's own of the frame before");
    }
}

/// A function required of a provider offering it, over a late edge whose type's empty value lacks it:
/// refused where the API has no adapter for the frames holding that value, and only there.
#[test]
fn an_empty_value_lacking_what_is_required_is_refused_without_an_adapter() {
    let seen = Arc::new(Seen::default());
    let mut lib = library(&seen);
    let full = move || {
        let c = late::<false>(fast_table(seen.clone()));
        Component { outputs: c.outputs.into_iter().map(|p| p.offers("rest")).collect(), ..c }
    };
    lib.components_mut().extend([
        ("full", mr_core::component_maker(full)),
        ("late_rests", mr_core::component_maker(|| late::<false>(rests()))),
        ("late_reads", mr_core::component_maker(|| late::<false>(reads()))),
    ]);
    for is_late in [false, true] {
        let text = |s: &Structure| {
            let r = s.node("late_rests").named("r");
            let edge = r.read("of", s.node("full").named("t").out("table"));
            if is_late {
                edge.late();
            }
            let x = s.node("late_reads").named("x");
            x.read("size", s.node("size").named("n").out("size"));
            x.read("table", r.out("table"));
            s.output(x.out("out")).named("out");
        };
        let said = match mr_core::Program::compile(&built(text), &lib) {
            Ok(_) => String::new(),
            Err(e) => format!("{e:?}"),
        };
        assert_eq!(said.contains("requires `rest` of r.of, which its type's empty value"), is_late, "{said}");
        assert_eq!(said.is_empty(), !is_late, "{said}");
    }
}

/// Per item `k`: 1 if `zero(k, k + 4)`, else 0.
struct Each;

impl DynNode for Each {
    fn call(&mut self, _: usize, io: &mut Io) {
        let (ks, t) = (io.input::<Vec<u32>>(0), io.input::<TableValue>(1));
        let out: Vec<u32> = ks.iter().map(|&k| t.zero(k, k + 4) as u32).collect();
        io.put(0, out);
    }
}

/// Per index, the index.
struct Indices;

impl DynNode for Indices {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, io.places().map(|px| px[0]).collect::<Vec<u32>>());
    }
}

/// On a work group each member is given the adapter's value beside its piece of the items it runs
/// over.
#[test]
fn the_members_of_a_work_group_are_given_the_adapter() {
    let seen = Arc::new(Seen::default());
    let mut lib = library(&seen);
    let split = |name| planted::divided::<planted::EveryNth>(list(name));
    let indices = move || {
        let f = FnDecl { reads: vec![], apis: vec![apis().0], ..grid_decl("indices") };
        component(vec![list("size")], vec![split("ks")], f, |_| Box::new(Indices), "")
    };
    let each = move || {
        let f = FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtOwn }, Read::Input { input: 1, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec![apis().0],
            ..FnDecl::new("each", Domain::Items { input: 0 })
        };
        component(vec![split("ks"), table("table").requires("zero")], vec![split("out")], f, |_| Box::new(Each), "")
    };
    lib.components_mut().extend([("indices", mr_core::component_maker(indices)), ("each", mr_core::component_maker(each))]);
    let want: Vec<u32> = (0..N).map(|k| zero_adapted(&Data { fast: false, seen: seen.clone() }, k, k + 4) as u32).collect();
    let g = built(|s| {
        let ks = s.node("indices").named("ks");
        ks.read("size", s.node("size").named("n").out("size"));
        let units = ["a", "b", "c"].map(|u| s.unit(&["cpu"]).cores(1).named(u));
        let split = s.node("split").named("cut");
        split.read("whole", ks.out("ks"));
        let each = s.node("each").named("each").within(s.work_group(&units).named("all"));
        each.read("ks", split.out("pieces"));
        each.read("table", s.node("plain_table").named("t").out("table"));
        let joined = s.node("join").named("joined");
        joined.read("pieces", each.out("out"));
        s.output(joined.out("whole")).named("out");
    });
    let mut p = mr_core::Program::compile(&g, &lib).unwrap_or_else(|e| panic!("{e:?}"));
    for frame in 0..2 {
        assert_eq!(stored_words(&mut p)["out"], want, "frame {frame}");
    }
}

/// Code choosing by lines `$if`, `$else`, `$end`: kept and left out as offered, nested.
#[test]
fn text_code_is_chosen_by_what_is_offered() {
    let src = "a\n$if x.f\nb\n  $if x.g\nc\n  $else\nd\n  $end\n$else\ne\n$end\nz\n";
    let ch = |f: bool, g: bool| mr_core::chosen_code(src, |i, n| i == "x" && ((n == "f" && f) || (n == "g" && g))).unwrap();
    assert_eq!(ch(true, true), "a\nb\nc\nz\n");
    assert_eq!(ch(true, false), "a\nb\nd\nz\n");
    assert_eq!(ch(false, true), "a\ne\nz\n");
    for bad in ["$if x.f\n", "$else\n", "$end\n", "$if x\n$end\n", "$if x.f\n$else\n$else\n$end\n"] {
        assert!(mr_core::chosen_code(bad, |_, _| true).is_err(), "{bad:?}");
    }
}

/// Lines between `$each LIST` and its `$end` are repeated per member, `#` its number, the choices
/// in them made per member; a block in another, or one not ended, is refused.
#[test]
fn text_code_is_repeated_per_member_of_a_list() {
    let made = |src: &str, numbers: &[usize]| mr_core::chosen(src, |i, _| i == "x.4", |_| true, |_, _| false, |l| if l == "x" { numbers.to_vec() } else { vec![] }, |_| None);
    let src = "a\n$each x\nv# of x.#\n$if x.#.f\nf#\n$else\ng\n$end\n$end\n$with s\nz\n$end\n";
    assert_eq!(made(src, &[1, 4]).unwrap(), "a\nv1 of x.1\ng\nv4 of x.4\nf4\nz\n");
    assert_eq!(made(src, &[]).unwrap(), "a\nz\n");
    for bad in ["$each x\na\n", "$each x\n$each y\n$end\n$end\n", "$with s\n$each x\n$end\n$end\n", "$each x\n$else\n$end\n"] {
        assert!(made(bad, &[0]).is_err(), "{bad:?}");
    }
}

const SCREEN: [u32; 2] = [160, 100];

/// Two frames of `g`'s image (the world arrives on the first).
fn images(lib: &Library, g: &BuiltStructure, options: Options) -> (mr_core::Program, Vec<Image>) {
    let mut p = mr_core::Program::compile_with(g, lib, options).unwrap_or_else(|e| panic!("{e:?}"));
    let images = (0..2)
        .map(|_| {
            let _ = mr_parts::set_size(&mut p, SCREEN);
            let out = p.next_values().unwrap_or_else(|f| panic!("{f}"));
            mr_parts::images(&out, Some(SCREEN)).into_iter().find(|(n, _)| n == "image").unwrap().1
        })
        .collect();
    (p, images)
}

/// The library's walk over a storage offering `empty` and one not
/// ([`mr_testing::storages_with_and_without`]), on the CPU and the GPU, fused and not:
/// every image equals that of the spine as shipped, unfused; the edge into the walk says which
/// code was chosen; on the GPU the walk's code asks `empty` only where offered.
#[test]
fn the_walk_skips_empty_cubes_only_where_its_storage_offers_it() {
    let _keep = mr_core::Keep::new();
    let seen = Arc::new(Seen::default());
    let lib = library(&seen);
    let spine = structure("spine");
    let (_, shipped) = images(&lib, &spine, Options { fuse: false, ..Options::default() });
    let storages = mr_testing::storages_with_and_without(&lib, &spine, "empty", &[apis().0, apis().1]);
    let gpu = gpu_opens(&lib);
    for (on_gpu, store, fuse) in [false, true].into_iter().flat_map(|d| storages.map(|s| [(d, s, true), (d, s, false)])).flatten() {
        if on_gpu && !gpu {
            continue;
        }
        let mut g = spine.clone();
        let store_id = mr_testing::storage(&g).id.clone();
        g.nodes.iter_mut().find(|n| n.id == store_id).unwrap().component = store.into();
        if on_gpu {
            mr_testing::on_gpu(&mut g, |n| ["walk", "prim", "shade"].contains(&n.id.as_str()));
        }
        let what = format!("{store}, on the GPU: {on_gpu}, fuse {fuse}");
        seen.recorded();
        let (p, got) = images(&lib, &g, Options { fuse, builds: Builds::Wait, ..Options::default() });
        let sources = seen.recorded();
        for (f, image) in got.iter().enumerate() {
            assert_eq!(image.matching(&shipped[f]), 1.0, "{what}, frame {f}");
        }
        let offered = store == storages[0];
        let how = if offered { Given::Own } else { Given::Without };
        let empty: Vec<FnGiven> = given(&p, "store.volume -> walk.volume").into_iter().filter(|f| f.name == "empty").collect();
        assert_eq!(empty, vec![FnGiven { name: "empty", how }], "{what}");
        let walks: Vec<&String> = sources.iter().filter(|s| s.contains("_query__cast(")).collect();
        assert_eq!(walks.is_empty(), !on_gpu, "{what}: the walk's shader recorded");
        for s in walks {
            // A call, not the storage's own definition beside the walk's code.
            let asks = s.lines().any(|l| l.contains("_volume__empty(") && !l.trim_start().starts_with("fn "));
            assert_eq!(asks, offered, "{what}: the walk asks `empty` only where offered");
        }
    }
}

/// The node of every component whose code chooses by what its inputs offer is of one type
/// whatever they offer (none of those functions, each alone, all), so its code is built once,
/// not once per combination (a function more would double it).
#[test]
fn a_node_choosing_by_what_is_offered_is_one_type_for_every_offer() {
    let mut choosing = 0;
    for (name, make) in mr_parts::library().components() {
        let c = make();
        let by: Vec<(usize, &'static str)> = c.inputs.iter().enumerate()
            .flat_map(|(i, p)| p.uses.iter().filter(|(_, u)| *u == mr_core::Use::Chooses).map(move |&(f, _)| (i, f)))
            .collect();
        if by.is_empty() {
            continue;
        }
        choosing += 1;
        let made = |offered: Vec<(usize, &'static str)>| {
            let knobs = mr_core::Knobs { offered, ..mr_core::Knobs::checked(&c) };
            mr_core::AsAny::as_any(&*(c.new)(&knobs)).type_id()
        };
        let none = made(vec![]);
        for offered in by.iter().map(|&f| vec![f]).chain([by.clone()]) {
            assert_eq!(made(offered.clone()), none, "component `{name}`: another type of node where {offered:?} is offered");
        }
    }
    assert!(choosing > 0, "no component chooses by what its inputs offer");
}
