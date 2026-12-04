//! The guard (`mr_core::guard`) at node level: a deliberately broken component, in the place
//! of a technique under its own name, is caught as worse than the technique's recorded score,
//! the message naming the key, both scores and the kind of difference; the unbroken technique
//! passes; a component lossy by design scores lower without failing while no record exists,
//! then fails only once it gets worse; a library gaining a provider does not re-key a check, and
//! a key recorded that a component checked no longer gives fails until recorded anew. Records here are made in the test, never written to the
//! repository's. Names no component: the technique is found by its type and functions.

use mr_core::check::{Sampling, check, has_reference};
use mr_core::guard::{Records, Verdict, failures, key};
use mr_core::{Component, Domain, Library};
use mr_parts::planted::Dropping;

/// A technique with a reference of its type, code in a native API for every function (so it
/// is checked on the host), and a once-a-frame function writing only state (a frame's
/// changes), with that function.
fn plantable(lib: &Library) -> (&'static str, usize) {
    lib.components
        .iter()
        .find_map(|(name, make)| {
            let c = make();
            let native = |f: &mr_core::FnDecl| f.apis.iter().any(|a| lib.apis.iter().any(|(n, d)| n == a && d.facts.native));
            if mr_core::meta::meaning(lib, &c) != Some(mr_core::Meaning::Compared) || !has_reference(lib, &c) || !c.functions.iter().all(native) {
                return None;
            }
            let f = c.functions.iter().position(|f| matches!(f.domain, Domain::Once) && f.writes_state() && f.writes.len() == 1 && f.chooses.is_none())?;
            Some((*name, f))
        })
        .expect("a technique with a state update to plant something in")
}

