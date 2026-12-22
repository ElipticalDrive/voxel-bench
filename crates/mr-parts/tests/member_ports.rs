//! Members on the GPU: a planted type of members, `nest`, its member `a` a value of open
//! functions (`get(k)`) and its member `inner` a type of members again, whose member `u` is
//! such a value. A provider gives each member's functions where it is held, named in its WGSL
//! as `$self.out.a.get` and `$self.out.inner.u.get`; one reader calls `$t.a.get`, another
//! `$t.inner.u.get`, over a grid. On the CPU and in a kernel on the GPU, every value equals.
use mr_testing::unopened;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use mr_core::{
    Access, ApiType, Category, Component, Domain, DynNode, Extent, FnDecl, Graph, Io, Library, Out, Parts, Port, Read, Stored,
    TypePart, Value, Write,
};
use mr_parts::planted;
use mr_testing::{built, placed};

const N: u32 = 16;

/// The library's (native, text) API names.
static APIS: OnceLock<(&'static str, &'static str)> = OnceLock::new();

fn apis() -> (&'static str, &'static str) {
    *APIS.get().expect("set by `library`")
}

/// Values by index.
type Get = Arc<dyn Fn(u32) -> u32 + Send + Sync>;

struct Nest;
struct Inner;
struct A(Get);
struct U(Get);

const NEST: &[TypePart] = &[
    TypePart { name: "a", doc: "a member of open functions", needs: &[] },
    TypePart { name: "inner", doc: "a member of members", needs: &[] },
];
const INNER: &[TypePart] = &[TypePart { name: "u", doc: "a member of open functions", needs: &[] }];

fn inner_variant(held: u32) -> Port {
    match held {
        1 => Port::of::<U>("").category(Category::new("nest inner u", "values by index")),
        _ => Port::of::<Inner>("").category(Category::new("nest inner", "a member of members")),
    }
}

fn nest_variant(held: u32) -> Port {
    match held {
        1 => Port::of::<A>("").category(Category::new("nest a", "values by index")),
        2 => inner_variant(0).parts(Parts { parts: INNER, variant: mr_core::variant(inner_variant), stated: &[], members: true, input_knobs: &[] }),
        _ => Port::of::<Nest>("").category(Category::new("nest", "a member and a member of members")),
    }
}

