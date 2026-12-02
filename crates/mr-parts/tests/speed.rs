//! The record of speed and its judgement (`mr_core::speed`), on a planted clock (no real
//! timing): a pipeline whose technique is replaced under its own name by a planted slowed one
//! is caught as slower than recorded, the message naming the graph, the measure, both values
//! and the noise; the unslowed one is the same; a difference inside the noise is not caught; a
//! slowed build is caught likewise; two runs further apart than one run's own spread but not
//! than the spread between runs are the same; fewer runs than the least are unsettled; an entry of an unknown measure survives a read and a
//! write; another machine's or circumstance's entries are not compared. Records are made in the
//! test, never written to disk. Names no component: the technique is found by its meaning to the checks (its type's metadata).
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};

use mr_core::compile::{BuildCost, BuildWhen};
use mr_core::requested::{Circumstance, Clock, Pacer};
use mr_core::speed::{self, Entry, Record, Under, Verdict, What};
use mr_core::{Component, DynNode, Graph, Io, Knobs, Library, Options, Program};
use mr_parts::Fed;

const GRAPH: &str = "spine.graph";
const GRAPHS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs");
/// The fewest runs a pool needs here.
const LEAST: usize = 3;

/// Tests share the planted clock and technique.
static SERIAL: Mutex<()> = Mutex::new(());

/// The planted clock, nanoseconds: advanced only by the planted technique's calls, the rest
/// of each frame and waits.
static NOW: AtomicU64 = AtomicU64::new(0);
/// What each call of the planted technique costs on the clock, nanoseconds.
static COST: AtomicU64 = AtomicU64::new(0);
/// The planted technique's calls so far.
static CALLS: AtomicU64 = AtomicU64::new(0);

type MakeNode = fn(&Knobs) -> Box<dyn DynNode>;

/// The technique planted: its name and its own `new`.
static PLANTED: Mutex<Option<(&'static str, MakeNode)>> = Mutex::new(None);

struct Planted;

impl Clock for Planted {
    fn now(&mut self) -> f64 {
        NOW.load(SeqCst) as f64 * 1e-9
    }
    fn wait_until(&mut self, t: f64) {
        NOW.fetch_max((t * 1e9).ceil() as u64, SeqCst);
    }
}

/// A node whose every call costs [`COST`] on the planted clock.
struct Ticking(Box<dyn DynNode>);

impl DynNode for Ticking {
    fn call(&mut self, function: usize, io: &mut Io) {
        NOW.fetch_add(COST.load(SeqCst), SeqCst);
        CALLS.fetch_add(1, SeqCst);
        self.0.call(function, io);
    }
    fn extents(&self) -> Vec<Option<[u32; 2]>> {
        self.0.extents()
    }
    fn words_version(&self) -> u64 {
        self.0.words_version()
    }
    fn words(&self) -> Vec<Vec<u32>> {
        self.0.words()
    }
    fn grow(&mut self, read: &mut dyn FnMut(usize) -> Vec<u32>) -> Option<Vec<Vec<u32>>> {
        self.0.grow(read)
    }
    fn grow_reads(&self) -> Vec<usize> {
        self.0.grow_reads()
    }
    fn refusal_reads(&self) -> Vec<usize> {
        self.0.refusal_reads()
    }
    fn refused(&self, read: &mut dyn FnMut(usize) -> Vec<u32>) -> Option<String> {
        self.0.refused(read)
    }
    fn takes_words(&self) -> bool {
        self.0.takes_words()
    }
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        self.0.take_words(words);
    }
}

fn text() -> String {
    std::fs::read_to_string(format!("{GRAPHS}/{GRAPH}")).unwrap()
}

