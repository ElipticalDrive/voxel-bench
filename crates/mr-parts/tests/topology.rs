//! The topology: a program's units, each some cores of the CPU, all of it, or a device's domain of
//! control, and its nodes run on the unit it places them on. Producers on a unit of one core and
//! on one of two run there, the scheduler's counts naming them, no more of a unit's running at
//! once than it has cores (counted by the scheduler and by the nodes themselves); one placed
//! nowhere runs on the default unit, stated or not. A producer whose nodes are on two units has
//! each run on its own; two producers in lockstep but for their units stay apart, unless the
//! option `merge` merges parts on units of one machine too: a chain over two units gives the same
//! values with no part merged, those on one unit, and all of them, each node on its unit. The
//! deterministic schedule gives the values the free one gives. A structure of the caller's part
//! with its nodes on two units, and one driving a GPU from a unit of one core, give the values they
//! give on one. What no topology is, is refused, saying why; and a program is written with all
//! of it. Units together owning more cores than the machine has are said so by the status.
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mr_core::structure::{Structure, Unit};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, BuiltStructure, Io, KnobDecl, Library, Merge, Options, Out, Port, Program, RanOn, Read, Stored, Write};
use mr_testing::{built, frame_stored, structure, unopened};

/// The device slot the system itself runs on.
const HOST: &str = "cpu";

/// What the planted nodes of a program did.
#[derive(Default)]
struct Seen {
    /// Per run of a planted node: its knob `id`, what it gave.
    runs: Mutex<Vec<(u32, u32)>>,
    /// Per knob `unit`, the runs under way and the most there were.
    now: [AtomicUsize; 4],
    most: [AtomicUsize; 4],
}

impl Seen {
    /// What node `id` gave, but for what it gave of nothing, in order.
    fn gave(&self, id: u32) -> Vec<u32> {
        self.runs.lock().unwrap().iter().filter(|r| r.0 == id && r.1 > 0).map(|r| r.1).collect()
    }

    fn most(&self, unit: usize) -> usize {
        self.most[unit].load(Ordering::SeqCst)
    }
}

fn numbers(name: &'static str) -> Port {
    let words = |v: &mr_core::Value| v.downcast_ref::<Vec<u32>>().expect("numbers").clone();
    Port::of::<Vec<u32>>(name).stored(Stored::new(1, words, |w, _, _| Box::new(w.to_vec())))
}

/// Gives which of its runs this is, or, reading, ten times what it reads and 1 (0 of nothing).
struct Step {
    seen: Arc<Seen>,
    reads: bool,
    id: u32,
    unit: usize,
    runs: u32,
}

impl DynNode for Step {
    fn call(&mut self, _: usize, io: &mut Io) {
        let seen = &self.seen;
        let now = seen.now[self.unit].fetch_add(1, Ordering::SeqCst) + 1;
        seen.most[self.unit].fetch_max(now, Ordering::SeqCst);
        self.runs += 1;
        std::thread::sleep(Duration::from_micros(200));
        let gives = match self.reads {
            true => io.input::<Vec<u32>>(0).first().map_or(0, |v| if *v == 0 { 0 } else { v * 10 + 1 }),
            false => self.runs,
        };
        seen.runs.lock().unwrap().push((self.id, gives));
        seen.now[self.unit].fetch_sub(1, Ordering::SeqCst);
        io.put(0, vec![gives]);
    }
}

fn library(seen: &Arc<Seen>) -> Library {
    let mut lib = mr_parts::library();
    let native: Vec<&'static str> = lib.apis().iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect();
    let step = |reads: bool| {
        let (seen, native) = (seen.clone(), native.clone());
        mr_core::component_maker(move || {
            let seen = seen.clone();
            let knob = |name| KnobDecl { name, ..Default::default() };
            Component {
                inputs: if reads { vec![numbers("in").asynchronous()] } else { vec![] },
                outputs: vec![numbers("out")],
                knobs: vec![knob("id"), knob("unit")],
                functions: vec![FnDecl {
                    reads: if reads { vec![Read::Input { input: 0, how: Access::AtAny }] } else { vec![] },
                    writes: vec![Write::Output { port: 0, how: Out::One }],
                    apis: native.clone(),
                    pure: reads,
                    ..FnDecl::new("run", Domain::Once)
                }],
                ..Component::new(
                    "A planted node.",
                    mr_core::node_maker(move |k| Box::new(Step { seen: seen.clone(), reads, id: k.get("id") as u32, unit: k.get("unit") as usize, runs: 0 })),
                )
            }
        })
    };
    lib.components_mut().extend([("source", step(false)), ("one", step(true))]);
    lib
}

