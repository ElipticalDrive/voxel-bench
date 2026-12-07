//! Cursors: a position an open function hands back and the caller passes in again without
//! looking inside. With planted parts: a type of open functions (a table of values in blocks
//! of four, `get(k)`; finding a block is the costly descent) stating a cursor; providers with
//! cursors of different types and sizes, one offering a cursor it ignores (restarting every
//! time) and one offering none; a reader choosing its code with the cursor or without, whose
//! code never names the cursor's fields; results equal, descents fewer where the cursor is
//! used, and without a cursor the reader's built code is the code of a reader that never knew
//! cursors. With the library: the two-level storage `brick_map` (offering a cursor) on the
//! spine under `dda`, on the CPU and the GPU, equal to the reference, the cursor reported per
//! edge and in the walk's shader; a storage without a cursor leaves the walk's shader without.
use mr_testing::{graph, unopened};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use mr_core::{
    Access, ApiDecl, ApiType, Backend, Bind, Buf, Built, Calls, Component, Cursor, CursorValue, Domain, DynNode, Extent,
    FnDecl, FnGiven, Given, Graph, Group, Invalid, Io, Library, Options, Out, Plan, Port, Read, Stored, TypeFn,
    Value, Write,
};
use mr_parts::{image::Image, planted};

/// The planted table's values, in blocks of four; `get(k)` is 0 past them.
const DATA: [u32; 16] = [0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 9];
const N: u32 = DATA.len() as u32;

/// What the planted providers count and the recording back end records: one per library, so
/// tests run side by side.
#[derive(Default)]
struct Seen {
    /// Descents to a block (a lookup not resumed).
    descents: AtomicU64,
    /// Lookups given a cursor.
    with_cursor: AtomicU64,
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
    /// With the cursor: `get`, resuming from where the last call with `at` left it; a provider
    /// without a cursor restarts.
    fn get_at(&self, k: u32, at: &mut Cursor) -> u32 {
        let _ = at;
        self.get(k)
    }
}

type TableValue = Arc<dyn Table + Send + Sync>;

/// The planted type's cursor.
const CURSOR: TypeFn = TypeFn { name: "cursor", ..TypeFn::NONE };

/// The library's (native, text) API names.
static APIS: OnceLock<(&'static str, &'static str)> = OnceLock::new();

fn apis() -> (&'static str, &'static str) {
    *APIS.get().expect("set by `library`")
}

fn table(name: &'static str) -> Port {
    Port::of::<TableValue>(name).type_fn(CURSOR)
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
            types: {
                static TYPES: OnceLock<[ApiType; 1]> = OnceLock::new();
                TYPES.get_or_init(|| [ApiType { api: apis().1, name: "u32", decls: "" }])
            },
            ..Stored::new(1, upload, download)
        })
        .code(apis().0, planted::grid::CODE)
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

/// The grid's size: `[N, 1]`.
struct Size;

impl DynNode for Size {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, vec![N, 1]);
    }
}

fn size() -> Component {
    let f = FnDecl {
        writes: vec![Write::Output { port: 0, how: Out::One }],
        pure: true,
        apis: vec![apis().0],
        ..FnDecl::new("size", Domain::Once)
    };
    component(vec![], vec![list("size")], f, |_| Box::new(Size), "")
}

/// One word: 1 + the block last gone down to.
#[derive(Clone, Copy)]
struct Small(u32);

impl CursorValue for Small {
    const WORDS: usize = 1;
    fn load(w: &[u32]) -> Small {
        Small(w[0])
    }
    fn store(self, w: &mut [u32]) {
        w[0] = self.0;
    }
}

/// Three words: 1 + the block, its first index, a check word.
#[derive(Clone, Copy)]
struct Large {
    block: u32,
    base: u32,
    check: u32,
}

impl CursorValue for Large {
    const WORDS: usize = 3;
    fn load(w: &[u32]) -> Large {
        Large { block: w[0], base: w[1], check: w[2] }
    }
    fn store(self, w: &mut [u32]) {
        w.copy_from_slice(&[self.block, self.base, self.check]);
    }
}

