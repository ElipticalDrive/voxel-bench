//! The scheduler: the parts a structure falls into at its asynchronous edges run when what they
//! need is there, on the cores there are. Producers in chains, more of them than the machine has
//! cores, run on no more threads than cores, and none on the caller's; every value arrives once,
//! oldest first. A part that needs a value (made only of a gate) does not run while the producer
//! it reads is held, however often the caller asks, and runs once a value. With the option
//! `deterministic` every part runs on the caller's thread and two programs of a structure (two
//! producers feeding one reader, one of them fed by a third) run their parts in the same order
//! and give the same values; nothing runs between two asks. Two producers reading each other
//! asynchronously go on, neither waiting for the other, in both schedules. A producer that
//! crashes fails the program naming its node, deterministic at the same ask each time. Dropping
//! a program whose producers never have to wait ends the run under way and starts no other.
use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

use mr_core::{Access, Component, Domain, DynNode, Failure, FnDecl, Io, KnobDecl, Library, Options, Out, Port, Program, Read, Stored, Write};
use mr_core::structure::{Gate, Structure};
use mr_testing::built;

/// What the planted nodes of a program did, and what holds them.
struct Seen {
    /// Per run of a planted node, in the order they began: its knob `id`, what it gave.
    runs: Mutex<Vec<(u32, u32)>>,
    /// The threads they ran on.
    threads: Mutex<HashSet<ThreadId>>,
    /// The runs of a node with the knob `held` beyond this many are held until it is raised.
    let_: AtomicU64,
    /// The planted runs under way.
    under_way: AtomicUsize,
}

impl Seen {
    fn new(let_: u64) -> Arc<Seen> {
        Arc::new(Seen { runs: Mutex::default(), threads: Mutex::default(), let_: AtomicU64::new(let_), under_way: AtomicUsize::new(0) })
    }

    fn runs(&self) -> Vec<(u32, u32)> {
        self.runs.lock().unwrap().clone()
    }

    fn runs_of(&self, id: u32) -> usize {
        self.runs().iter().filter(|r| r.0 == id).count()
    }
}

fn numbers(name: &'static str) -> Port {
    let words = |v: &mr_core::Value| v.downcast_ref::<Vec<u32>>().expect("numbers").clone();
    Port::of::<Vec<u32>>(name).stored(Stored::new(1, words, |w, _, _| Box::new(w.to_vec())))
}

/// A planted node: counts its runs and gives its count (below 1000) and, 1000 times, the count of
/// what it reads (of two, the first's ten times and the second's; 0 where nothing came).
struct Step {
    seen: Arc<Seen>,
    inputs: usize,
    id: u32,
    held: bool,
    crash_at: u32,
    runs: u32,
}

impl DynNode for Step {
    fn call(&mut self, _: usize, io: &mut Io) {
        self.runs += 1;
        self.seen.under_way.fetch_add(1, Ordering::SeqCst);
        let start = Instant::now();
        while self.held && self.seen.let_.load(Ordering::SeqCst) < u64::from(self.runs) {
            assert!(start.elapsed() < Duration::from_secs(30), "nothing let the run go on");
            std::thread::sleep(Duration::from_millis(1));
        }
        let read = (0..self.inputs).map(|i| io.input::<Vec<u32>>(i).first().copied().unwrap_or(0) % 1000);
        let gives = read.fold(0, |sum, v| sum * 10 + v) * 1000 + self.runs % 1000;
        self.seen.runs.lock().unwrap().push((self.id, gives));
        self.seen.threads.lock().unwrap().insert(std::thread::current().id());
        self.seen.under_way.fetch_sub(1, Ordering::SeqCst);
        assert!(self.runs != self.crash_at, "planted crash");
        io.put(0, vec![gives]);
    }
}

/// A planted node taking `inputs`, each asynchronously or not.
fn step(seen: &Arc<Seen>, inputs: &'static [&'static str]) -> mr_core::MakeComponent {
    let seen = seen.clone();
    let native: Vec<&'static str> = mr_parts::library().apis().iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect();
    let knob = |name| KnobDecl { name, ..Default::default() };
    mr_core::component_maker(move || {
        let seen = seen.clone();
        Component {
            inputs: inputs.iter().map(|&n| numbers(n).asynchronous()).collect(),
            outputs: vec![numbers("out")],
            knobs: vec![knob("id"), knob("held"), knob("crash_at")],
            functions: vec![FnDecl {
                reads: (0..inputs.len()).map(|input| Read::Input { input, how: Access::AtAny }).collect(),
                writes: vec![Write::Output { port: 0, how: Out::One }],
                apis: native.clone(),
                pure: false,
                ..FnDecl::new("run", Domain::Once)
            }],
            ..Component::new(
                "A planted node.",
                mr_core::node_maker(move |k| {
                    Box::new(Step { seen: seen.clone(), inputs: inputs.len(), id: k.get("id") as u32, held: k.get("held") != 0.0, crash_at: k.get("crash_at") as u32, runs: 0 })
                }),
            )
        }
    })
}

