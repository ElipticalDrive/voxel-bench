//! Optional functions of an edge type, chosen at compile time, and adapters. With planted parts:
//! a type of open functions (a table of values, `get(k)`) stating the optional `zero(lo, hi)`
//! (are all values in `lo..hi` zero?) with a default and an adapter, and `top()` with no
//! adapter; a provider offering `zero` and one not; a reader with code with `zero` and code
//! without (which code is built follows the provider: its calls of `get` on the CPU, its shader
//! on the GPU, where the other code leaves no trace), a reader requiring `zero` (the
//! provider's own or the adapter, equal results), a reader requiring `top` of a provider
//! lacking it refused. With the library: the spine's walk over a storage offering `empty` and
//! one not, on the CPU and the GPU, fused and not, equal to the reference, the choice reported
//! per edge and seen in the shader.
use std::collections::HashMap;
use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use mr_core::{
    Access, ApiDecl, ApiType, Backend, Bind, Buf, Built, Builds, Calls, Component, Domain, DynNode, Extent, FnDecl,
    FnGiven, Given, Graph, Group, Invalid, Io, Library, Options, Out, Plan, Port, Read, Stored, TypeFn, Value,
    Write,
};
use mr_parts::{image::Image, planted};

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
    sources: Mutex<Vec<String>>,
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
}

type TableValue = Arc<dyn Table + Send + Sync>;

/// The library's (native, text) API names.
static APIS: OnceLock<(&'static str, &'static str)> = OnceLock::new();

fn apis() -> (&'static str, &'static str) {
    *APIS.get().expect("set by `library`")
}

/// `zero`'s adapter: every value asked.
fn zero_adapted(t: &(dyn Table + Send + Sync), lo: u32, hi: u32) -> bool {
    (lo..hi.min(N)).all(|k| t.get(k) == 0)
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

/// The planted type's optional functions, stated by the type.
fn type_fns() -> [TypeFn; 2] {
    static FNS: OnceLock<[TypeFn; 2]> = OnceLock::new();
    *FNS.get_or_init(|| {
        let (native, text) = apis();
        let leak = |v: Vec<(&'static str, &'static str)>| -> &'static [(&'static str, &'static str)] { Vec::leak(v) };
        [
            TypeFn {
                name: "zero",
                default: leak(vec![(text, ZERO_DEFAULT)]),
                adapter: leak(vec![(native, "zero_adapted"), (text, ZERO_ADAPTED)]),
            },
            TypeFn { name: "top", default: &[], adapter: &[] },
        ]
    })
}

/// A port carrying a table.
fn table(name: &'static str) -> Port {
    let [zero, top] = type_fns();
    Port::of::<TableValue>(name).type_fn(zero).type_fn(top)
}

fn upload(v: &Value) -> Vec<u32> {
    v.downcast_ref::<Vec<u32>>().expect("a list").clone()
}

fn download(w: &[u32], _: Option<Value>) -> Value {
    Box::new(w.to_vec())
}

/// A list of words: one `u32` per element.
fn list(name: &'static str) -> Port {
    Port::of::<Vec<u32>>(name)
        .stored(Stored {
            words: 1,
            types: {
                static TYPES: OnceLock<[ApiType; 1]> = OnceLock::new();
                TYPES.get_or_init(|| [ApiType { api: apis().1, name: "u32", decls: "" }])
            },
            shared: None,
            upload,
            download,
            measure: None,
            fields: &[],
        })
        .code(apis().0, planted::grid::CODE)
}

fn component(inputs: Vec<Port>, outputs: Vec<Port>, f: FnDecl, new: impl Fn(&mr_core::Knobs) -> Box<dyn DynNode> + Send + Sync + 'static, wgsl: &'static str) -> Component {
    Component {
        doc: "A planted part.",
        inputs,
        outputs,
        knobs: vec![],
        functions: vec![f],
        new: mr_core::node_maker(new),
        code: if wgsl.is_empty() { vec![] } else { vec![(apis().1, wgsl)] },
        meta: &[],
        known: mr_core::known_maker(mr_core::known::none),
        cases: Default::default(),
    }
}

/// The grid's size: `[N, 1]`.
struct Size;

impl DynNode for Size {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, vec![N, 1]);
    }
}