/// The graph's first node of a technique with code in a native API for every function (its
/// calls go through the node object), and the library with it replaced under its own name by
/// one whose calls cost [`COST`] each.
fn planted() -> (&'static str, Library) {
    let lib = mr_parts::library();
    let graph = Graph::parse(&text()).unwrap();
    let name = graph
        .nodes
        .iter()
        .find_map(|n| {
            let (name, make) = lib.components.iter().find(|(c, _)| *c == n.component)?;
            let c = make();
            let native = |f: &mr_core::FnDecl| f.apis.iter().any(|a| lib.apis.iter().any(|(n, d)| n == a && d.facts.native));
            (mr_core::meta::meaning(&lib, &c) == Some(mr_core::Meaning::Compared) && c.functions.iter().all(native)).then_some(*name)
        })
        .expect("a technique in the graph");
    *PLANTED.lock().unwrap() = Some((name, lib.component(name).unwrap().new));
    let mut lib = mr_parts::library();
    for (n, make) in lib.components.iter_mut() {
        if *n == name {
            *make = || {
                let (name, _) = PLANTED.lock().unwrap().expect("planted");
                Component {
                    new: |k| {
                        let (_, new) = PLANTED.lock().unwrap().expect("planted");
                        Box::new(Ticking(new(k)))
                    },
                    ..mr_parts::library().component(name).unwrap()
                }
            };
        }
    }
    (name, lib)
}

/// How the rest of each frame's time on the clock goes: a base `offset` above 2 ms, and a
/// jitter of up to 9 `step`s (ns) in a sequence shifted by `phase`.
#[derive(Clone, Copy)]
struct Rest {
    phase: u64,
    offset: u64,
    step: u64,
}

/// The jitter of up to 90 µs, its sequence shifted by `phase`.
fn jitter(phase: u64) -> Rest {
    Rest { phase, offset: 0, step: 10_000 }
}

/// The rest of frame `i`'s time on the clock.
fn rest(i: u64, r: Rest) -> u64 {
    2_000_000 + r.offset + ((i + r.phase) * 7 % 10) * r.step
}

/// What the run measures, as `time` says it.
fn what(circumstance: &str) -> What {
    What {
        graph: speed::identity(&text()),
        name: GRAPH.into(),
        knobs: String::new(),
        sizes: "the graph's own size".into(),
        devices: String::new(),
        placement: "planted".into(),
        circumstance: circumstance.into(),
        build: String::new(),
    }
}

fn under(machine: &str) -> Under {
    Under { machine: machine.into(), commit: "planted".into(), options: "unfused".into() }
}

/// Frame times of 40 frames of the pipeline with the planted technique costing `cost` ns per
/// call, the rest of each frame's time [`rest`] as `r` says; and the technique's calls per
/// frame.
fn frame_times(lib: &Library, cost: u64, r: Rest) -> (Vec<f64>, u64) {
    let g = Graph::parse(&text()).unwrap();
    let mut fed = Program::compile_with(&g, lib, Options { fuse: false, ..Options::default() }).map(Fed::new).unwrap_or_else(|e| panic!("{e:?}"));
    COST.store(cost, SeqCst);
    let circumstance = Circumstance { graph: GRAPH.into(), size: "own".into(), name: "planted".into() };
    let mut pacer = Pacer::new(None, None, circumstance).unwrap();
    let (frames, warm) = (40, 3);
    let mut i = 0;
    CALLS.store(0, SeqCst);
    let times = speed::timed(&mut pacer, &mut Planted, warm, frames, || {
        NOW.fetch_add(rest(i, r), SeqCst);
        i += 1;
        fed.frame().map(|_| ()).map_err(|f| f.to_string())
    })
    .unwrap();
    (times, CALLS.load(SeqCst) / (frames + warm) as u64)
}

fn frame_entry(times: Vec<f64>, circumstance: &str, machine: &str) -> Entry {
    speed::entries(&what(circumstance), &under(machine), &times, &[]).remove(0)
}

/// Judges a run of `cost` ns per technique call and rest `r` against `record`, as measured
/// under `circumstance` on `machine`.
fn run(record: &Record, lib: &Library, cost: u64, r: Rest, circumstance: &str, machine: &str) -> speed::Judged {
    record.judge(frame_entry(frame_times(lib, cost, r).0, circumstance, machine), LEAST)
}