fn planted(seen: &Arc<Seen>, program: impl FnOnce(&Structure), deterministic: bool) -> Program {
    let mut lib: Library = mr_parts::library();
    lib.components_mut().extend([("source", step(seen, &[])), ("one", step(seen, &["in"])), ("two", step(seen, &["a", "b"]))]);
    let options = Options { deterministic, ..Options::default() };
    // Its outputs arrive together: their readers are the caller's part.
    let mut g = built(program);
    mr_testing::together(&mut g, &mut lib);
    Program::compile_with(&g, &lib, options).unwrap_or_else(|e| panic!("{e:?}"))
}

/// The value of each output, by its first number (0: none came).
fn values(p: &mut Program) -> Result<Vec<u32>, Failure> {
    Ok(p.next_stored()?.iter().map(|o| o.1.first().copied().unwrap_or(0)).collect())
}

/// Asks `p` for values until `is` (60 s bound a hang).
fn until(p: &mut Program, what: &str, is: impl Fn() -> bool) {
    let start = Instant::now();
    while !is() {
        assert!(start.elapsed() < Duration::from_secs(60), "{what}");
        values(p).unwrap_or_else(|f| panic!("{f}"));
    }
}

/// `n` chains of three producers, each read by a node of the caller's part.
fn chains(n: usize) -> impl FnOnce(&Structure) {
    move |s: &Structure| {
        for k in 0..n {
            let part = |component: &str, letter: &str, at: usize| {
                s.node(component).named(&format!("{letter}{k}")).knob("id", f64::from((4 * k + at) as u32))
            };
            let (a, b) = (part("source", "a", 0), part("one", "b", 1));
            let (c, r) = (part("one", "c", 2), part("one", "r", 3));
            b.read("in", a.out("out")).asynchronous();
            c.read("in", b.out("out")).asynchronous();
            r.read("in", c.out("out")).asynchronous();
            s.output(r.out("out")).named(&format!("r{k}"));
        }
    }
}

#[test]
fn chains_of_three_producers_run_without_a_thread_each() {
    let cores = mr_core::cores::Pool::machine().size();
    // More producers than cores.
    let n = cores / 3 + 1;
    let seen = Seen::new(0);
    let mut p = planted(&seen, chains(n), false);
    until(&mut p, "a chain stopped", || (0..n).all(|k| seen.runs_of(4 * k as u32 + 2) >= 5));
    drop(p);
    let threads = seen.threads.lock().unwrap().clone();
    let me = std::thread::current().id();
    assert!(threads.contains(&me), "the caller's part runs where the caller asks");
    assert!(threads.len() - 1 <= cores, "{} producers on {} threads, {cores} cores", 3 * n, threads.len() - 1);
    println!("{} producers on {} threads, {cores} cores", 3 * n, threads.len() - 1);
    // Deterministic, on none but the caller's.
    let seen = Seen::new(0);
    let mut p = planted(&seen, chains(1), true);
    (0..10).for_each(|_| drop(values(&mut p).unwrap()));
    assert!(seen.runs_of(2) >= 5);
    assert_eq!(*seen.threads.lock().unwrap(), HashSet::from([me]));
}

#[test]
fn a_part_runs_only_once_its_inputs_are_there() {
    for deterministic in [false, true] {
        // The gate is a part of its own, which needs the source's value.
        let seen = Seen::new(if deterministic { u64::MAX } else { 0 });
        let mut p = planted(&seen, |s: &Structure| {
            let s_2 = s.node("source").named("s").knob("id", 0).knob("held", 1);
            let r = s.node("one").named("r").knob("id", 1);
            r.read("in", s_2.out("out")).asynchronous().gate(Gate::default().knob("latency", 0));
            s.output(r.out("out")).named("r");
        }, deterministic);
        let traffic = p.traffic();
        if !deterministic {
            until(&mut p, "the source never ran", || seen.under_way.load(Ordering::SeqCst) == 1);
            for _ in 0..50 {
                assert_eq!(values(&mut p).unwrap()[0] / 1000, 0, "a value came from a run under way");
            }
            assert_eq!(traffic.taken(), 0, "the gate ran with nothing to carry");
            seen.let_.store(u64::MAX, Ordering::SeqCst);
        }
        let (mut got, mut crossed) = (vec![], HashSet::new());
        let start = Instant::now();
        while got.len() < 5 {
            assert!(start.elapsed() < Duration::from_secs(60), "no value came: {got:?}");
            let before = traffic.taken();
            got.extend(Some(values(&mut p).unwrap()[0] / 1000).filter(|&v| v > 0));
            crossed.insert(traffic.taken() - before);
        }
        assert_eq!(got, [1, 2, 3, 4, 5], "each value once, in order");
        // An ask in which the gate had no value sent nothing, any other one value whole.
        crossed.remove(&0);
        assert!(!deterministic || crossed.len() == 1, "{crossed:?} bytes crossed an ask");
    }
}