fn planted(g: &BuiltStructure, deterministic: bool) -> (Program, Arc<Seen>) {
    let seen = Arc::new(Seen::default());
    let options = Options { deterministic, ..Options::default() };
    (Program::compile_with(g, &library(&seen), options).unwrap_or_else(|e| panic!("{e:?}")), seen)
}

/// Asks `p` for values until `is` (60 s bound a hang).
fn until(p: &mut Program, is: impl Fn(&Program) -> bool) {
    let start = Instant::now();
    while !is(p) {
        assert!(start.elapsed() < Duration::from_secs(60), "a producer stopped: {:?}", p.ran_on());
        p.next_stored().unwrap_or_else(|f| panic!("{f}"));
    }
}

/// `n` producers named `LETTER0`.., their nodes on `unit` (its number `at`, their ids from
/// `100 at`), each read by a node `rLETTER0`.. placed nowhere, which shows what the last gave:
/// an output in no group, so made apart, by a producer of the default unit.
fn producers<'s>(s: &'s Structure, unit: Option<Unit<'s>>, letter: &str, at: usize, n: usize) {
    for k in 0..n {
        let named = |component: &str, name: String| s.node(component).named(&name);
        let made = named("source", format!("{letter}{k}")).knob("id", (100 * at + k) as i32).knob("unit", at as i32);
        let made = if let Some(unit) = unit { made.within(unit) } else { made };
        let reader = named("one", format!("r{letter}{k}")).knob("id", 1000).knob("unit", 3);
        reader.read("in", made.out("out")).asynchronous();
        s.output(reader.out("out")).named(&format!("{letter}{k}"));
    }
}

/// What ran on the cores of unit `unit`.
fn on<'a>(ran: &'a [RanOn], unit: &str) -> &'a RanOn {
    ran.iter().find(|r| r.units.iter().any(|u| u == unit)).unwrap_or_else(|| panic!("no {unit} in {ran:?}"))
}

fn names(ran: &RanOn) -> Vec<&str> {
    ran.calls.iter().map(|c| c.0.as_str()).collect()
}

/// Four producers on a unit of one core, four on one of two, two placed nowhere (or on `stated`,
/// the default unit, of one core).
fn units(s: &Structure, stated: bool) {
    producers(s, Some(s.unit(&[HOST]).cores(1).named("one")), "a", 0, 4);
    producers(s, Some(s.unit(&[HOST]).cores(2).named("two")), "b", 1, 4);
    producers(s, None, "c", 2, 2);
    if stated {
        s.default_unit(s.unit(&[HOST]).cores(1).named("rest"));
    }
}

#[test]
fn each_unit_runs_what_is_placed_on_it_on_its_cores() {
    for stated in [false, true] {
        let g = built(|s| units(s, stated));
        let (mut p, seen) = planted(&g, false);
        // Ten producers and their ten readers: these run at their own pace, so each is waited for.
        until(&mut p, |p| {
            let calls: Vec<u64> = p.ran_on().iter().flat_map(|r| r.calls.iter().map(|c| c.1)).collect();
            calls.len() == 20 && calls.iter().all(|&n| n >= 20)
        });
        let ran = p.ran_on();
        let (one, two) = (on(&ran, "one"), on(&ran, "two"));
        assert_eq!((one.cores, names(one)), (1, vec!["a0", "a1", "a2", "a3"]));
        assert_eq!((two.cores, names(two)), (2, vec!["b0", "b1", "b2", "b3"]));
        let rest = on(&ran, if stated { "rest" } else { "the default unit" });
        let readers = ["ra0", "ra1", "ra2", "ra3", "rb0", "rb1", "rb2", "rb3", "rc0", "rc1"];
        let nowhere: Vec<&str> = ["c0", "c1"].into_iter().chain(readers).collect();
        assert_eq!(names(rest), nowhere, "placed nowhere, on the default unit");
        assert_eq!(ran.len(), 3, "{ran:?}");
        for (k, r) in [(0, one), (1, two), (2, rest)] {
            assert!(r.at_once >= 1 && r.at_once <= r.cores, "{r:?}");
            assert!(seen.most(k) <= r.cores, "{} at once: {r:?}", seen.most(k));
            assert!(r.calls.iter().all(|c| c.1 >= 20), "{r:?}");
        }
        assert_eq!(two.at_once, 2, "four producers never kept two cores busy");
    }
}