fn size() -> Component {
    let f = FnDecl {
        name: "size",
        domain: Domain::Once,
        reads: vec![],
        writes: vec![Write::Output { port: 0, how: Out::One }],
        pure: true,
        apis: vec![apis().0],
    };
    component(vec![], vec![list("size")], f, |_| Box::new(Size), "")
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
        name: "table",
        domain: Domain::Open,
        reads: vec![],
        writes: vec![Write::Output { port: 0, how: Out::Callable }],
        pure: true,
        apis: vec![apis().0, apis().1],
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
        let (extent, rows) = (io.extent, io.rows);
        io.put(0, planted::grid::collect(extent, rows, |px| seek::<FAST>(&*t, px[0])));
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
        name,
        domain: Domain::Grid(Extent { input: 0, shape: planted::flat }),
        reads: vec![Read::Input { input: 1, how: Access::Calls }],
        writes: vec![Write::Output { port: 0, how: Out::One }],
        pure: true,
        apis: vec![apis().0, apis().1],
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

/// Per index `k`: 1 if `zero(k, k + 4)`, else 0; `zero` the provider's own or the adapter,
/// chosen when the node is made.
struct Zeros(fn(&(dyn Table + Send + Sync), u32, u32) -> bool);

impl DynNode for Zeros {
    fn call(&mut self, _: usize, io: &mut Io) {
        let t: TableValue = io.input::<TableValue>(1).clone();
        let (extent, rows) = (io.extent, io.rows);
        io.put(0, planted::grid::collect(extent, rows, |px| self.0(&*t, px[0], px[0] + 4) as u32));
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
        |k| {
            let own: fn(&(dyn Table + Send + Sync), u32, u32) -> bool = |t, lo, hi| t.zero(lo, hi);
            Box::new(Zeros(if k.offered(1, "zero") { own } else { zero_adapted }))
        },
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

/// The text API's back end, recording each shader it builds.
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

/// The library with the planted parts, its text API recording shaders.
fn library(seen: &Arc<Seen>) -> Library {
    let mut lib = mr_parts::library();
    let api = |native: bool| lib.apis.iter().find(|(_, a)| a.facts.native == native).expect("an API").0;
    APIS.get_or_init(|| (api(true), api(false)));
    let text = lib.apis.iter().position(|(_, a)| !a.facts.native).unwrap();
    let d = lib.apis[text].1.clone();
    let (inner, recording) = (d.open.clone(), seen.clone());
    lib.apis[text].1 = ApiDecl {
        open: mr_core::opener(move |device| Ok(Box::new(Recording(inner(device)?, recording.clone())))),
        ..d
    };
    let table = |make: fn(Arc<Seen>) -> Component| {
        let seen = seen.clone();
        mr_core::component_maker(move || make(seen.clone()))
    };
    lib.components.extend([
        ("size", mr_core::component_maker(size)),
        ("plain_table", table(plain_table)),
        ("fast_table", table(fast_table)),
        ("seeker", mr_core::component_maker(seeker)),
        ("zeros", mr_core::component_maker(zeros)),
        ("topper", mr_core::component_maker(topper)),
    ]);
    lib
}

/// A graph of the planted parts over provider `table`, the readers in kernel `gpu` with it if
/// `gpu`.
fn planted_graph(table: &str, gpu: bool) -> Graph {
    let at = if gpu { " in gpu" } else { "" };
    let text = format!(
        "{}node n = size\nnode t = {table}{at}\nnode s = seeker{at}\nnode z = zeros{at}\n\
         edge n.size -> s.size\nedge t.table -> s.table\nedge n.size -> z.size\nedge t.table -> z.table\n\
         output seek = s.out\noutput zeros = z.out\n",
        if gpu { "kernel gpu = gpu\n" } else { "" }
    );
    Graph::parse(&text).unwrap_or_else(|e| panic!("{e:?}"))
}

/// Whether a GPU opens here.
fn gpu_opens(lib: &Library) -> bool {
    match mr_core::Program::compile(&planted_graph("plain_table", true), lib) {
        Ok(_) => true,
        Err(e) => {
            assert!(e.iter().all(|e| e.reason.contains("cannot be opened")), "{e:?}");
            eprintln!("SKIPPED on the GPU: {e:?}");
            false
        }
    }
}

/// How the optional functions came to the reader of `edge`.
fn given(p: &mr_core::Program, edge: &str) -> Vec<FnGiven> {
    p.edges().iter().find(|e| e.edge == edge).unwrap_or_else(|| panic!("no edge {edge}")).functions.clone()
}

fn outputs(p: &mut mr_core::Program) -> HashMap<String, Vec<u32>> {
    p.frame_stored().unwrap_or_else(|f| panic!("{f}")).into_iter().map(|(n, w, _)| (n, w)).collect()
}

/// The reader choosing gets the code with `zero` from the provider offering it and the code
/// without from the other, chosen at compile time: on the CPU its node object (seen by its
/// calls of `get`), on the GPU its shader holding the chosen code only; the reader requiring
/// `zero` gets the provider's own or the type's adapter; every result equals.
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
            let mut p = mr_core::Program::compile(&planted_graph(table, on_gpu), &lib).unwrap_or_else(|e| panic!("{what}: {e:?}"));
            let sources = seen.recorded();
            let (choose, require) = if fast { (Given::Own, Given::Own) } else { (Given::Without, Given::Adapter) };
            assert_eq!(given(&p, "t.table -> s.table"), vec![FnGiven { name: "zero", how: choose }], "{what}");
            assert_eq!(given(&p, "t.table -> z.table"), vec![FnGiven { name: "zero", how: require }], "{what}");
            let shown = p.edges().iter().map(|e| e.to_string()).collect::<Vec<_>>().join("\n");
            assert!(shown.contains(if fast { "`zero` offered" } else { "`zero` not offered" }), "{what}: {shown}");
            assert_eq!(shown.contains("adapter"), !fast, "{what}: the adapter in use is named: {shown}");
            seen.gets.store(0, Ordering::Relaxed);
            for frame in 0..2 {
                let out = outputs(&mut p);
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
                gets.insert(fast, seen.gets.load(Ordering::Relaxed));
            }
        }
    }
    assert!(gets[&true] < gets[&false], "the code with `zero` asks `get` less: {gets:?}");
}