fn nest(name: &'static str) -> Port {
    Port { name, ..nest_variant(0) }.parts(Parts { parts: NEST, variant: mr_core::variant(nest_variant), stated: &[], members: true, input_knobs: &[] })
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

fn component(
    inputs: Vec<Port>,
    outputs: Vec<Port>,
    f: FnDecl,
    new: impl Fn(&mr_core::Knobs) -> Box<dyn DynNode> + Send + Sync + 'static,
    wgsl: &'static str,
) -> Component {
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

fn of_a(k: u32) -> u32 {
    k * 2 + 1
}

fn of_u(k: u32) -> u32 {
    k * 3 + 5
}

/// Gives each member held: `a` by [`of_a`], `inner.u` by [`of_u`].
struct Give(Option<usize>, Option<usize>);

impl DynNode for Give {
    fn call(&mut self, _: usize, io: &mut Io) {
        if let Some(a) = self.0 {
            io.put(a, A(Arc::new(of_a)));
        }
        if let Some(u) = self.1 {
            io.put(u, U(Arc::new(of_u)));
        }
    }
}

const GIVE_WGSL: &str = "
$holds out.a
fn $self.out.a.get(k: u32) -> u32 { return k * 2u + 1u; }
$end
$holds out.inner.u
fn $self.out.inner.u.get(k: u32) -> u32 { return k * 3u + 5u; }
$end
";

fn give() -> Component {
    let f = FnDecl {
        writes: vec![Write::Output { port: 0, how: Out::Callable }],
        pure: true,
        apis: vec![apis().0, apis().1],
        ..FnDecl::new("nest", Domain::Open)
    };
    let new = |k: &mr_core::Knobs| {
        let u = k.member_out(0, "inner").and_then(|i| k.member_out(i, "u"));
        Box::new(Give(k.member_out(0, "a"), u)) as Box<dyn DynNode>
    };
    component(vec![], vec![nest("out").gives("a").gives("inner.u")], f, new, GIVE_WGSL)
}

/// Per index `k`: the member read at `k`, plus 100.
struct Reader(usize, fn(&Value) -> &Get);

impl DynNode for Reader {
    fn call(&mut self, _: usize, io: &mut Io) {
        let get = (self.1)(io.value(self.0).expect("its member given")).clone();
        let (extent, rows) = (io.extent, io.rows);
        io.put(0, planted::grid::collect(extent, rows, |px| get(px[0]) + 100));
    }
}

fn reader(
    part: &'static str,
    at: fn(&mr_core::Knobs) -> Option<usize>,
    get: fn(&Value) -> &Get,
    wgsl: &'static str,
) -> Component {
    let f = FnDecl {
        reads: vec![Read::Input { input: 1, how: Access::Calls }],
        writes: vec![Write::Output { port: 0, how: Out::One }],
        pure: true,
        apis: vec![apis().0, apis().1],
        ..FnDecl::new("read", Domain::Grid(Extent { input: 0, shape: planted::flat }))
    };
    let new = move |k: &mr_core::Knobs| Box::new(Reader(at(k).expect("its member held"), get)) as Box<dyn DynNode>;
    component(vec![list("size"), nest("t").reads(part)], vec![list("out")], f, new, wgsl)
}

fn read_a() -> Component {
    reader(
        "a",
        |k| k.member_in(1, "a"),
        |v| &v.downcast_ref::<A>().expect("a").0,
        "fn $self.read(px: vec2<u32>, extent: vec2<u32>) -> u32 { return $t.a.get(px.x) + 100u; }\n",
    )
}

fn read_u() -> Component {
    reader(
        "inner.u",
        |k| k.member_in(k.member_in(1, "inner")?, "u"),
        |v| &v.downcast_ref::<U>().expect("u").0,
        "fn $self.read(px: vec2<u32>, extent: vec2<u32>) -> u32 { return $t.inner.u.get(px.x) + 100u; }\n",
    )
}

fn library() -> Library {
    let mut lib = mr_parts::library();
    let api = |native: bool| lib.apis().iter().find(|(_, a)| a.facts.native == native).expect("an API").0;
    APIS.get_or_init(|| (api(true), api(false)));
    lib.components_mut().extend([
        ("size", mr_core::component_maker(size)),
        ("give_nest", mr_core::component_maker(give)),
        ("read_a", mr_core::component_maker(read_a)),
        ("read_u", mr_core::component_maker(read_u)),
    ]);
    lib
}

/// The planted graph, its provider and readers in kernel `gpu` if `gpu`; `readers` of them.
fn graph(gpu: bool, readers: &[&str]) -> Graph {
    built(|s| {
        let gpu = gpu.then(|| s.kernel(&["gpu"]));
        let n = s.node("size").named("n");
        let t = placed(s.node("give_nest").named("t"), gpu);
        for r in readers {
            let reader = placed(s.node(r).named(r), gpu);
            reader.read("size", n.out("size"));
            reader.read("t", t.out("out"));
            s.output(reader.out("out")).named(r);
        }
    })
}

fn outputs(p: &mut mr_core::Program) -> HashMap<String, Vec<u32>> {
    p.next_stored().unwrap_or_else(|f| panic!("{f}")).into_iter().map(|(n, w, _)| (n, w.to_vec())).collect()
}

/// A reader by name and the values it reads, before it adds 100.
type Reads = (&'static str, fn(u32) -> u32);

/// A node giving members and nodes reading a member and a member of a member, by the open
/// functions of each, equal on the CPU and on the GPU; read alone, each member is given alone.
#[test]
fn members_and_members_of_members_are_given_and_read_on_the_gpu_by_their_dotted_names() {
    let lib = library();
    let want = |f: fn(u32) -> u32| (0..N).map(|k| f(k) + 100).collect::<Vec<u32>>();
    let (a, u): (Reads, Reads) = (("read_a", of_a), ("read_u", of_u));
    for on_gpu in [false, true] {
        for readers in [&[a, u][..], &[a], &[u]] {
            let names: Vec<&str> = readers.iter().map(|r| r.0).collect();
            let what = format!("{names:?} {}", if on_gpu { "on the gpu" } else { "on the cpu" });
            let mut p = match mr_core::Program::compile(&graph(on_gpu, &names), &lib) {
                Ok(p) => p,
                Err(e) if on_gpu && unopened(&e) => {
                    eprintln!("SKIPPED on the GPU: {e:?}");
                    return;
                }
                Err(e) => panic!("{what}: {e:?}"),
            };
            for frame in 0..2 {
                let out = outputs(&mut p);
                for (r, f) in readers {
                    assert_eq!(out[*r], want(*f), "{what}, frame {frame}");
                }
            }
        }
    }
}