/// A slowed technique is caught, naming the graph, the measure, both values and the noise, and
/// not recorded over the old; the unslowed one is the same; a slowing inside the noise is not
/// caught; fewer runs than the least are unsettled; another machine's or circumstance's
/// entries are not compared.
#[test]
fn a_planted_slowed_technique_is_caught() {
    let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
    let (technique, lib) = planted();
    let ms = 1_000_000;
    let mut record = Record::default();
    let calls = frame_times(&lib, ms, jitter(0)).1;
    assert!(calls >= 1, "the planted {technique} is called every frame");
    // The first run is new, the next until there are enough runs unsettled: all recorded.
    for (n, phase) in [0, 3, 6].into_iter().enumerate() {
        let j = run(&record, &lib, ms, jitter(phase), "planted", "here");
        match n {
            0 => assert_eq!(j.verdict, Verdict::New, "{j}"),
            _ => assert!(matches!(j.verdict, Verdict::Unsettled(_)), "{j}"),
        }
        assert_eq!(record.take(&[j]), 1);
    }

    // The same technique again, its jitter in another phase: the same.
    let again = run(&record, &lib, ms, jitter(1), "planted", "here");
    assert_eq!(again.verdict, Verdict::Same, "{again}");
    let noise = again.noise;
    assert!(noise > 0.0, "the noise is the recorded samples' spread: {again}");

    // Slowed under its own name: each call twice as long.
    let slowed = run(&record, &lib, 2 * ms, jitter(0), "planted", "here");
    assert_eq!(slowed.verdict, Verdict::Slower, "{slowed}");
    let said = slowed.to_string();
    let was = format!("{:.3} ms", slowed.was.unwrap().median * 1e3);
    let now = format!("{:.3} ms", slowed.summary.unwrap().median * 1e3);
    for part in [GRAPH, "frame time", "slower", &was, &now, &format!("noise {:.3} ms", slowed.noise * 1e3)] {
        assert!(said.contains(part), "`{part}` not said: {said}");
    }
    eprintln!("caught: {said}");
    let lines = record.len();
    assert_eq!(record.take(std::slice::from_ref(&slowed)), 0, "slower is not recorded");
    assert_eq!(record.len(), lines);

    // Slowed by less than the noise, spread over the calls: not caught.
    let little = (noise * 1e9 / 4.0) as u64 / calls;
    let inside = run(&record, &lib, ms + little, jitter(0), "planted", "here");
    assert_eq!(inside.verdict, Verdict::Same, "{inside}");

    // Another machine's or circumstance's entries are not compared.
    let elsewhere = run(&record, &lib, 2 * ms, jitter(0), "planted", "another machine");
    assert_eq!(elsewhere.verdict, Verdict::New, "{elsewhere}");
    let other = run(&record, &lib, 2 * ms, jitter(0), "another view", "here");
    assert_eq!(other.verdict, Verdict::New, "{other}");

    // Faster is recorded, and judged against from then on, once there are enough runs.
    let faster = run(&record, &lib, ms / 2, jitter(0), "planted", "here");
    assert_eq!(faster.verdict, Verdict::Faster, "{faster}");
    assert_eq!(record.take(&[faster]), 1);
    let early = run(&record, &lib, ms, jitter(0), "planted", "here");
    assert!(matches!(early.verdict, Verdict::Unsettled(_)), "one run since the faster one: {early}");
    for phase in [2, 5] {
        let j = run(&record, &lib, ms / 2, jitter(phase), "planted", "here");
        assert_eq!(record.take(&[j]), 1);
    }
    let back = run(&record, &lib, ms, jitter(0), "planted", "here");
    assert_eq!(back.verdict, Verdict::Slower, "the old speed is slower than the faster one recorded: {back}");
}

/// Runs whose medians differ from one another by more than each run's own spread: a run
/// further from the pool than one run's spread but not than the spread between runs is the
/// same; the noise said covers the runs' medians.
#[test]
fn the_noise_covers_the_spread_between_runs() {
    let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
    let (_, lib) = planted();
    let ms = 1_000_000;
    let mut record = Record::default();
    // Each run's own jitter at most 9 µs; their bases 300 µs apart at most.
    let tight = |offset| Rest { phase: 0, offset, step: 1_000 };
    let mut own = 0.0f64;
    for offset in [0, 300_000, 150_000] {
        let times = frame_times(&lib, ms, tight(offset)).0;
        own = own.max(speed::Summary::of(&times).unwrap().spread());
        let j = record.judge(frame_entry(times, "planted", "here"), LEAST);
        assert_eq!(record.take(&[j]), 1);
    }
    let j = run(&record, &lib, ms, tight(260_000), "planted", "here");
    let d = j.summary.unwrap().median - j.was.unwrap().median;
    assert!(d > own, "more apart ({d}) than one run's own spread ({own})");
    assert_eq!(j.verdict, Verdict::Same, "{j}");
    assert!(j.noise >= 300e-6 - 1e-9, "the noise covers the runs' medians: {j}");
}

