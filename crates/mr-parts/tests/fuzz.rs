//! Fuzzing the node checks (`mr_core::fuzz`): a technique planted wrong only for what one seed
//! beyond the fixed ones makes passes the ordinary check and is found by a bounded fuzz run;
//! the finding replays by its seed alone; the unbroken technique yields no finding; a run
//! stopped and started again continues with the next seeds. Records, findings and progress
//! here are made in the test's own directory, never the repository's. Names no component: the
//! technique is found by its type and functions.
use std::path::PathBuf;
use std::sync::Mutex;

use mr_core::check::{Sampling, check, reference_of};
use mr_core::fuzz::{self, Fuzz, Limit, Replayed, first_seed};
use mr_core::guard::{Records, failures};
use mr_core::{Component, Domain, DynNode, KnobDecl, Knobs, Library};
use mr_parts::planted::Dropping;

/// Tests share the planted technique.
static SERIAL: Mutex<()> = Mutex::new(());

type MakeNode = fn(&Knobs) -> Box<dyn DynNode>;

/// The technique planted: its name, its own `new`, and its once-a-frame state update.
static PLANTED: Mutex<Option<(&'static str, MakeNode, usize)>> = Mutex::new(None);

/// The seed the planted technique is wrong at: the second a fuzz run reaches.
fn wrong() -> u32 {
    first_seed() + 1
}

/// A technique with a reference of its type, native code for every function (checked on the
/// host), and a once-a-frame function writing only state, with that function.
fn plantable(lib: &Library) -> (&'static str, usize) {
    lib.components
        .iter()
        .find_map(|(name, make)| {
            let c = make();
            let native = |f: &mr_core::FnDecl| f.apis.iter().any(|a| lib.apis.iter().any(|(n, d)| n == a && d.facts.native));
            if mr_core::meta::meaning(lib, &c) != Some(mr_core::Meaning::Compared) || reference_of(lib, &c).is_none() || !c.functions.iter().all(native) {
                return None;
            }
            let f = c.functions.iter().position(|f| matches!(f.domain, Domain::Once) && f.writes_state() && f.writes.len() == 1)?;
            Some((*name, f))
        })
        .expect("a technique with a state update to plant something in")
}

/// The library with technique `name` replaced, under its own name, by one taking the check's
/// seed (a knob `seed`, which every check sets) and, at seed [`wrong`] only, dropping every
/// state update after the first: its inputs at other seeds give its right outputs.
fn planted(name: &'static str, function: usize) -> Library {
    let original = mr_parts::library().component(name).unwrap();
    *PLANTED.lock().unwrap() = Some((name, original.new, function));
    let mut lib = mr_parts::library();
    for (n, make) in lib.components.iter_mut() {
        if *n == name {
            *make = || {
                let (name, ..) = PLANTED.lock().unwrap().expect("planted");
                let c = mr_parts::library().component(name).unwrap();
                let mut knobs = c.knobs.clone();
                if !knobs.iter().any(|k| k.name == "seed") {
                    knobs.push(KnobDecl { name: "seed", default: 0.0, doc: "the check's seed", modes: &[] });
                }
                Component {
                    knobs,
                    new: |k| {
                        let (_, new, function) = PLANTED.lock().unwrap().expect("planted");
                        let broken = k.get("seed") as u32 == wrong();
                        let mut calls = 0;
                        Box::new(Dropping {
                            inner: new(k),
                            drop: Box::new(move |f| {
                                calls += (f == function) as usize;
                                broken && f == function && calls >= 2
                            }),
                        })
                    },
                    ..c
                }
            };
        }
    }
    lib
}

/// A fresh directory of the test's own.
fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("mr-fuzz-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// The record of `name`'s scores at the fixed seeds, through its text form.
fn records(lib: &Library, name: &str) -> Records {
    let mut r = Records::default();
    let judged = r.judge(&check(lib, name, &Sampling::default()));
    r.take(&judged);
    Records::parse(&r.text()).unwrap()
}

fn fuzz_of<'a>(lib: &'a Library, records: &'a Records, name: &'static str, dir: &std::path::Path) -> Fuzz<'a> {
    Fuzz {
        lib,
        records,
        components: vec![name],
        findings: dir.join("findings.txt"),
        progress: dir.join("progress.txt"),
        seed: None,
        frames: Sampling::default().frames,
    }
}

