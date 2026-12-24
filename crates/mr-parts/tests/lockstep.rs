//! Lockstep: two producers of which the reading one has work only when the writing one finished a
//! value are one part, the asynchronous edges between them ordinary ones inside it. A chain of
//! three planted producers is one task of the scheduler, each value of its first passing through
//! all three before the next is made; the free and the deterministic schedule give the values
//! they give with the chain kept apart (two values let wait on its edges), matched by what they
//! were made from: every one, once, in order. A chain over a grid is fused across its
//! asynchronous edge by the rules of fusion, and stored with fusion off, giving the values of the
//! same chain with ordinary edges, its grid of another size in every run. Kept apart, the report
//! of the edge naming why: an edge from or to the caller's part, a gate, a value the caller sets,
//! a cycle, more than one value let wait, a reader of two writers, a writer of two readers, a
//! reader taking an input node, one keeping a value of its own from run to run, one stating no
//! purity (a joined group: tests/groups.rs). An edge inside a chain is observed, from the start or
//! while it runs, the chain staying one part and losing no value; it counts what arrived there.
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mr_core::{Access, Builds, Component, Domain, DynNode, EdgeHow, Extent, FnDecl, BuiltStructure, Io, KnobDecl, Library, Options, Out, Port, Program, Read, Stored, Write};
use mr_parts::planted;
use mr_core::structure::{Gate, Input, Node, Output, Structure};
use mr_testing::built;

/// The knob `id` of each planted node that ran on a value, in the order of the runs.
type Runs = Arc<Mutex<Vec<u32>>>;

fn native() -> Vec<&'static str> {
    mr_parts::library().apis().iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect()
}

fn numbers(name: &'static str) -> Port {
    let words = |v: &mr_core::Value| v.downcast_ref::<Vec<u32>>().expect("numbers").clone();
    Port::of::<Vec<u32>>(name).stored(Stored::new(1, words, |w, _, _| Box::new(w.to_vec()))).code(native()[0], planted::grid::CODE)
}

/// Gives which of its runs this is: once, or as the size (that many, 1) of a grid.
struct Count {
    size: bool,
    count: u32,
    runs: Runs,
}

impl DynNode for Count {
    fn call(&mut self, _: usize, io: &mut Io) {
        self.count += 1;
        self.runs.lock().unwrap().push(0);
        io.put(0, if self.size { vec![self.count, 1] } else { vec![self.count] });
    }
}

/// Gives ten times what it reads first and its `id`; nothing where nothing came.
struct Add(u32, Runs);

impl DynNode for Add {
    fn call(&mut self, _: usize, io: &mut Io) {
        let gives: Vec<u32> = io.input::<Vec<u32>>(0).iter().map(|v| v * 10 + self.0).collect();
        if !gives.is_empty() {
            self.1.lock().unwrap().push(self.0);
        }
        io.put(0, gives);
    }
}

/// A planted node taking `inputs`, each asynchronously or not, run once a run.
fn node(inputs: &[&'static str], pure: bool, new: impl Fn(&mr_core::Knobs) -> Box<dyn DynNode> + Send + Sync + 'static) -> Component {
    Component {
        inputs: inputs.iter().map(|n| numbers(n).asynchronous()).collect(),
        outputs: vec![numbers("out")],
        knobs: vec![KnobDecl { name: "id", ..Default::default() }],
        functions: vec![FnDecl {
            reads: (0..inputs.len()).map(|input| Read::Input { input, how: Access::AtAny }).collect(),
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure,
            apis: native(),
            ..FnDecl::new("run", Domain::Once)
        }],
        ..Component::new("A planted node.", mr_core::node_maker(new))
    }
}

/// A planted node over the grid its input `size` states.
fn over_grid(name: &'static str, inputs: Vec<Port>, reads: Vec<Read>, code: &'static str, new: fn() -> Box<dyn DynNode>) -> Component {
    let size = inputs.iter().position(|p| p.name == "size").expect("a size");
    Component {
        inputs,
        outputs: vec![numbers("out")],
        functions: vec![FnDecl {
            reads,
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec![native()[0]],
            ..FnDecl::new(name, Domain::Grid(Extent { input: size, shape: &planted::FLAT }))
        }],
        code: vec![(native()[0], code)],
        ..Component::new("A planted node over a grid.", mr_core::node_maker(move |_| new()))
    }
}

fn library(runs: &Runs) -> Library {
    let mut lib = mr_parts::library();
    let count = |size| {
        let runs = runs.clone();
        mr_core::component_maker(move || {
            let runs = runs.clone();
            node(&[], false, move |_| Box::new(Count { size, count: 0, runs: runs.clone() }))
        })
    };
    let add = |inputs: &'static [&'static str], pure| {
        let runs = runs.clone();
        mr_core::component_maker(move || {
            let runs = runs.clone();
            node(inputs, pure, move |k| Box::new(Add(k.get("id") as u32, runs.clone())))
        })
    };
    lib.components_mut().extend([
        ("count", count(false)),
        ("size", count(true)),
        ("add", add(&["in"], true)),
        ("add_two", add(&["in", "too"], true)),
        ("add_keeping", add(&["in"], false)),
        ("ramp", mr_core::component_maker(|| over_grid("ramp_grid", vec![numbers("size")], vec![], planted::RAMP_GRID, || Box::new(planted::RampGrid)))),
        ("lift", mr_core::component_maker(|| {
            let inputs = vec![numbers("m").asynchronous(), numbers("size").asynchronous()];
            over_grid("lift", inputs, vec![Read::Input { input: 0, how: Access::AtOwn }], planted::LIFT, || Box::new(planted::Lift))
        })),
    ]);
    lib
}