/// How a provider keeps its cursor.
#[derive(Clone, Copy)]
enum Kind {
    /// No cursor (the empty one).
    Plain,
    /// A cursor it ignores: every lookup descends.
    Restart,
    Small,
    Large,
}

struct Data(Kind, Arc<Seen>);

/// The block's values, found by a descent.
fn descend(seen: &Seen, k: u32) -> &'static [u32] {
    seen.descents.fetch_add(1, Ordering::Relaxed);
    let b = (k / 4) as usize * 4;
    DATA.get(b..b + 4).unwrap_or(&[0; 4])
}

impl Table for Data {
    fn get(&self, k: u32) -> u32 {
        descend(&self.1, k)[k as usize % 4]
    }
    fn get_at(&self, k: u32, at: &mut Cursor) -> u32 {
        self.1.with_cursor.fetch_add(1, Ordering::Relaxed);
        let block = k / 4 + 1;
        let resumed = match self.0 {
            Kind::Plain => panic!("a cursor given to a provider not offering one"),
            Kind::Restart => false,
            Kind::Small => {
                let resumed = at.get::<Small>().0 == block;
                at.put(Small(block));
                resumed
            }
            Kind::Large => {
                let c: Large = at.get();
                assert!(c.block == 0 || (c.check == 7 && c.base == (c.block - 1) * 4), "the cursor came back as handed out");
                at.put(Large { block, base: (block - 1) * 4, check: 7 });
                c.block == block
            }
        };
        if resumed { DATA.get(k as usize).copied().unwrap_or(0) } else { self.get(k) }
    }
}

struct Provider(Kind, Arc<Seen>);

impl DynNode for Provider {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put::<TableValue>(0, Arc::new(Data(self.0, self.1.clone())));
    }
}

const GET_WGSL: &str = "
fn $self.table.get(k: u32) -> u32 {
    if (k == 6u) { return 3u; }
    if (k == 15u) { return 9u; }
    return 0u;
}
";

const RESTART_WGSL: &str = "
struct $self.table.cursor { unused: u32 }
fn $self.table.get(k: u32) -> u32 {
    if (k == 6u) { return 3u; }
    if (k == 15u) { return 9u; }
    return 0u;
}
fn $self.table.get_at(k: u32, at: ptr<function, $self.table.cursor>) -> u32 {
    return $self.table.get(k);
}
";

const SMALL_WGSL: &str = "
struct $self.table.cursor { block: u32 }
fn $self.table.get(k: u32) -> u32 {
    if (k == 6u) { return 3u; }
    if (k == 15u) { return 9u; }
    return 0u;
}
fn $self.table.get_at(k: u32, at: ptr<function, $self.table.cursor>) -> u32 {
    if ((*at).block != k / 4u + 1u) { *at = $self.table.cursor(k / 4u + 1u); }
    return $self.table.get(k);
}
";

const LARGE_WGSL: &str = "
struct $self.table.cursor { block: u32, base: u32, check: vec2<u32> }
fn $self.table.get(k: u32) -> u32 {
    if (k == 6u) { return 3u; }
    if (k == 15u) { return 9u; }
    return 0u;
}
fn $self.table.get_at(k: u32, at: ptr<function, $self.table.cursor>) -> u32 {
    if ((*at).block != k / 4u + 1u) { *at = $self.table.cursor(k / 4u + 1u, k / 4u * 4u, vec2<u32>(7u)); }
    return $self.table.get(k);
}
";

fn provider_decl() -> FnDecl {
    FnDecl {
        writes: vec![Write::Output { port: 0, how: Out::Callable }],
        pure: true,
        apis: vec![apis().0, apis().1],
        ..FnDecl::new("table", Domain::Open)
    }
}

fn plain_table(seen: Arc<Seen>) -> Component {
    component(vec![], vec![table("table")], provider_decl(), move |_| Box::new(Provider(Kind::Plain, seen.clone())), GET_WGSL)
}

