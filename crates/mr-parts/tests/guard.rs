//! The guard (`mr_core::guard`) at node level: a deliberately broken component, in the place
//! of a technique under its own name, is caught as worse than the technique's recorded score,
//! the message naming the key, both scores and the kind of difference; the unbroken technique
//! passes; a component lossy by design scores lower without failing while no record exists,
//! then fails only once it gets worse. Records here are made in the test, never written to the
//! repository's. Names no component: the technique is found by its type and functions.
use std::sync::Mutex;

use mr_core::check::{Sampling, check, reference_of};
use mr_core::guard::{Records, Verdict, failures};
use mr_core::{Component, Domain, Knobs, DynNode, Library};
use mr_parts::planted::Dropping;

/// Tests share the planted technique.
static SERIAL: Mutex<()> = Mutex::new(());

type MakeNode = fn(&Knobs) -> Box<dyn DynNode>;

/// The technique planted: its name, its own `new`, the function whose calls are dropped, and
/// which calls (counted from 1 per node) are dropped.
static PLANTED: Mutex<Option<Planting>> = Mutex::new(None);

type Planting = (&'static str, MakeNode, usize, fn(usize) -> bool);

/// A technique with a reference of its type, code in a native API for every function (so it
/// is checked on the host), and a once-a-frame function writing only state (a frame's
/// changes), with that function.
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

/// The library with technique `name` replaced, under its own name, by one whose nodes drop the
/// calls of `function` that `dropped` picks.
fn planted(name: &'static str, function: usize, dropped: fn(usize) -> bool) -> Library {
    let original = mr_parts::library().component(name).unwrap();
    *PLANTED.lock().unwrap() = Some((name, original.new, function, dropped));
    let mut lib = mr_parts::library();
    for (n, make) in lib.components.iter_mut() {
        if *n == name {
            *make = || {
                let (name, ..) = PLANTED.lock().unwrap().expect("planted");
                Component {
                    new: |k| {
                        let (_, new, function, dropped) = PLANTED.lock().unwrap().expect("planted");
                        let mut calls = 0;
                        Box::new(Dropping {
                            inner: new(k),
                            drop: Box::new(move |f| {
                                calls += (f == function) as usize;
                                f == function && dropped(calls)
                            }),
                        })
                    },
                    ..mr_parts::library().component(name).unwrap()
                }
            };
        }
    }
    lib
}

fn sampling() -> Sampling {
    Sampling::default()
}

/// A broken build of a technique (its state misses every frame's changes but the first) is
/// caught against the technique's record; the technique itself passes against it.
#[test]
fn a_planted_wrong_component_is_caught() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let lib = mr_parts::library();
    let (name, function) = plantable(&lib);
    let good = check(&lib, name, &sampling());
    assert!(good.iter().any(|s| s.outcome.is_ok()), "{name} was checked nowhere");
    let mut records = Records::default();
    let judged = records.judge(&good);
    assert!(judged.iter().all(|j| matches!(j.verdict, Verdict::New | Verdict::Unchecked(_))), "an empty record judged something");
    records.take(&judged);
    // Through the text form, as the repository keeps it.
    let records = Records::parse(&records.text()).unwrap();
    // Unbroken: equal to the record.
    let again = records.judge(&check(&lib, name, &sampling()));
    for j in &again {
        println!("unbroken: {j}");
    }
    assert!(failures(&again).is_empty());
    assert!(again.iter().any(|j| j.verdict == Verdict::Equal));
    // Broken.
    let bad = planted(name, function, |calls| calls >= 2);
    let judged = records.judge(&check(&bad, name, &sampling()));
    for j in &judged {
        println!("broken: {j}");
    }
    let worse = failures(&judged);
    assert!(!worse.is_empty(), "the broken {name} was not caught");
    for w in &worse {
        assert!(w.starts_with(&format!("{name} vs ")), "the key is not named: {w}");
        assert!(w.contains("recorded ") && w.contains("; now "), "both scores are not named: {w}");
        assert!(w.contains("equal, was") || w.contains("kind of difference") || w.contains(", was "), "the difference is not named: {w}");
    }
}