/// A reader requiring a function its provider lacks and its type has no adapter for is
/// refused when the graph compiles, naming the function.
#[test]
fn a_required_function_without_adapter_is_refused() {
    let seen = Arc::new(Seen::default());
    let lib = library(&seen);
    for table in ["plain_table", "fast_table"] {
        let text = format!("node n = size\nnode t = {table}\nnode x = topper\nedge n.size -> x.size\nedge t.table -> x.table\noutput top = x.out\n");
        let e = mr_core::Program::compile(&Graph::parse(&text).unwrap(), &lib).err().expect("refused");
        assert!(e.iter().any(|e| e.reason.contains("requires `top`") && e.reason.contains("no adapter")), "{e:?}");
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
    lib.components.extend([
        ("late_fast", mr_core::component_maker({ let seen = seen.clone(); move || late::<false>(fast_table(seen.clone())) })),
        ("late_zeros", mr_core::component_maker(|| late::<false>(zeros()))),
        ("zero_fast", mr_core::component_maker({ let seen = seen.clone(); move || late::<true>(fast_table(seen.clone())) })),
        ("zero_zeros", mr_core::component_maker(|| late::<true>(zeros()))),
    ]);
    if !gpu_opens(&lib) {
        return;
    }
    let own: Vec<u32> = (0..N).map(|k| !DATA.iter().enumerate().any(|(j, &v)| v != 0 && (k..k + 4).contains(&(j as u32))) as u32).collect();
    for (parts, empty) in [("late", 1), ("zero", 0)] {
        let text = format!(
            "kernel gpu = gpu\nnode n = size\nnode t = {parts}_fast in gpu\nnode z = {parts}_zeros in gpu\n\
             edge n.size -> z.size\nedge t.table -> z.table late\noutput zeros = z.out\n"
        );
        let mut p = mr_core::Program::compile(&Graph::parse(&text).unwrap(), &lib).unwrap_or_else(|e| panic!("{parts}: {e:?}"));
        assert_eq!(outputs(&mut p)["zeros"], vec![empty; N as usize], "{parts}: the first frame, the empty value's");
        assert_eq!(outputs(&mut p)["zeros"], own, "{parts}: the provider's own of the frame before");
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

const GRAPHS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs");
const SCREEN: [u32; 2] = [160, 100];

fn graph(name: &str) -> Graph {
    Graph::parse(&fs::read_to_string(format!("{GRAPHS}/{name}")).unwrap()).unwrap()
}

/// Two frames of `g`'s image (the world arrives on the first).
fn images(lib: &Library, g: &Graph, options: Options) -> (mr_core::Program, Vec<Image>) {
    let mut p = mr_core::Program::compile_with(g, lib, options).unwrap_or_else(|e| panic!("{e:?}"));
    let images = (0..2)
        .map(|_| {
            let _ = mr_parts::set_size(&mut p, SCREEN);
            let out = p.frame().unwrap_or_else(|f| panic!("{f}"));
            mr_parts::images(&out, Some(SCREEN)).into_iter().find(|(n, _)| n == "image").unwrap().1
        })
        .collect();
    (p, images)
}

/// The library's walk over each storage that fits the spine, those offering `empty` and
/// those not (as each declares), on the CPU and in one GPU kernel, fused and not: every image
/// equals the reference's; the edge into the walk says which code was chosen; on the GPU the
/// walk's code asks `empty` only where offered.
#[test]
fn the_walk_skips_empty_cubes_only_where_its_storage_offers_it() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let seen = Arc::new(Seen::default());
    let lib = library(&seen);
    let (_, reference) = images(&lib, &graph("spine-reference.graph"), Options::default());
    // The storages: the components that fit the spine's `store` on the CPU, with whether each
    // offers `empty`.
    let spine = graph("spine.graph");
    let storages: Vec<(&str, bool)> = lib
        .components
        .iter()
        .filter(|(_, make)| mr_core::meta::meaning(&lib, &make()) == Some(mr_core::Meaning::Compared))
        .filter(|(c, _)| {
            let mut g = spine.clone();
            g.nodes.iter_mut().find(|n| n.id == "store").unwrap().component = c.to_string();
            mr_core::Program::compile(&g, &lib).is_ok()
        })
        .map(|(c, make)| (*c, make().outputs.iter().any(|o| o.offers.contains(&"empty"))))
        .collect();
    assert!(storages.iter().any(|s| s.1) && storages.iter().any(|s| !s.1), "{storages:?}");
    for name in ["spine.graph", "spine-all-gpu.graph"] {
        for &(store, offered) in &storages {
            for fuse in [true, false] {
                let mut g = graph(name);
                g.nodes.iter_mut().find(|n| n.id == "store").unwrap().component = store.into();
                let what = format!("{name}, {store}, fuse {fuse}");
                let options = Options { fuse, builds: Builds::Wait, ..Options::default() };
                seen.recorded();
                if let Err(e) = mr_core::Program::compile_with(&g, &lib, options) {
                    // No GPU here, or a storage without code for it.
                    assert!(name.contains("gpu"), "{what}: {e:?}");
                    eprintln!("SKIPPED {what}: {e:?}");
                    continue;
                }
                seen.recorded();
                let (p, got) = images(&lib, &g, options);
                let sources = seen.recorded();
                for (f, image) in got.iter().enumerate() {
                    assert_eq!(image.matching(&reference[f]), 1.0, "{what}, frame {f}");
                }
                let how = if offered { Given::Own } else { Given::Without };
                let empty: Vec<FnGiven> = given(&p, "store.volume -> walk.volume").into_iter().filter(|f| f.name == "empty").collect();
                assert_eq!(empty, vec![FnGiven { name: "empty", how }], "{what}");
                let walks: Vec<&String> = sources.iter().filter(|s| s.contains("_query__cast(")).collect();
                if name.contains("gpu") {
                    assert!(!walks.is_empty(), "{what}: the walk's shader recorded");
                }
                for s in walks {
                    assert_eq!(s.contains("_volume__empty("), offered, "{what}: the walk asks `empty` only where offered");
                }
            }
        }
    }
}