fn restart_table(seen: Arc<Seen>) -> Component {
    component(vec![], vec![table("table").offers("cursor")], provider_decl(), move |_| Box::new(Provider(Kind::Restart, seen.clone())), RESTART_WGSL)
}

fn small_table(seen: Arc<Seen>) -> Component {
    component(vec![], vec![table("table").offers("cursor")], provider_decl(), move |_| Box::new(Provider(Kind::Small, seen.clone())), SMALL_WGSL)
}

fn large_table(seen: Arc<Seen>) -> Component {
    component(vec![], vec![table("table").offers("cursor")], provider_decl(), move |_| Box::new(Provider(Kind::Large, seen.clone())), LARGE_WGSL)
}

/// Per index `k`: the first non-zero value at or after `k` (0 if none), with a cursor kept
/// from one lookup to the next if `CURSOR`.
fn seek<const CURSOR: bool>(t: &(dyn Table + Send + Sync), k: u32) -> u32 {
    let mut at = Cursor::default();
    (k..N).map(|j| if CURSOR { t.get_at(j, &mut at) } else { t.get(j) }).find(|&v| v != 0).unwrap_or(0)
}

struct Seeker<const CURSOR: bool>;

impl<const CURSOR: bool> DynNode for Seeker<CURSOR> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let t: TableValue = io.input::<TableValue>(1).clone();
        let (extent, rows) = (io.extent, io.rows);
        io.put(0, planted::grid::collect(extent, rows, |px| seek::<CURSOR>(&*t, px[0])));
    }
}

/// The reader's code: with the cursor and without; it never names the cursor's fields.
const SEEK_WGSL: &str = "
fn $self.seek(px: vec2<u32>, extent: vec2<u32>) -> u32 {
$if table.cursor
    var at: $table.cursor;
$end
    var j = px.x;
    while (j < 16u) {
$if table.cursor
        let v = $table.get_at(j, &at);
$else
        let v = $table.get(j);
$end
        if (v != 0u) { return v; }
        j += 1u;
    }
    return 0u;
}
";

/// A reader that never knew cursors: [`SEEK_WGSL`]'s code without.
const PLAIN_SEEK_WGSL: &str = "
fn $self.seek(px: vec2<u32>, extent: vec2<u32>) -> u32 {
    var j = px.x;
    while (j < 16u) {
        let v = $table.get(j);
        if (v != 0u) { return v; }
        j += 1u;
    }
    return 0u;
}
";

fn grid_decl() -> FnDecl {
    FnDecl {
        reads: vec![Read::Input { input: 1, how: Access::Calls }],
        writes: vec![Write::Output { port: 0, how: Out::One }],
        pure: true,
        apis: vec![apis().0, apis().1],
        ..FnDecl::new("seek", Domain::Grid(Extent { input: 0, shape: planted::flat }))
    }
}

fn seeker() -> Component {
    component(
        vec![list("size"), table("table").chooses("cursor")],
        vec![list("out")],
        grid_decl(),
        |k| if k.offered(1, "cursor") { Box::new(Seeker::<true>) } else { Box::new(Seeker::<false>) },
        SEEK_WGSL,
    )
}

fn plain_seeker() -> Component {
    component(vec![list("size"), table("table")], vec![list("out")], grid_decl(), |_| Box::new(Seeker::<false>), PLAIN_SEEK_WGSL)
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
    let api = |native: bool| lib.apis().iter().find(|(_, a)| a.facts.native == native).expect("an API").0;
    APIS.get_or_init(|| (api(true), api(false)));
    let text = lib.apis().iter().position(|(_, a)| !a.facts.native).unwrap();
    let d = lib.apis()[text].1.clone();
    let (inner, recording) = (d.open.clone(), seen.clone());
    lib.apis_mut()[text].1 = ApiDecl {
        open: mr_core::opener(move |device| Ok(Box::new(Recording(inner(device)?, recording.clone())))),
        ..d
    };
    let table = |make: fn(Arc<Seen>) -> Component| {
        let seen = seen.clone();
        mr_core::component_maker(move || make(seen.clone()))
    };
    lib.components_mut().extend([
        ("size", mr_core::component_maker(size)),
        ("plain_table", table(plain_table)),
        ("restart_table", table(restart_table)),
        ("small_table", table(small_table)),
        ("large_table", table(large_table)),
        ("seeker", mr_core::component_maker(seeker)),
        ("plain_seeker", mr_core::component_maker(plain_seeker)),
    ]);
    lib
}

