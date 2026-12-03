//! A caller of open functions over `Domain::Once` (one call a frame, no index), with planted
//! components defined here (their node objects and element functions in
//! `mr_parts::planted::once`): a table giving `pick(k) = 7 k + 3`, and a caller returning
//! `pick(5) + pick(7)`. On the CPU apart (the table's value called at run time through its
//! dynamic form) and fused (the caller built with the table's own value compiled in, calling
//! none through the dynamic form), and on the GPU apart and fused: each frame's value is the one
//! computed directly.
use mr_testing::unopened;
use std::sync::OnceLock;

use mr_core::{
    Access, ApiType, Builds, Component, Domain, DynNode, FnDecl, Graph, Library, Options, Out, Port, Program, Read,
    Stored, Value, Write,
};
use mr_parts::planted::{self, once};

/// The value computed directly.
fn direct() -> u32 {
    once::Pick::pick(&once::Table, 5) + once::Pick::pick(&once::Table, 7)
}

static APIS: OnceLock<(&'static str, &'static str)> = OnceLock::new();

fn apis() -> (&'static str, &'static str) {
    *APIS.get().expect("set by `library`")
}

fn upload(v: &Value) -> Vec<u32> {
    v.downcast_ref::<Vec<u32>>().expect("a list").clone()
}

fn download(w: &[u32], _: Option<Value>) -> Value {
    Box::new(w.to_vec())
}

fn list(name: &'static str) -> Port {
    static TYPES: OnceLock<[ApiType; 1]> = OnceLock::new();
    Port::of::<Vec<u32>>(name)
        .stored(Stored {
            words: 1,
            types: TYPES.get_or_init(|| [ApiType { api: apis().1, name: "u32", decls: "" }]),
            shared: None,
            upload,
            download,
            measure: None,
            fields: &[],
        })
        .code(apis().0, planted::grid::CODE)
}

fn table_port(name: &'static str) -> Port {
    Port::of::<once::Value>(name).code(apis().0, once::OPEN)
}

fn component(inputs: Vec<Port>, outputs: Vec<Port>, f: FnDecl, new: fn() -> Box<dyn DynNode>, scalar: &'static str, wgsl: &'static str) -> Component {
    Component {
        doc: "A planted part.",
        inputs,
        outputs,
        knobs: vec![],
        functions: vec![f],
        new: mr_core::node_maker(move |_| new()),
        code: vec![(apis().0, scalar), (apis().1, wgsl)],
        meta: &[],
        known: mr_core::known_maker(mr_core::known::none),
        cases: Default::default(),
    }
}

const TABLE_WGSL: &str = "
fn $self.table.pick(k: u32) -> u32 {
    return 7u * k + 3u;
}
";

const ASK_WGSL: &str = "
fn $self.ask() -> u32 {
    return $table.pick(5u) + $table.pick(7u);
}
";

fn table() -> Component {
    let f = FnDecl {
        name: "table",
        domain: Domain::Open,
        reads: vec![],
        writes: vec![Write::Output { port: 0, how: Out::Callable }],
        pure: true,
        apis: vec![apis().0, apis().1],
    };
    component(vec![], vec![table_port("table")], f, || Box::new(once::Giver), once::GIVE, TABLE_WGSL)
}

fn asker() -> Component {
    let f = FnDecl {
        name: "ask",
        domain: Domain::Once,
        reads: vec![Read::Input { input: 0, how: Access::Calls }],
        writes: vec![Write::Output { port: 0, how: Out::One }],
        pure: true,
        apis: vec![apis().0, apis().1],
    };
    component(vec![table_port("table")], vec![list("out")], f, || Box::new(once::Asker), once::ASK, ASK_WGSL)
}

fn library() -> Library {
    let mut lib = mr_parts::library();
    let api = |native: bool| lib.apis.iter().find(|(_, a)| a.facts.native == native).expect("an API").0;
    APIS.get_or_init(|| (api(true), api(false)));
    lib.components.extend([("table", mr_core::component_maker(table)), ("asker", mr_core::component_maker(asker))]);
    lib
}

fn graph(gpu: bool) -> Graph {
    let (head, at) = if gpu { ("kernel gpu = gpu\n", " in gpu") } else { ("", "") };
    let text = format!("{head}node t = table{at}\nnode a = asker{at}\nedge t.table -> a.table\noutput ask = a.out\n");
    Graph::parse(&text).unwrap_or_else(|e| panic!("{e:?}"))
}

#[test]
fn a_caller_over_once_calls_its_provider_s_open_functions_whichever_way_it_runs() {
    let lib = library();
    let want = direct();
    assert_eq!(want, 38 + 52);
    let mut ran = 0;
    for (gpu, fused) in [(false, false), (false, true), (true, false), (true, true)] {
        let what = format!("{} {}", if gpu { "gpu" } else { "cpu" }, if fused { "fused" } else { "apart" });
        // An edge of open functions takes no mark: it is built with its caller, or not (`fuse`).
        let options = Options { builds: Builds::Wait, swap_checks: 0, fuse: fused, ..Options::default() };
        let mut p = match Program::compile_with(&graph(gpu), &lib, options) {
            Err(e) if unopened(&e) => {
                eprintln!("SKIPPED {what}: {e:?}");
                continue;
            }
            Err(e) => panic!("{what}: {e:?}"),
            Ok(p) => p,
        };
        let open = p.open_calls();
        for frame in 0..3 {
            open.counting(true);
            let out = p.frame_stored().unwrap_or_else(|f| panic!("{what}: {f}"));
            let calls = open.calls();
            open.counting(false);
            let (_, words, _) = out.iter().find(|(n, _, _)| n == "ask").unwrap_or_else(|| panic!("{what}: no output"));
            assert_eq!(words, &vec![want], "{what}, frame {frame}");
            if !gpu && fused {
                assert_eq!(calls, 0, "{what}, frame {frame}: calls through the dynamic form in the built form");
            }
            // A pure function over unchanged reads is not run again: the first frame calls.
            if !gpu && !fused && frame == 0 {
                assert!(calls >= 2, "{what}, frame {frame}: {calls} calls through the dynamic form");
            }
        }
        ran += 1;
    }
    assert!(ran >= 2, "ran {ran} of 4 ways");
}