fn compiled(structure: &BuiltStructure, options: Options) -> (Program, Runs) {
    let runs = Runs::default();
    let options = Options { builds: Builds::Wait, ..options };
    let p = Program::compile_with(structure, &library(&runs), options).unwrap_or_else(|e| panic!("{structure}: {e:?}"));
    (p, runs)
}

/// The values of output `name` that came, asking until there are `n` (60 s bound a hang).
fn came(p: &mut Program, name: &str, n: usize) -> Vec<Vec<u32>> {
    let (mut got, start) = (vec![], Instant::now());
    while got.len() < n {
        assert!(start.elapsed() < Duration::from_secs(60), "values stopped coming: {got:?}");
        let out = p.next_stored().unwrap_or_else(|f| panic!("{f}"));
        got.extend(out.into_iter().filter(|o| o.0 == name && !o.1.is_empty()).map(|o| o.1.to_vec()));
    }
    got
}

/// The node `name` of `component`, its knob `id` as given.
fn part<'s>(s: &'s Structure, name: &str, component: &str, id: i32) -> Node<'s> {
    s.node(component).named(name).knob("id", id)
}

/// A chain of three producers read by the caller's part; `waiting` values let wait on the
/// edges inside it, where stated.
fn chain(waiting: Option<i32>) -> BuiltStructure {
    built(|s| {
        let a = s.node("count").named("a");
        let (b, c, r) = (part(s, "b", "add", 1), part(s, "c", "add", 2), part(s, "r", "add", 3));
        for (from, to) in [(a, b), (b, c)] {
            let edge = to.read("in", from.out("out")).asynchronous();
            if let Some(waiting) = waiting {
                edge.knob("waiting", waiting);
            }
        }
        r.read("in", c.out("out")).asynchronous();
        s.output(r.out("out")).named("r");
    })
}

/// The report of edge `edge` of `p`.
fn report(p: &Program, edge: &str) -> mr_core::EdgeShown {
    p.edges().iter().find(|e| e.edge == edge).unwrap_or_else(|| panic!("{edge} in {:?}", p.edges())).clone()
}

#[test]
fn a_chain_in_lockstep_is_one_task_giving_the_values_it_gives_apart() {
    // What came through a, b, c and r of a's n-th value.
    let want: Vec<Vec<u32>> = (1..=20).map(|n| vec![n * 1000 + 123]).collect();
    for deterministic in [false, true] {
        let options = Options { deterministic, ..Options::default() };
        let (mut apart, _) = compiled(&chain(Some(2)), options);
        assert_eq!(apart.tasks(), 3);
        assert_eq!(came(&mut apart, "r", 20), want, "apart, deterministic {deterministic}");
        let (mut p, runs) = compiled(&chain(None), options);
        assert_eq!(p.tasks(), 1);
        assert_eq!(came(&mut p, "r", 20), want, "one part, deterministic {deterministic}");
        for edge in ["a.out -> b.in", "b.out -> c.in"] {
            let shown = report(&p, edge);
            assert_eq!(shown.how, EdgeHow::Asynchronous { waiting: Some(1) });
            assert!(matches!(shown.lockstep, Some(Ok(EdgeHow::Stored(_)))), "{shown}");
            assert!(shown.to_string().contains("in lockstep, one part with its writer: stored"), "{shown}");
        }
        // Each run's values taken where they were made: one a run.
        let arrived = p.arrived();
        let of = |node: &str| arrived.iter().find(|a| a.0 == node).expect("counted").1;
        assert!(of("a") >= 20 && of("b") >= 20 && of("c") == 20, "{arrived:?}");
        drop(p);
        let inside: Vec<u32> = runs.lock().unwrap().iter().copied().filter(|&id| id != 3).collect();
        assert!(inside.chunks(3).all(|run| run == [0, 1, 2]), "{inside:?}");
    }
}