/// Readers `reader` over each provider of `tables` (nodes `tK`, readers `sK`, outputs
/// `seekK`), the readers and providers in kernel `gpu` if `gpu`.
fn planted_graph(tables: &[&str], reader: &str, gpu: bool) -> Graph {
    let at = if gpu { " in gpu" } else { "" };
    let mut text = format!("{}node n = size\n", if gpu { "kernel gpu = gpu\n" } else { "" });
    for (k, t) in tables.iter().enumerate() {
        text += &format!(
            "node t{k} = {t}{at}\nnode s{k} = {reader}{at}\nedge n.size -> s{k}.size\nedge t{k}.table -> s{k}.table\noutput seek{k} = s{k}.out\n"
        );
    }
    Graph::parse(&text).unwrap_or_else(|e| panic!("{e:?}"))
}

/// Whether a GPU opens here.
fn gpu_opens(lib: &Library) -> bool {
    match mr_core::Program::compile(&planted_graph(&["plain_table"], "seeker", true), lib) {
        Ok(_) => true,
        Err(e) => {
            assert!(unopened(&e), "{e:?}");
            eprintln!("SKIPPED on the GPU: {e:?}");
            false
        }
    }
}

fn given(p: &mr_core::Program, edge: &str) -> Vec<FnGiven> {
    p.edges().iter().find(|e| e.edge == edge).unwrap_or_else(|| panic!("no edge {edge}")).functions.clone()
}

fn outputs(p: &mut mr_core::Program) -> HashMap<String, Vec<u32>> {
    p.frame_stored().unwrap_or_else(|f| panic!("{f}")).into_iter().map(|(n, w, _)| (n, w.to_vec())).collect()
}

/// One reader over providers whose cursors differ in type and size (one graph), over a
/// provider whose cursor restarts every time, and over one without a cursor: every result
/// equals; on the CPU the lookups given a cursor resume (fewer descents than the restarting
/// provider makes, which descends once per lookup) and a provider without a cursor is never
/// given one; on the GPU each provider's own cursor type is compiled in under the reader,
/// whose code names none of its fields.
#[test]
fn a_cursor_is_kept_by_the_caller_and_resumes_the_provider_s_lookups() {
    let seen = Arc::new(Seen::default());
    let lib = library(&seen);
    let want: Vec<u32> = (0..N).map(|k| seek::<false>(&Data(Kind::Plain, seen.clone()), k)).collect();
    for field in ["block", "base", "check", "unused"] {
        assert!(!SEEK_WGSL.contains(field), "the reader names the cursor's field {field}");
    }
    let gpu = gpu_opens(&lib);
    for on_gpu in [false, true] {
        if on_gpu && !gpu {
            continue;
        }
        let place = if on_gpu { "gpu" } else { "cpu" };
        let mut descents = HashMap::new();
        for tables in [&["small_table", "large_table"][..], &["restart_table"], &["plain_table"]] {
            let what = format!("{tables:?}, {place}");
            seen.recorded();
            let mut p = mr_core::Program::compile(&planted_graph(tables, "seeker", on_gpu), &lib).unwrap_or_else(|e| panic!("{what}: {e:?}"));
            let sources = seen.recorded();
            let offered = tables[0] != "plain_table";
            for k in 0..tables.len() {
                let how = if offered { Given::Own } else { Given::Without };
                assert_eq!(given(&p, &format!("t{k}.table -> s{k}.table")), vec![FnGiven { name: "cursor", how }], "{what}");
            }
            seen.descents.store(0, Ordering::Relaxed);
            seen.with_cursor.store(0, Ordering::Relaxed);
            for frame in 0..2 {
                let out = outputs(&mut p);
                for k in 0..tables.len() {
                    assert_eq!(out[&format!("seek{k}")], want, "{what}, frame {frame}");
                }
            }
            if on_gpu {
                let cursors: Vec<&str> = sources.iter().flat_map(|s| s.lines()).filter(|l| l.contains("_table__cursor {")).collect();
                let expect: &[&str] = match tables[0] {
                    "small_table" => &["{ block: u32 }", "{ block: u32, base: u32, check: vec2<u32> }"],
                    "restart_table" => &["{ unused: u32 }"],
                    _ => &[],
                };
                assert_eq!(cursors.len(), expect.len(), "{what}: {cursors:?}");
                for e in expect {
                    assert!(cursors.iter().any(|l| l.contains(e)), "{what}: {e} among {cursors:?}");
                }
                assert_eq!(sources.iter().any(|s| s.contains("_table__get_at(")), offered, "{what}");
            } else {
                let (d, w) = (seen.descents.load(Ordering::Relaxed), seen.with_cursor.load(Ordering::Relaxed));
                if !offered {
                    assert_eq!(w, 0, "{what}: a cursor given");
                }
                descents.insert(tables[0], (d, w));
            }
        }
        if !on_gpu {
            let ((small, w2), (restart, w1)) = (descents["small_table"], descents["restart_table"]);
            // Two readers there, one here: per reader, fewer descents than lookups.
            assert_eq!(restart, w1, "the restarting provider descends once per lookup");
            assert_eq!(w2, 2 * w1, "{descents:?}");
            assert!(small < w2 / 2, "lookups resumed from the cursor: {descents:?}");
        }
    }
}