fn two_into_one(s: &Structure) {
    let c = s.node("source").named("c").knob("id", 0);
    let a = s.node("one").named("a").knob("id", 1);
    let b = s.node("source").named("b").knob("id", 2);
    let r = s.node("two").named("r").knob("id", 3);
    a.read("in", c.out("out")).asynchronous();
    r.read("a", a.out("out")).asynchronous();
    r.read("b", b.out("out")).asynchronous().knob("waiting", 2);
    s.output(r.out("out")).named("r");
}

#[test]
fn a_deterministic_schedule_gives_the_same_order_twice() {
    let run = || {
        let seen = Seen::new(0);
        let mut p = planted(&seen, two_into_one, true);
        let gave: Vec<Vec<u32>> = (0..20)
            .map(|_| {
                let gave = values(&mut p).unwrap();
                let runs = seen.runs().len();
                assert!(p.settled());
                std::thread::yield_now();
                assert_eq!(seen.runs().len(), runs, "a part ran between two asks");
                gave
            })
            .collect();
        (gave, seen.runs())
    };
    let (gave, order) = run();
    assert!((0..4).all(|id| order.iter().filter(|r| r.0 == id).count() >= 10), "a part hardly ran: {order:?}");
    for _ in 0..5 {
        assert_eq!(run(), (gave.clone(), order.clone()));
    }
}

#[test]
fn a_cycle_of_asynchronous_edges_does_not_wait_on_itself() {
    for deterministic in [false, true] {
        let seen = Seen::new(0);
        let text = |s: &Structure| {
            let a = s.node("one").named("a").knob("id", 0);
            let b = s.node("one").named("b").knob("id", 1);
            let r = s.node("one").named("r").knob("id", 2);
            b.read("in", a.out("out")).asynchronous();
            a.read("in", b.out("out")).asynchronous();
            r.read("in", a.out("out")).asynchronous();
            s.output(r.out("out")).named("r");
        };
        let mut p = planted(&seen, text, deterministic);
        until(&mut p, "the cycle stopped", || seen.runs_of(0) >= 10 && seen.runs_of(1) >= 10);
        for id in [0, 1] {
            // What each took of the other's runs: nothing first, then each once, in order.
            let took: Vec<u32> = seen.runs().iter().filter(|r| r.0 == id).map(|r| r.1 / 1000).collect();
            assert_eq!(took[0], 0, "{took:?}");
            let came: Vec<u32> = took.iter().copied().filter(|&v| v > 0).collect();
            assert!(came.iter().copied().eq(1..=came.len() as u32) && came.len() >= 5, "{took:?}");
        }
    }
}

#[test]
fn a_failing_producer_fails_the_program() {
    let text = |s: &Structure| {
        let s_2 = s.node("source").named("s").knob("id", 0).knob("crash_at", 3);
        let b = s.node("one").named("b").knob("id", 1);
        let r = s.node("one").named("r").knob("id", 2);
        b.read("in", s_2.out("out")).asynchronous();
        r.read("in", b.out("out")).asynchronous();
        s.output(r.out("out")).named("r");
    };
    let fails = |deterministic: bool| {
        let mut p = planted(&Seen::new(0), text, deterministic);
        let start = Instant::now();
        let mut asked = 0;
        let failure = loop {
            asked += 1;
            match values(&mut p) {
                Ok(_) => assert!(start.elapsed() < Duration::from_secs(60), "the crash was not shown"),
                Err(f) => break f,
            }
        };
        assert!(failure.at.starts_with("s.") && failure.reason.contains("planted crash"), "{failure}");
        assert_eq!(values(&mut p).unwrap_err(), failure);
        asked
    };
    fails(false);
    assert_eq!(fails(true), fails(true), "deterministic, at the same ask");
}

#[test]
fn dropping_the_program_stops_every_task() {
    let seen = Seen::new(0);
    // Any number may wait: the producers never have to.
    let text = |s: &Structure| {
        let a = s.node("source").named("a").knob("id", 0);
        let b = s.node("one").named("b").knob("id", 1);
        let r = s.node("one").named("r").knob("id", 2);
        b.read("in", a.out("out")).asynchronous().knob("waiting", f64::INFINITY);
        r.read("in", b.out("out")).asynchronous().knob("waiting", f64::INFINITY);
        s.output(r.out("out")).named("r");
    };
    let mut p = planted(&seen, text, false);
    values(&mut p).unwrap();
    let start = Instant::now();
    while seen.runs_of(0) < 100 || seen.runs_of(1) < 100 {
        assert!(start.elapsed() < Duration::from_secs(60), "a producer waited");
        std::thread::yield_now();
    }
    drop(p);
    let runs = seen.runs().len();
    assert_eq!(seen.under_way.load(Ordering::SeqCst), 0, "a run outlived the program");
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(seen.runs().len(), runs, "a part ran after its program was dropped");
}