/// The library with technique `name` replaced, under its own name, by one whose nodes drop the
/// calls of `function` that `dropped` picks.
fn planted(name: &'static str, function: usize, dropped: fn(usize) -> bool) -> Library {
    let mut lib = mr_parts::library();
    for (n, make) in lib.components.iter_mut() {
        if *n == name {
            let original = make.clone();
            *make = mr_core::component_maker(move || {
                let c = original();
                let new = c.new.clone();
                Component {
                    new: mr_core::node_maker(move |k| {
                        let mut calls = 0;
                        Box::new(Dropping {
                            inner: new(k),
                            drop: Box::new(move |f| {
                                calls += (f == function) as usize;
                                f == function && dropped(calls)
                            }),
                        })
                    }),
                    ..c
                }
            });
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
    assert_eq!(r.scores.len(), 1);
    assert_eq!(r.scores.values().next().unwrap().len(), 2);
    assert_eq!(Records::parse(&r.text()).unwrap(), r);
    assert!(Records::parse("k\thits\tx/4\n").is_err());
    // What fed a check is kept with its key, not in it.
    let fed = "a vs b (x; m on; fed by g (wgsl), h)\thits\t3/4\na vs b (x; m on; fed by g (wgsl), h)\tcolour\t4/4\n";
    let r = Records::parse(fed).unwrap();
    assert_eq!(r.scores.keys().collect::<Vec<_>>(), ["a vs b (x; m on)"]);
    assert_eq!(r.fed["a vs b (x; m on)"], "g (wgsl), h");
    assert!(r.text().ends_with(fed), "{}", r.text());
    assert!(Records::parse("a vs b (x; fed by g)\thits\t1/4\na vs b (x; fed by h)\tcolour\t1/4\n").is_err());
}

/// A library gaining a provider (a copy of the first that fed the technique's check, first in
/// the library) feeds the check another way without re-keying it: judged against the record,
/// the change of providers said. A recorded key the technique, checked, no longer gives fails
/// as gone (naming component and key) until recorded anew; it is not judged when the
/// technique did not run, when its score at the key's placement was not checked, nor when
/// it was recorded on a device the placement did not run on.
#[test]
fn a_recorded_key_no_longer_given_fails_until_recorded_anew() {
    let lib = mr_parts::library();
    let (name, _) = plantable(&lib);
    let good = check(&lib, name, &sampling());
    let mut records = Records::default();
    let judged = records.judge(&good);
    records.take(&judged);
    let records = Records::parse(&records.text()).unwrap();

    let first = good.iter().find_map(|s| s.outcome.as_ref().ok()?.fed.first().cloned()).expect("a check fed by a provider");
    let provider = first.split(" (").next().unwrap().to_string();
    let mut gained = mr_parts::library();
    let make = gained.components.iter().find(|(n, _)| *n == provider).expect("the provider is a component").1.clone();
    gained.components.insert(0, ("a_planted_provider", make));
    let judged = records.judge(&check(&gained, name, &sampling()));
    for j in &judged {
        println!("gained a provider: {j}");
    }
    assert!(failures(&judged).is_empty(), "{:?}", failures(&judged));
    assert!(judged.iter().all(|j| j.verdict != Verdict::New), "a new provider re-keyed a check");
    assert!(judged.iter().any(|j| j.to_string().contains("(fed by a_planted_provider") && j.to_string().contains("recorded fed by")), "the change of providers is not said");

    let k = records.scores.keys().next().unwrap().clone();
    let gone = format!("{}; knob planted)", k.strip_suffix(')').unwrap());
    let mut old = records.clone();
    let score = old.scores.remove(&k).unwrap();
    old.scores.insert(gone.clone(), score);
    if let Some(f) = old.fed.remove(&k) {
        old.fed.insert(gone.clone(), f);
    }
    let old = Records::parse(&old.text()).unwrap();
    let judged = old.judge(&good);
    let failed = failures(&judged);
    println!("{failed:?}");
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert!(failed[0].starts_with(&gone) && failed[0].contains(&format!("gone: {name} ran")) && failed[0].contains("record anew"), "{}", failed[0]);
    assert!(judged.iter().any(|j| j.key == k && j.verdict == Verdict::New));

    assert!(old.judge(&[]).is_empty(), "a component not run was judged");
    let mut unreached = good.clone();
    for s in unreached.iter_mut().filter(|s| key(s) == k) {
        s.outcome = Err(mr_core::check::Unscored { why: "planted: its device not reached".into(), unreachable: true });
    }
    assert!(failures(&old.judge(&unreached)).is_empty(), "a key hidden by a score not checked was judged gone");

    // A key recorded on another device is not one this run could give: not judged.
    match good.iter().find_map(|s| Some((key(s), s.outcome.as_ref().ok()?.devices.first()?.clone()))) {
        Some((on, device)) => {
            let elsewhere = on.replacen(&format!("; {device}"), "; a planted device", 1);
            let mut other = records.clone();
            let score = other.scores[&on].clone();
            other.scores.insert(elsewhere, score);
            assert!(failures(&other.judge(&good)).is_empty(), "a key recorded on another device was judged gone");
        }
        None => println!("no score names a device here: a key of another device not tried"),
    }

    let mut anew = old.clone();
    let judged = anew.judge(&good);
    anew.take(&judged);
    assert!(!anew.scores.contains_key(&gone) && anew.scores.contains_key(&k));
    assert!(failures(&anew.judge(&good)).is_empty());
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
    assert!(files > 1 && all.scores.len() >= files);
    let text = "a vs b (x)\thits\t3/4\na vs c (x)\thits\t4/4\nb vs c (y)\thits\t1/4\n";
    let r = Records::parse(text).unwrap();
    let out = std::env::temp_dir().join(format!("mr-records-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    r.write(&out, None).unwrap();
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
    only_a.write(&out, Some(&["a"])).unwrap();
    assert_eq!(std::fs::read_to_string(&b).unwrap(), "# stale\n", "b not asked, not written");
    only_a.write(&out, None).unwrap();
    assert_eq!(names(&out), ["a.txt"], "b has no key left");
    assert_eq!(std::fs::metadata(&a).unwrap().modified().unwrap(), a_was, "a unchanged, not rewritten");
    std::fs::write(&b, "a vs b (z)\thits\t1/4\n").unwrap();
    assert!(Records::load(&out).unwrap_err().contains("key of another component"));
    std::fs::remove_dir_all(&out).unwrap();
}

/// Planted: a technique whose code offers no placement ([`mr_testing::unplaceable`]): its check
/// is one failed score saying so (never one not checked), a failure of the guard, and each key
/// recorded of it unplanted is gone besides.
#[test]
fn a_technique_offering_no_placement_fails() {
    let lib = mr_parts::library();
    let (name, planted) = mr_testing::unplaceable(&lib);
    let mut records = Records::default();
    let judged = records.judge(&check(&lib, name, &sampling()));
    records.take(&judged);
    assert!(!records.scores.is_empty());
    let scores = check(&planted, name, &sampling());
    let said = |e: &mr_core::check::Unscored| !e.unreachable && e.why.contains("offers no placement") && e.why.contains("planted_nowhere");
    assert!(scores.len() == 1 && scores[0].outcome.as_ref().is_err_and(said), "{:?}", scores.iter().map(ToString::to_string).collect::<Vec<_>>());
    let judged = records.judge(&scores);
    let failed = failures(&judged);
    println!("{}", failed.join("\n"));
    assert_eq!(failed.len(), records.scores.len() + 1, "{failed:#?}");
    assert_eq!(judged.iter().filter(|j| j.verdict == Verdict::Gone).count(), records.scores.len());
}

/// A component recorded that gives no score at all now (planted: a key of a component that is
/// none): judged as a run of every component recorded, or of the components named with it, each
/// of its keys is gone; judged as a run of what gave scores, it is not judged.
#[test]
fn a_recorded_component_giving_no_score_fails() {
    let lib = mr_parts::library();
    let (name, _) = plantable(&lib);
    let good = check(&lib, name, &sampling());
    let mut records = Records::default();
    let judged = records.judge(&good);
    records.take(&judged);
    let k = records.scores.keys().next().unwrap().clone();
    let silent = k.replacen(name, "a_planted_component", 1);
    let score = records.scores[&k].clone();
    records.scores.insert(silent.clone(), score);
    assert!(failures(&records.judge(&good)).is_empty());
    for judged in [records.judge_whole(&good), records.judge_of(&good, &["a_planted_component"])] {
        let failed = failures(&judged);
        assert_eq!(failed.len(), 1, "{failed:#?}");
        assert!(failed[0].starts_with(&silent) && failed[0].contains("gone: a_planted_component"), "{}", failed[0]);
    }
}

/// Scores are not recorded while one is worse than recorded or failed: those are named
/// ([`mr_core::guard::unrecordable`]); new, equal, better, gone and unchecked ones forbid
/// nothing.
#[test]
fn nothing_is_recorded_while_a_score_is_worse_or_failed() {
    let lib = mr_parts::library();
    let (name, function) = plantable(&lib);
    let good = check(&lib, name, &sampling());
    let mut records = Records::default();
    let judged = records.judge(&good);
    assert!(mr_core::guard::unrecordable(&judged).is_empty());
    records.take(&judged);
    let mut unreached = good.clone();
    unreached[0].outcome = Err(mr_core::check::Unscored { why: "planted: its device not reached".into(), unreachable: true });
    assert!(mr_core::guard::unrecordable(&records.judge(&unreached)).is_empty());
    let mut failed = good.clone();
    failed[0].outcome = Err(mr_core::check::Unscored::failed("planted: a refusal"));
    let refused = mr_core::guard::unrecordable(&records.judge(&failed));
    assert!(refused.len() == 1 && refused[0].starts_with(&key(&failed[0])) && refused[0].contains("planted: a refusal"), "{refused:?}");
    let worse = records.judge(&check(&planted(name, function, |calls| calls % 2 == 0), name, &sampling()));
    let refused = mr_core::guard::unrecordable(&worse);
    assert!(!refused.is_empty() && refused.len() == worse.iter().filter(|j| matches!(j.verdict, Verdict::Worse(_))).count(), "{refused:?}");
}