fn say(s: &str) {
    println!("{s}");
}

/// The planted technique passes the ordinary check against the unbroken one's record, a fuzz
/// run of three rounds finds it at seed [`wrong`] (written to the findings file), the finding
/// replays by its seed alone (still worse planted, not worse unbroken); the unbroken technique
/// fuzzed over the same seeds yields no finding.
#[test]
fn a_technique_wrong_beyond_the_fixed_seeds_is_found_and_replays() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let lib = mr_parts::library();
    let (name, function) = plantable(&lib);
    let records = records(&lib, name);
    let bad = planted(name, function);
    let ordinary = records.judge(&check(&bad, name, &Sampling::default()));
    assert!(failures(&ordinary).is_empty(), "the planted technique fails the ordinary check: {:?}", failures(&ordinary));

    let d = dir("found");
    let ran = fuzz::run(&fuzz_of(&bad, &records, name, &d), Limit { rounds: Some(3), seconds: None }, &mut say).unwrap();
    assert_eq!(ran.rounds.iter().map(|r| r.1).collect::<Vec<_>>(), vec![first_seed(), first_seed() + 1, first_seed() + 2]);
    assert!(!ran.findings.is_empty(), "the planted {name} was not found");
    assert!(ran.findings.iter().all(|f| f.seed == wrong() && f.component == name), "{:?}", ran.findings);
    let kept = fuzz::findings(&d.join("findings.txt")).unwrap();
    assert_eq!(kept, ran.findings, "the file does not hold what was found");
    for f in &kept {
        assert!(f.key.starts_with(&format!("{name} vs ")) && !f.recorded.is_empty() && !f.now.is_empty() && !f.why.is_empty(), "{f}");
    }
    let again = fuzz::replay(&bad, &records, &kept);
    assert!(again.iter().all(|r| matches!(r, Replayed::Worse(_))), "{again:?}");
    let fixed = fuzz::replay(&lib, &records, &kept);
    assert!(fixed.iter().all(|r| matches!(r, Replayed::NotWorse(_))), "{fixed:?}");

    let d = dir("unbroken");
    let ran = fuzz::run(&fuzz_of(&lib, &records, name, &d), Limit { rounds: Some(3), seconds: None }, &mut say).unwrap();
    assert_eq!(ran.rounds.len(), 3);
    assert!(ran.findings.is_empty(), "the unbroken {name} yields findings: {:?}", ran.findings);
    assert!(fuzz::findings(&d.join("findings.txt")).unwrap().is_empty());
}

/// A run stopped after two rounds and started again checks the next seeds, not the same ones;
/// a seed given starts there.
#[test]
fn a_run_started_again_continues() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let lib = mr_parts::library();
    let (name, _) = plantable(&lib);
    let records = records(&lib, name);
    let d = dir("continues");
    let two = Limit { rounds: Some(2), seconds: None };
    let first = fuzz::run(&fuzz_of(&lib, &records, name, &d), two, &mut say).unwrap();
    let second = fuzz::run(&fuzz_of(&lib, &records, name, &d), two, &mut say).unwrap();
    let seeds = |r: &fuzz::Ran| r.rounds.iter().map(|r| r.1).collect::<Vec<_>>();
    assert_eq!(seeds(&first), vec![first_seed(), first_seed() + 1]);
    assert_eq!(seeds(&second), vec![first_seed() + 2, first_seed() + 3]);
    let progress = fuzz::Progress::load(&d.join("progress.txt")).unwrap();
    assert_eq!(progress.0.get(name), Some(&(first_seed() + 4, 4)));
    let given = fuzz::run(&Fuzz { seed: Some(100), ..fuzz_of(&lib, &records, name, &d) }, Limit { rounds: Some(1), seconds: None }, &mut say).unwrap();
    assert_eq!(seeds(&given), vec![100]);
    // A time limit already reached: no round.
    let none = fuzz::run(&fuzz_of(&lib, &records, name, &d), Limit { rounds: None, seconds: Some(0.0) }, &mut say).unwrap();
    assert!(none.rounds.is_empty());
}