/// A chain of three in the producer: its first and last node on unit `one`, the second on `two`;
/// then, read asynchronously, one on `two`, in lockstep with it but for its unit.
fn across(s: &Structure) {
    let (one, two) = (s.unit(&[HOST]).cores(1).named("one"), s.unit(&[HOST]).cores(1).named("two"));
    let node = |component: &str, name: &str, id: i32, unit: i32| s.node(component).named(name).knob("id", id).knob("unit", unit);
    let a = node("source", "a", 0, 0).within(one);
    let b = node("one", "b", 1, 1).within(two);
    let c = node("one", "c", 2, 0).within(one);
    let d = node("one", "d", 3, 1).within(two);
    let r = node("one", "r", 4, 3);
    b.read("in", a.out("out"));
    c.read("in", b.out("out"));
    d.read("in", c.out("out")).asynchronous();
    r.read("in", d.out("out")).asynchronous();
    s.output(r.out("out")).named("r");
}

#[test]
fn a_part_across_units_runs_each_node_on_its_own() {
    let mut gave: Vec<Vec<Vec<u32>>> = vec![];
    for deterministic in [false, true] {
        let (mut p, seen) = planted(&built(across), deterministic);
        until(&mut p, |_| seen.gave(4).len() >= 20);
        assert_eq!(p.tasks(), 2);
        let apart = p.edges().iter().find(|e| e.edge == "c.out -> d.in").unwrap().lockstep.clone();
        assert_eq!(apart, Some(Err("its two parts run on the cores of two units".into())));
        let ran = p.ran_on();
        assert_eq!(names(on(&ran, "one")), ["a", "c"]);
        assert_eq!(names(on(&ran, "two")), ["b", "d"]);
        for (k, unit) in ["one", "two"].into_iter().enumerate() {
            // Deterministic, on the caller's thread: no core is taken.
            assert_eq!((on(&ran, unit).at_once, seen.most(k)), (usize::from(!deterministic), 1), "{ran:?}");
        }
        gave.push((0..5).map(|id| seen.gave(id)[..20].to_vec()).collect());
    }
    // Every value once, in order, matched by the run of `a` it was made from.
    assert_eq!(gave[0], gave[1]);
    assert_eq!(gave[0][4], (1..=20).map(|k| k * 10_000 + 1_111).collect::<Vec<u32>>());
}

/// A chain read asynchronously all along: `a` and `b` on unit `one`, `c` on unit `two`, `r`
/// of the caller's part.
fn chain_over_two_units(s: &Structure) {
    let (one, two) = (s.unit(&[HOST]).cores(1).named("one"), s.unit(&[HOST]).cores(1).named("two"));
    let node = |component: &str, name: &str, id: i32, unit: i32| s.node(component).named(name).knob("id", id).knob("unit", unit);
    let a = node("source", "a", 0, 0).within(one);
    let b = node("one", "b", 1, 0).within(one);
    let c = node("one", "c", 2, 1).within(two);
    let r = node("one", "r", 4, 3);
    b.read("in", a.out("out")).asynchronous();
    c.read("in", b.out("out")).asynchronous();
    r.read("in", c.out("out")).asynchronous();
    s.output(r.out("out")).named("r");
}

#[test]
fn merging_parts_across_units_is_an_option_giving_the_same_values_at_each_setting() {
    let g = built(chain_over_two_units);
    let off = "they are in lockstep, but the option `merge` is off";
    let units = "its two parts run on the cores of two units";
    let mut gave: Vec<Vec<Vec<u32>>> = vec![];
    for (merge, tasks, a_b, b_c) in [(Merge::Off, 3, Some(off), Some(units)), (Merge::Unit, 2, None, Some(units)), (Merge::Machine, 1, None, None)] {
        let seen = Arc::new(Seen::default());
        let options = Options { merge, ..Options::default() };
        let mut p = Program::compile_with(&g, &library(&seen), options).unwrap_or_else(|e| panic!("{e:?}"));
        until(&mut p, |_| seen.gave(4).len() >= 20);
        assert_eq!(p.tasks(), tasks, "{merge:?}");
        for (edge, why) in [("a.out -> b.in", a_b), ("b.out -> c.in", b_c)] {
            let shown = p.edges().iter().find(|e| e.edge == edge).unwrap().lockstep.clone();
            match why {
                Some(why) => assert_eq!(shown, Some(Err(why.into())), "{merge:?} {edge}"),
                None => assert!(matches!(shown, Some(Ok(_))), "{merge:?} {edge}: {shown:?}"),
            }
        }
        // Merged or not, each node runs on the cores of its own unit.
        let ran = p.ran_on();
        assert_eq!((names(on(&ran, "one")), names(on(&ran, "two"))), (vec!["a", "b"], vec!["c"]), "{merge:?}");
        gave.push([0, 1, 2, 4].into_iter().map(|id| seen.gave(id)[..20].to_vec()).collect());
    }
    // Every value once, in order, matched by the run of `a` it was made from.
    assert!(gave.iter().all(|g| *g == gave[0]), "{gave:?}");
    assert_eq!(gave[0][3], (1..=20).map(|k| k * 1_000 + 111).collect::<Vec<u32>>());
}