/// Without a cursor (the provider offers none) the reader's built code is that of a reader
/// written without cursors, word for word.
#[test]
fn the_empty_cursor_leaves_the_built_code_as_before() {
    let seen = Arc::new(Seen::default());
    let lib = library(&seen);
    if !gpu_opens(&lib) {
        return;
    }
    let mut built = vec![];
    for reader in ["seeker", "plain_seeker"] {
        seen.recorded();
        let mut p = mr_core::Program::compile(&planted_graph(&["plain_table"], reader, true), &lib).unwrap_or_else(|e| panic!("{e:?}"));
        outputs(&mut p);
        built.push(seen.recorded());
    }
    assert!(!built[0].is_empty());
    assert_eq!(built[0], built[1]);
    assert!(built[0].iter().all(|s| !s.contains("cursor") && !s.contains("get_at")));
}

const SCREEN: [u32; 2] = [160, 100];

/// Two frames of `g`'s image (the world arrives on the first).
fn images(lib: &Library, g: &Graph) -> (mr_core::Program, Vec<Image>) {
    let mut p = mr_core::Program::compile_with(g, lib, Options::default()).unwrap_or_else(|e| panic!("{e:?}"));
    let images = (0..2)
        .map(|_| {
            let _ = mr_parts::set_size(&mut p, SCREEN);
            let out = p.frame().unwrap_or_else(|f| panic!("{f}"));
            mr_parts::images(&out, Some(SCREEN)).into_iter().find(|(n, _)| n == "image").unwrap().1
        })
        .collect();
    (p, images)
}