/// A component lossy by design (it misses every fourth frame's changes) scores lower than the
/// technique and passes while its key has no record; recorded, it passes again; missing every
/// second frame's changes it is worse and fails; missing none it is better and passes.
#[test]
fn a_lossy_component_fails_only_when_worse_than_recorded() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let lib = mr_parts::library();
    let (name, function) = plantable(&lib);
    let exact = check(&lib, name, &sampling());
    let lossy = check(&planted(name, function, |calls| calls % 4 == 0), name, &sampling());
    let lower = exact.iter().zip(&lossy).any(|(e, l)| matches!((&e.outcome, &l.outcome), (Ok(e), Ok(l)) if l.fraction() < e.fraction()));
    assert!(lower, "the lossy component does not score lower");
    let mut records = Records::default();
    let judged = records.judge(&lossy);
    assert!(failures(&judged).is_empty() && judged.iter().any(|j| j.verdict == Verdict::New));
    records.take(&judged);
    let same = records.judge(&check(&planted(name, function, |calls| calls % 4 == 0), name, &sampling()));
    assert!(failures(&same).is_empty(), "{:?}", failures(&same));
    let lossier = records.judge(&check(&planted(name, function, |calls| calls % 2 == 0), name, &sampling()));
    for j in &lossier {
        println!("lossier: {j}");
    }
    assert!(!failures(&lossier).is_empty(), "the lossier component was not caught");
    let better = records.judge(&check(&planted(name, function, |_| false), name, &sampling()));
    for j in &better {
        println!("lossless: {j}");
    }
    assert!(failures(&better).is_empty());
    assert!(better.iter().any(|j| matches!(j.verdict, Verdict::Better(_))));
}

/// A record reads back from its text as it was.
#[test]
fn a_record_reads_back() {
    let text = "# comment\na vs b (scalar on cpu; tilt exact)\thits\t3/4\twrong cell=1\tt=2 largest 7 by 0,1,0,0,1\na vs b (scalar on cpu; tilt exact)\tcolour\t4/4\n";
    let r = Records::parse(text).unwrap();
    assert_eq!(r.0.len(), 1);
    assert_eq!(r.0.values().next().unwrap().len(), 2);
    assert_eq!(Records::parse(&r.text()).unwrap(), r);
    assert!(Records::parse("k\thits\tx/4\n").is_err());
}

/// The record is a file per component: the repository's reads back file by file as written,
/// and one written into a directory holds each component's keys in its own file, rewrites
/// only what changed and removes the file of a component left with no key.
#[test]
fn a_record_is_a_file_per_component() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(mr_core::guard::NODE_SCORES);
    let all = Records::load(&dir).unwrap();
    let mut files = 0;
    for f in std::fs::read_dir(&dir).unwrap() {
        let f = f.unwrap().path();
        let component = f.file_stem().unwrap().to_str().unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), all.of(component).text(), "{}", f.display());
        files += 1;
    }
    assert!(files > 1 && all.0.len() >= files);
    let text = "a vs b (x)\thits\t3/4\na vs c (x)\thits\t4/4\nb vs c (y)\thits\t1/4\n";
    let r = Records::parse(text).unwrap();
    let out = std::env::temp_dir().join(format!("mr-records-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    r.write(&out).unwrap();
    let names = |d: &std::path::Path| {
        let mut n: Vec<String> = std::fs::read_dir(d).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
        n.sort();
        n
    };
    assert_eq!(names(&out), ["a.txt", "b.txt"]);
    assert_eq!(Records::load(&out).unwrap(), r);
    assert_eq!(Records::load(&out.join("a.txt")).unwrap(), r.of("a"));
    let (a, b) = (out.join("a.txt"), out.join("b.txt"));
    let a_was = std::fs::metadata(&a).unwrap().modified().unwrap();
    std::fs::write(&b, "# stale\n").unwrap();
    let only_a = r.of("a");
    only_a.write(&out).unwrap();
    assert_eq!(names(&out), ["a.txt"], "b has no key left");
    assert_eq!(std::fs::metadata(&a).unwrap().modified().unwrap(), a_was, "a unchanged, not rewritten");
    std::fs::write(&b, "a vs b (z)\thits\t1/4\n").unwrap();
    assert!(Records::load(&out).unwrap_err().contains("key of another component"));
    std::fs::remove_dir_all(&out).unwrap();
}