#[test]
fn the_deterministic_schedule_gives_the_values_the_free_one_gives() {
    let g = built(|s| units(s, true));
    let gave = |deterministic: bool| -> HashMap<u32, Vec<u32>> {
        let (mut p, seen) = planted(&g, deterministic);
        let ids: Vec<u32> = (0..4).chain(100..104).chain(200..202).collect();
        until(&mut p, |_| ids.iter().all(|&id| seen.gave(id).len() >= 10));
        assert_eq!(names(on(&p.ran_on(), "two")), ["b0", "b1", "b2", "b3"]);
        ids.iter().map(|&id| (id, seen.gave(id)[..10].to_vec())).collect()
    };
    assert_eq!(gave(true), gave(false));
}

/// The outputs of three runs of `g`, a shipped program changed, and what ran where; none where a
/// device it needs cannot be opened.
fn shown(g: &BuiltStructure) -> Option<(Vec<Vec<u32>>, Vec<RanOn>)> {
    let program = match Program::compile(g, &mr_parts::library()) {
        Ok(p) => p,
        Err(e) => {
            assert!(unopened(&e) || e.iter().all(|e| e.reason.starts_with("no device `gpu` in this run (there are: ")), "{e:?}");
            eprintln!("SKIPPED: {e:?}");
            return None;
        }
    };
    let mut p = mr_testing::fed(program);
    let words = (0..3).flat_map(|_| frame_stored(&mut p, [48, 32]).unwrap_or_else(|f| panic!("{f}"))).map(|o| o.1.to_vec()).collect();
    Some((words, p.ran_on()))
}

#[test]
fn the_callers_part_on_two_units_gives_what_it_gives_on_one() {
    let whole = structure("spine");
    let mut split = whole.clone();
    let pair = built(|s| {
        s.unit(&[HOST]).cores(1).named("one");
        s.unit(&[HOST]).cores(2).named("two");
    });
    split.topology = pair.topology;
    for (k, n) in split.nodes.iter_mut().enumerate() {
        n.unit = Some(["one", "two"][k % 2].into());
    }
    let (on_one, ran) = shown(&whole).expect("on the CPU");
    assert!(ran.iter().all(|r| r.calls.is_empty()), "the caller's part ran elsewhere: {ran:?}");
    let (on_two, ran) = shown(&split).expect("on the CPU");
    assert!(on_one == on_two, "other values on two units");
    for unit in ["one", "two"] {
        assert!(!on(&ran, unit).calls.is_empty(), "{ran:?}");
        assert_eq!(on(&ran, unit).at_once, 1, "one run, one core at a time: {ran:?}");
    }
}

#[test]
fn a_gpu_is_a_unit_driven_from_the_cores_of_another() {
    let g = structure("spine walk.place=gpu prim.place=gpu shade.place=gpu");
    let placed: Vec<String> = g.nodes.iter().filter(|n| n.unit.as_deref() == Some("gpu")).map(|n| n.id.clone()).collect();
    assert!(!placed.is_empty());
    let mut driven = g.clone();
    let units = built(|s| {
        let drives = s.unit(&[HOST]).cores(1).named("drives");
        s.unit(&["gpu"]).named("gpu").driven_by(drives);
    });
    driven.topology = units.topology;
    let Some((by_default, _)) = shown(&g) else { return };
    let (by_one, ran) = shown(&driven).expect("the device is there");
    assert!(by_default == by_one, "other values driven from another unit");
    let drives = on(&ran, "gpu");
    assert_eq!((&drives.units[..], drives.cores, drives.at_once), (&["drives".to_string(), "gpu".to_string()][..], 1, 1));
    assert!(names(drives).iter().all(|n| placed.iter().any(|p| p == n)) && !drives.calls.is_empty(), "{ran:?}");
}

/// What states a topology, and how its refusal begins.
type Case<'a> = (&'a dyn Fn(&Structure), String);