#[test]
fn a_chain_in_lockstep_is_fused_by_the_rules_of_fusion() {
    // The edges into `w`: asynchronous or not, and the values they let wait.
    let text = |asynchronous: bool, waiting: Option<i32>| {
        built(|s| {
            let size = s.node("size").named("s");
            let (v, w) = (s.node("ramp").named("v"), s.node("lift").named("w"));
            let r = part(s, "r", "add", 3);
            v.read("size", size.out("out"));
            for (port, from) in [("m", v), ("size", size)] {
                let mut edge = w.read(port, from.out("out"));
                if asynchronous {
                    edge = edge.asynchronous();
                }
                if let Some(waiting) = waiting {
                    edge.knob("waiting", waiting);
                }
            }
            r.read("in", w.out("out")).asynchronous();
            s.output(r.out("out")).named("r");
        })
    };
    let want: Vec<Vec<u32>> = (1..=10).map(|n| (0..n).map(|i| (i * 5 + 2) % 53 * 10 + 3).collect()).collect();
    let cases = [(true, None, true, 1), (true, None, false, 1), (true, Some(2), true, 2), (false, None, true, 1), (false, None, false, 1)];
    for (asynchronous, waiting, fuse, tasks) in cases {
        let (mut p, _) = compiled(&text(asynchronous, waiting), Options { fuse, ..Options::default() });
        assert_eq!(p.tasks(), tasks);
        let shown = report(&p, "v.out -> w.m");
        match (tasks, fuse) {
            _ if !asynchronous => assert_eq!((shown.lockstep.clone(), shown.how == EdgeHow::Fused), (None, fuse)),
            (1, true) => assert_eq!(shown.lockstep, Some(Ok(EdgeHow::Fused))),
            (1, false) => assert_eq!(shown.lockstep, Some(Ok(EdgeHow::Stored("fusion is off".into())))),
            _ => assert!(matches!(shown.lockstep, Some(Err(_))), "{shown}"),
        }
        assert_eq!(came(&mut p, "r", 10), want, "{shown}");
    }
}