/// Each storage that fits the spine, those offering a cursor (the two-level one) and those
/// not (as each declares), its walk on the CPU and on the GPU: images equal to the
/// reference's; the edge into the walk gives the storage's cursor or not; the walk's shader
/// passes it to `material_at` and `empty_at` where given and holds none elsewhere.
#[test]
fn the_walk_resumes_the_storage_s_lookups_on_the_spine_where_it_offers_a_cursor() {
    let _keep = mr_core::Keep::new();
    let seen = Arc::new(Seen::default());
    let lib = library(&seen);
    let (_, reference) = images(&lib, &graph("spine-reference.graph"));
    let spine = graph("spine.graph");
    let storages: Vec<(&str, bool)> = lib
        .components()
        .iter()
        .filter(|(_, make)| mr_core::meta::meaning(&lib, &make()) == Some(mr_core::Meaning::Compared))
        .filter(|(c, _)| {
            let mut g = spine.clone();
            let store_id = mr_testing::storage(&g).id.clone();
            g.nodes.iter_mut().find(|n| n.id == store_id).unwrap().component = c.to_string();
            mr_core::Program::compile(&g, &lib).is_ok()
        })
        .map(|(c, make)| (*c, make().outputs.iter().any(|o| o.offers.contains(&"cursor"))))
        .collect();
    assert!(storages.iter().any(|s| s.1) && storages.iter().any(|s| !s.1), "{storages:?}");
    for name in ["spine.graph", "spine-gpu.graph"] {
        for &(store, cursor) in &storages {
            let mut g = graph(name);
            let store_id = mr_testing::storage(&g).id.clone();
            g.nodes.iter_mut().find(|n| n.id == store_id).unwrap().component = store.into();
            let what = format!("{name}, {store}");
            if let Err(e) = mr_core::Program::compile(&g, &lib) {
                assert!(name.contains("gpu"), "{what}: {e:?}");
                eprintln!("SKIPPED {what}: {e:?}");
                continue;
            }
            seen.recorded();
            let (p, got) = images(&lib, &g);
            let sources = seen.recorded();
            for (f, image) in got.iter().enumerate() {
                assert_eq!(image.matching(&reference[f]), 1.0, "{what}, frame {f}");
            }
            let how = if cursor { Given::Own } else { Given::Without };
            assert!(given(&p, "store.volume -> walk.volume").contains(&FnGiven { name: "cursor", how }), "{what}");
            let walks: Vec<&String> = sources.iter().filter(|s| s.contains("_query__cast(")).collect();
            assert_eq!(walks.is_empty(), !name.contains("gpu"), "{what}: the walk's shader recorded");
            for s in walks {
                assert_eq!(s.contains("_volume__material_at(") && s.contains("_volume__empty_at("), cursor, "{what}");
                assert_eq!(s.contains("_volume__cursor;"), cursor, "{what}: the walk holds the cursor only where given");
            }
        }
    }
}

/// The walk asks `empty` of cubes of the side the storage states (`empty_side`): the spine's
/// storage with bricks of other sides than its default (its knob `brick`), on the CPU and on
/// the GPU, gives images equal to the reference's; the walk's shader asks the grid's own side.
#[test]
fn the_walk_asks_empty_of_cubes_of_the_side_the_storage_states() {
    let _keep = mr_core::Keep::new();
    let seen = Arc::new(Seen::default());
    let lib = library(&seen);
    let (_, reference) = images(&lib, &graph("spine-reference.graph"));
    for name in ["spine.graph", "spine-gpu.graph"] {
        for side in [1.0, 2.0, 8.0, 16.0] {
            let mut g = graph(name);
            let store_id = mr_testing::storage(&g).id.clone();
            let store = g.nodes.iter_mut().find(|n| n.id == store_id).unwrap();
            let make = &lib.components().iter().find(|(c, _)| *c == store.component).unwrap().1;
            assert!(make().outputs[0].offers.contains(&"empty_side"), "the spine's storage states its side");
            store.knobs.push(("brick".into(), side));
            let what = format!("{name}, bricks of {side}");
            if name.contains("gpu") && !gpu_opens(&lib) {
                eprintln!("SKIPPED {what}: no GPU");
                continue;
            }
            seen.recorded();
            let (_, got) = images(&lib, &g);
            for (f, image) in got.iter().enumerate() {
                assert_eq!(image.matching(&reference[f]), 1.0, "{what}, frame {f}");
            }
            let walks: Vec<String> = seen.recorded().into_iter().filter(|s| s.contains("_query__cast(")).collect();
            assert_eq!(walks.is_empty(), !name.contains("gpu"), "{what}: the walk's shader recorded");
            // The grid's own side, not the type's default.
            let asks = |s: &String| s.contains("_volume__empty_side()") && !s.contains("-> i32 { return 4; }");
            assert!(walks.iter().all(asks), "{what}");
        }
    }
}