#[test]
fn what_is_no_topology_is_refused_saying_why() {
    let refused = |state: &dyn Fn(&Structure)| -> Vec<String> {
        let g = built(|s| {
            state(s);
            s.output(s.node("source").named("a").out("out")).named("a");
        });
        Program::refused(&g, &library(&Arc::default()), Options::default()).iter().map(|e| format!("{}: {}", e.at, e.reason)).collect()
    };
    assert_eq!(refused(&|s| { s.unit(&[HOST]).cores(1).named("u"); }), Vec::<String>::new());
    let machine = mr_core::cores::Pool::machine().size();
    let cases: [Case; 7] = [
        (&|s| { s.unit(&[HOST]).cores(0).named("u"); }, "u: a unit owns one core at least".into()),
        (&|s| { s.unit(&[HOST]).cores(1 << 20).named("u"); }, format!("u: it is given {} cores, and there are {machine}", 1 << 20)),
        (
            &|s| {
                let by = s.unit(&[HOST]).named("by");
                s.unit(&[HOST]).named("u").driven_by(by);
            },
            "u: it runs on cores of its own, so unit `by` cannot drive it".into(),
        ),
        (&|s| { s.unit(&["nowhere"]).named("u"); }, "u: no device `nowhere` in this run (there are: ".into()),
        (
            &|s| { s.unit(&["nowhere"]).cores(2).named("u"); },
            "u: it is given cores, and lives on no device the system runs on (it lives on nowhere)".into(),
        ),
        (
            &|s| {
                let here = s.unit(&[HOST]).cores(1).named("here");
                let there = s.unit(&[HOST]).named("there").on_machine("far");
                s.work_group(&[here, there]).named("u");
            },
            "u: a work group's units are on one machine: `here` is on this machine, and `there` on machine `far`".into(),
        ),
        // What is placed there, in a program of its own, is said nothing of.
        (&|s| producers(s, Some(s.unit(&["nowhere"]).named("u")), "p", 0, 1), "u: no device `nowhere` in this run (there are: ".into()),
    ];
    for (state, why) in cases {
        let said = refused(state);
        assert_eq!(said.iter().filter(|e| e.starts_with(&why)).count(), 1, "{why}: {said:?}");
        assert!(said.iter().all(|e| e.starts_with("u: ")), "{why}: {said:?}");
        // Beside a node no unit has to do with, bound to nothing: each says what it says alone.
        let mut beside = refused(&|s| {
            state(s);
            s.node("one").named("other");
        });
        assert_eq!(beside.pop().as_deref(), Some("other: needs input `in`, which is not connected"), "{why}");
        assert_eq!(beside, said);
    }
}

#[test]
fn a_program_is_written_with_its_topology() {
    let g = built(|s| {
        let rest = s.unit(&[HOST]).cores(2).named("rest");
        let far = s.unit(&["far"]).named("far").driven_by(rest);
        s.default_unit(rest);
        s.output(s.node("source").named("a").within(far).out("out")).named("a");
    });
    let program = mr_core::structure::written(&g, "", |_| None).unwrap();
    for statement in [
        "let rest = s.unit(&[\"cpu\"]).named(\"rest\").cores(2);",
        "let far = s.unit(&[\"far\"]).named(\"far\");",
        "far.driven_by(rest);",
        "s.default_unit(rest);",
        ".within(far)",
    ] {
        assert!(program.contains(statement), "{statement} in\n{program}");
    }
}

/// Units together owning more cores than the machine has run all the same, and the program's
/// status says so, naming the cores they own and those it has; within them, it says nothing.
#[test]
fn units_owning_more_cores_than_the_machine_has_are_said_so() {
    let machine = mr_core::cores::Pool::machine().size();
    let over = |cores: [usize; 2]| {
        let g = built(|s| {
            for (k, n) in cores.into_iter().enumerate() {
                let unit = s.unit(&[HOST]).cores(n).named(&format!("u{k}"));
                let node = s.node("source").named(&format!("a{k}")).knob("id", k as i32).knob("unit", k as i32).within(unit);
                s.output(node.out("out")).named(&format!("a{k}"));
            }
        });
        let (p, _) = planted(&g, true);
        assert_eq!(p.cores_over(), mr_core::Status::of(&p).cores_over);
        p.cores_over()
    };
    if machine >= 2 {
        assert_eq!(over([1, 1]), None);
    }
    assert_eq!(over([machine, 1]), Some((machine + 1, machine)));
    assert_eq!(over([machine, machine]), Some((2 * machine, machine)));
}