#[test]
fn parts_not_provably_in_lockstep_stay_apart_saying_why() {
    // The nodes, the edges into the caller's `r` last; the tasks there are; an edge and why its
    // parts are apart.
    // What is added to the caller's node `r`.
    type Added = for<'s> fn(&'s Structure, Node<'s>);
    fn a<'s>(s: &'s Structure) -> Node<'s> {
        s.node("count").named("a")
    }
    fn b<'s>(s: &'s Structure) -> Node<'s> {
        s.node("add").named("b")
    }
    fn x<'s>(s: &'s Structure) -> Input<'s> {
        s.input("Vec<u32>").named("x")
    }
    // `b` reading `from` as it arrives and read so by `r`.
    fn through<'s>(b: Node<'s>, from: impl Into<Output<'s>>, r: Node<'s>) {
        b.read("in", from).asynchronous();
        r.read("in", b.out("out")).asynchronous();
    }
    let cases: [(&str, Added, usize, &str, &str); 11] = [
        ("the caller asks", |s, r| {
            r.read("in", a(s).out("out")).asynchronous();
        }, 1, "a.out -> r.in", "the caller asks for its part's values at its own pace"),
        ("a gate", |s, r| {
            let (a, b) = (a(s), b(s));
            b.read("in", a.out("out")).asynchronous().gate(Gate::default().knob("latency", 0));
            r.read("in", b.out("out")).asynchronous();
        }, 3, "a.out -> b.in", "it passes a gate"),
        ("the caller sets", |s, r| {
            let x = x(s);
            through(b(s), x, r);
        }, 1, "x.value -> b.in", "the caller sets `x` at its own pace"),
        ("a cycle", |s, r| {
            let (a, b) = (s.node("add").named("a"), b(s));
            b.read("in", a.out("out")).asynchronous();
            a.read("in", b.out("out")).asynchronous();
            r.read("in", a.out("out")).asynchronous();
        }, 2, "a.out -> b.in", "on a cycle"),
        ("several may wait", |s, r| {
            let (a, b) = (a(s), b(s));
            b.read("in", a.out("out")).asynchronous().knob("waiting", 3);
            r.read("in", b.out("out")).asynchronous();
        }, 2, "a.out -> b.in", "3 of the values of `a` may wait"),
        ("any number may wait", |s, r| {
            let (a, b) = (a(s), b(s));
            b.read("in", a.out("out")).asynchronous().knob("waiting", f64::INFINITY);
            r.read("in", b.out("out")).asynchronous();
        }, 2, "a.out -> b.in", "any number of the values of `a` may wait"),
        ("two writers", |s, r| {
            let (a, d) = (a(s), s.node("count").named("d"));
            let b = s.node("add_two").named("b");
            b.read("in", a.out("out")).asynchronous();
            b.read("too", d.out("out")).asynchronous();
            r.read("in", b.out("out")).asynchronous();
        }, 3, "a.out -> b.in", "also reads `d`, made at another pace"),
        ("two readers", |s, r| {
            let (a, b, e) = (a(s), b(s), s.node("add").named("e"));
            s.output(e.out("out")).named("e");
            b.read("in", a.out("out")).asynchronous();
            e.read("in", a.out("out")).asynchronous();
            r.read("in", b.out("out")).asynchronous();
        // `e` makes an output in no group with `r`'s: a producer of its own.
        }, 3, "a.out -> b.in", "also read by `e`, at another pace"),
        ("an input of the reader", |s, r| {
            let (x, a, b) = (x(s), a(s), s.node("add_two").named("b"));
            b.read("in", a.out("out")).asynchronous();
            b.read("too", x);
            r.read("in", b.out("out")).asynchronous();
        }, 2, "a.out -> b.in", "reads `x`, which the caller sets"),
        ("the previous value", |s, r| {
            let (a, b) = (a(s), s.node("add_two").named("b"));
            b.read("in", a.out("out")).asynchronous();
            b.read("too", b.out("out")).late();
            r.read("in", b.out("out")).asynchronous();
        }, 2, "a.out -> b.in", "keeps the value of `b` from run to run"),
        ("no purity stated", |s, r| {
            let (a, b) = (a(s), s.node("add_keeping").named("b"));
            through(b, a.out("out"), r);
        }, 2, "a.out -> b.in", "`b.run` states no purity"),
    ];
    for (what, added, tasks, edge, why) in cases {
        // The caller's node `r`, shown, and what the case adds.
        let structure = built(|s| {
            let r = part(s, "r", "add", 3);
            s.output(r.out("out")).named("r");
            added(s, r);
        });
        let (mut p, _) = compiled(&structure, Options::default());
        let shown = report(&p, edge);
        assert!(matches!(&shown.lockstep, Some(Err(said)) if said.contains(why)), "{what}: {shown}");
        assert!(shown.to_string().contains(why), "{what}: {shown}");
        assert_eq!(p.tasks(), tasks, "{what}");
        for _ in 0..3 {
            p.next_values().unwrap_or_else(|f| panic!("{what}: {f}"));
        }
    }
    // The value of the run before is no asynchronous edge: nothing is said of it.
    let structure = built(|s| {
        let (a, r) = (s.node("count").named("a"), part(s, "r", "add", 3));
        r.read("in", a.out("out")).late();
        s.output(r.out("out")).named("r");
    });
    let (p, _) = compiled(&structure, Options::default());
    assert_eq!((report(&p, "a.out -> r.in").lockstep, p.tasks()), (None, 0));
}

#[test]
fn an_edge_inside_a_chain_is_observed() {
    // From the start.
    let mut observed = chain(None);
    observed.edges[0].observe = Some("seen".into());
    let (mut p, _) = compiled(&observed, Options { deterministic: true, ..Options::default() });
    assert_eq!(p.tasks(), 1);
    assert_eq!(came(&mut p, "seen", 5), (1..=5).map(|n| vec![n]).collect::<Vec<_>>());
    assert!(report(&p, "a.out -> b.in").to_string().ends_with("observed as `seen`"));
    // While it runs: the chain goes on where it was.
    for deterministic in [false, true] {
        let (mut p, _) = compiled(&chain(None), Options { deterministic, ..Options::default() });
        let mut got = came(&mut p, "r", 5);
        p.observe(1, Some("seen")).unwrap();
        assert_eq!(p.tasks(), 1);
        let seen = came(&mut p, "seen", 1)[0][0];
        assert!(seen % 10 == 1 && seen > 51, "b's value of a's {seen}");
        p.observe(1, None).unwrap();
        let from = came(&mut p, "r", 5);
        assert!(from[0][0] > got[4][0], "{got:?} then {from:?}");
        got = from;
        assert!(got.windows(2).all(|w| w[1][0] == w[0][0] + 1000), "a value was lost: {got:?}");
    }
}