/// A build's planted cost: `seconds` taken, `bytes` made.
fn build(seconds: f64, bytes: u64) -> BuildCost {
    BuildCost { function: "shade.colour".into(), api: "planted", when: BuildWhen::Compile, seconds, how: Ok("made (somewhere)".into()), bytes: Some(bytes) }
}

fn build_entries(seconds: f64, bytes: u64) -> Vec<Entry> {
    speed::entries(&what("planted"), &under("here"), &[1e-3], &[build(seconds, bytes)]).split_off(1)
}

/// A slowed build is caught, in time and in size; too few samples are not judged; the same
/// build is the same.
#[test]
fn a_slowed_build_is_caught() {
    let mut record = Record::default();
    let measures: Vec<String> = build_entries(1.0, 100).iter().map(|e| e.measure.clone()).collect();
    assert_eq!(measures, ["build time", "build size"]);
    // One sample per run: until there are enough runs for a spread, time is not judged; the
    // size, exact, is from the second run on.
    for (run, s) in [1.00, 1.04, 0.98, 1.02, 0.96].into_iter().enumerate() {
        let judged: Vec<_> = build_entries(s, 100).into_iter().map(|e| record.judge(e, LEAST)).collect();
        match run {
            0 => assert!(judged.iter().all(|j| j.verdict == Verdict::New), "{judged:?}"),
            _ => {
                if run < LEAST {
                    assert!(matches!(judged[0].verdict, Verdict::Unsettled(_)), "{}", judged[0]);
                } else {
                    assert_eq!(judged[0].verdict, Verdict::Same, "{}", judged[0]);
                }
                assert_eq!(judged[1].verdict, Verdict::Same, "{}", judged[1]);
            }
        }
        record.take(&judged);
    }
    let same: Vec<_> = build_entries(1.01, 100).into_iter().map(|e| record.judge(e, LEAST)).collect();
    assert_eq!(same[0].verdict, Verdict::Same, "{}", same[0]);
    let slowed: Vec<_> = build_entries(2.0, 140).into_iter().map(|e| record.judge(e, LEAST)).collect();
    for (j, measure) in slowed.iter().zip(["build time", "build size"]) {
        assert_eq!(j.verdict, Verdict::Slower, "{j}");
        let said = j.to_string();
        for part in [GRAPH, measure, "shade.colour", "noise"] {
            assert!(said.contains(part), "`{part}` not said: {said}");
        }
        eprintln!("caught: {said}");
    }
    assert_eq!(record.take(&slowed), 0);
}

/// An entry of a measure or method this build does not know, a field it does not know and a
/// line it cannot read survive a read and a write; such an entry is passed over when judging.
#[test]
fn unknown_entries_survive() {
    let mut known = frame_entry(vec![1e-3; 8], "planted", "here");
    known.recorded = Some(speed::Recorded::New);
    let unknown = known.line().replace("measure=frame time", "measure=energy").replace("method=clock per frame, paced, after warm-up", "method=meter");
    let text = format!("# a comment\n{unknown}\tcolour=blue\nnot an entry at all\n{}\tvoltage=1.2\n", known.line());
    let mut record = Record::parse(&text);
    assert_eq!(record.text(), text, "read and written unchanged");
    assert_eq!(record.entries().count(), 2);
    let read = record.entries().nth(1).unwrap();
    assert_eq!(read.other, [("voltage".to_string(), "1.2".to_string())]);

    // The unknown measure's entry is not a run of frame time: the known one is the only one.
    let judged = record.judge(frame_entry(vec![1e-3; 8], "planted", "here"), LEAST);
    assert_eq!(judged.verdict, Verdict::Unsettled("1 runs recorded, 3 needed for a spread".into()), "{judged}");
    let mut alien = frame_entry(vec![1e-3; 8], "planted", "here");
    alien.measure = "energy".into();
    let alien = record.judge(alien, LEAST);
    assert!(matches!(alien.verdict, Verdict::NoRecord(_)), "{alien}");
    assert_eq!(record.take(&[judged, alien]), 1);
    assert!(record.text().starts_with(&text), "appending keeps every line: {}", record.text());
    let reread = Record::parse(&record.text());
    assert_eq!(reread.text(), record.text());
    assert_eq!(reread.entries().count(), 3);
}
