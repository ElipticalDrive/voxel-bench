//! The guard (`mr_core::guard`) at node level: a deliberately broken component, in the place
//! of a technique under its own name, is said worse than the technique's recorded score
//! and fails nothing, the message naming the key, both scores and the kind of difference; the
//! unbroken technique passes; a component lossy by design scores lower without failing while no record exists,
//! its new keys below 100 % shown only while it states no loss, then is said worse only once it
//! gets worse, and may be recorded so; a component rounding otherwise than its
//! reference beyond the bound it states is
//! measured, the excess said, never failed, against the precision stated for the values it ran at; a
//! score at an end of a knob's range fails by the loss its component states alone and is recorded
//! with the knob's value there, and one whose check found what remains changed where a part
//! was withheld fails, recorded or not; a library gaining a provider renames no key and adds none
//! (a key names no provider), and a key recorded that a component checked no longer gives fails
//! until recorded anew. Records here are made in the test, never written to the
//! repository's. The techniques are planted ones ([`mr_parts::planted::changing`]): no part of the
//! library changes what is checked here, or its cost.

use mr_core::check::{Sampling, check};
use mr_core::guard::{Judged, Records, Verdict, WORSE, beyond, beyond_loss, failures, key, tell_worse, unstated, worse};
use mr_core::{Component, Departs, Library, Loss};
use mr_parts::planted::changing::{self, GROWING, KEPT, ROUNDED, STATED, UNSTATED, losing};

/// `lib` with component `name` stating `loss` ([`Component::loss`]).
fn stating(mut lib: Library, name: &str, loss: Loss) -> Library {
    for (_, make) in lib.components_mut().iter_mut().filter(|(n, _)| *n == name) {
        let original = make.clone();
        *make = mr_core::component_maker(move || Component { loss, ..original() });
    }
    lib
}

fn sampling() -> Sampling {
    Sampling::default()
}

/// A broken build of a technique (its state misses every frame's changes but the first) is
/// said worse than the technique's record, failing nothing; the technique itself is equal to it.
#[test]
fn a_planted_wrong_component_is_said_worse() {
    let lib = changing::library();
    let name = KEPT;
    let good = check(&lib, name, &sampling());
    assert!(good.iter().any(|s| s.outcome.is_ok()), "{name} was checked nowhere");
    let mut records = Records::default();
    let judged = records.judge(&lib, &good);
    assert!(judged.iter().all(|j| matches!(j.verdict, Verdict::New | Verdict::Unchecked(_))), "an empty record judged something");
    records.take(&judged);
    // Through the text form, as the repository keeps it.
    let records = Records::parse(&records.text()).unwrap();
    // Unbroken: equal to the record.
    let again = records.judge(&lib, &check(&lib, name, &sampling()));
    for j in &again {
        println!("unbroken: {j}");
    }
    assert!(failures(&again).is_empty());
    assert!(again.iter().any(|j| j.verdict == Verdict::Equal));
    // Broken.
    let bad = losing(|_, before| before >= 1);
    let judged = records.judge(&lib, &check(&bad, name, &sampling()));
    for j in &judged {
        println!("broken: {j}");
    }
    assert!(failures(&judged).is_empty(), "{:?}", failures(&judged));
    let worse = worse(&judged);
    assert!(!worse.is_empty(), "the broken {name} was not caught");
    for w in &worse {
        assert!(w.starts_with(&format!("{WORSE}{name} vs ")), "the key is not named: {w}");
        assert!(w.contains("recorded ") && w.contains("; now "), "both scores are not named: {w}");
        assert!(w.contains("equal, was") || w.contains("kind of difference") || w.contains(", was "), "the difference is not named: {w}");
    }
}

/// A component stating rounding, its levels as many steps off as it states: its scores pass at the
/// bounds it states; stating one step less on a device a score of its largest difference ran
/// on, or no bound for the device, that score is said beyond it, the message saying the bound
/// and the largest, and fails nothing: a test measures.
#[test]
fn rounding_beyond_its_stated_bound_is_said_and_fails_nothing() {
    let lib = changing::library();
    let largest = |s: &mr_core::check::Score| s.outcome.as_ref().ok()?.outputs.iter().flat_map(|o| o.kinds.iter().filter_map(|k| k.largest)).max();
    let name = ROUNDED;
    let scores = check(&lib, name, &sampling());
    assert!(scores.iter().filter(|s| s.outcome.is_ok()).all(|s| largest(s) == Some(changing::OFF)), "{scores:?}");
    let judged = Records::default().judge(&lib, &scores);
    assert!(failures(&judged).is_empty(), "{:?}", failures(&judged));
    let far = scores.iter().filter(|s| largest(s).is_some_and(|l| l > 0)).max_by_key(|s| largest(s)).expect("a difference in steps");
    let (l, device) = (largest(far).unwrap(), far.placement.rsplit_once(" on ").unwrap().1);
    let Loss::Rounding(stated) = lib.component(name).unwrap().loss else { unreachable!() };
    let less: Vec<(&'static str, u64)> = stated.iter().map(|&(d, n)| (d, if d == device { l - 1 } else { n })).collect();
    let tighter = [
        (Loss::Rounding(less.leak()), format!("stated {} on {device}", l - 1)),
        (Loss::Rounding(&[]), format!("no bound stated on {device}")),
    ];
    for (loss, said) in tighter {
        let tight = stating(changing::library(), name, loss);
        let why = beyond(&tight, far).expect("the excess was not told");
        println!("{name}: {why}");
        assert!(why.contains(&said) && why.contains(&format!("largest {l} steps")), "{why}");
        let judged = Records::default().judge(&tight, &scores);
        assert!(failures(&judged).is_empty(), "{:?}", failures(&judged));
        assert!(judged.iter().any(|j| j.to_string().contains("measured, not failed: rounding beyond its stated bound")), "{judged:?}");
    }
}

/// A component whose rounding grows with a knob states it for each value: every score is said
/// beside the statement of the value it ran at, within it, and at a value of none, that there is
/// none; stating of one value what another has, the score there is said beyond it. Nothing fails.
#[test]
fn a_rounding_growing_with_a_knob_is_held_to_the_statement_of_its_value() {
    let lib = changing::library();
    let scores = check(&lib, GROWING, &sampling());
    let ran = |lib: &Library| -> Vec<(f64, &str, Judged)> {
        let judged = Records::default().judge(lib, &scores);
        assert!(failures(&judged).is_empty(), "{:?}", failures(&judged));
        let at = |s: &mr_core::check::Score| match s.departs[..] {
            [] => 1.0,
            [Departs::Knob("off", v)] => v,
            _ => panic!("{:?}", s.departs),
        };
        let made = scores.iter().zip(judged).filter(|(s, _)| s.outcome.is_ok());
        made.map(|(s, j)| (at(s), s.placement.rsplit_once(" on ").unwrap().1, j)).collect()
    };
    let shipped = ran(&lib);
    for value in [1.0, STATED, UNSTATED] {
        assert!(shipped.iter().any(|(v, on, _)| *v == value && *on == "cpu"), "not run at {value}");
    }
    for (value, on, j) in &shipped {
        let said = match *value {
            1.0 => format!("; stated 1 on {on}"),
            STATED => format!("; stated {STATED} on {on} at `off` {STATED}"),
            _ => format!("(no bound stated on {on} at `off` {UNSTATED}): levels `level` largest {UNSTATED} steps"),
        };
        println!("{j}");
        assert!(j.to_string().ends_with(&said), "{said}: {j}");
        assert_eq!(j.beyond.is_some(), *value == UNSTATED, "{j}");
    }
    // The statement of the default taken for the other value.
    let other = Loss::RoundingAt(&[("cpu", 1), ("gpu", 1)], &[(Departs::Knob("off", STATED), &[("cpu", 1), ("gpu", 1)])]);
    for (value, on, j) in ran(&stating(changing::library(), GROWING, other)) {
        let said = format!("(stated 1 on {on} at `off` {STATED}): levels `level` largest {STATED} steps");
        assert_eq!(j.to_string().ends_with(&said), value == STATED, "{j}");
    }
}

/// A component lossy by design (it misses every fourth frame's changes) scores lower than the
/// technique and passes while its key has no record; recorded, it passes again; missing every
/// second frame's changes it is said worse and fails nothing; missing none it is better.
#[test]
fn a_lossy_component_is_said_worse_only_when_worse_than_recorded() {
    let lib = changing::library();
    let name = KEPT;
    let exact = check(&lib, name, &sampling());
    let lossy = check(&losing(|_, before| before % 4 == 3), name, &sampling());
    let lower = exact.iter().zip(&lossy).any(|(e, l)| matches!((&e.outcome, &l.outcome), (Ok(e), Ok(l)) if l.fraction() < e.fraction()));
    assert!(lower, "the lossy component does not score lower");
    let mut records = Records::default();
    let judged = records.judge(&lib, &lossy);
    assert!(failures(&judged).is_empty() && judged.iter().any(|j| j.verdict == Verdict::New));
    // Its keys below 100 % shown while its declaration states no loss; none once it states
    // a loss (by design or by rounding).
    let said = unstated(&stating(changing::library(), name, Loss::None), &judged);
    assert!(!said.is_empty() && said.iter().all(|s| s.starts_with("unstated loss: ") && s.contains(name)), "{said:?}");
    for loss in [Loss::Design, Loss::Rounding(&[])] {
        assert!(unstated(&stating(changing::library(), name, loss), &judged).is_empty(), "{loss:?}");
    }
    // Recorded, its keys below 100 % are shown still: a record does not make a loss stated.
    records.take(&judged);
    let again = records.judge(&lib, &lossy);
    assert!(again.iter().any(|j| j.verdict == Verdict::Equal), "{again:?}");
    let said = unstated(&stating(changing::library(), name, Loss::None), &again);
    assert!(!said.is_empty() && said.iter().all(|s| s.contains(name)), "a recorded key below 100 % not shown");
    let same = records.judge(&lib, &check(&losing(|_, before| before % 4 == 3), name, &sampling()));
    assert!(failures(&same).is_empty() && worse(&same).is_empty(), "{same:?}");
    let lossier = records.judge(&lib, &check(&losing(|_, before| before % 2 == 1), name, &sampling()));
    for j in &lossier {
        println!("lossier: {j}");
    }
    assert!(!worse(&lossier).is_empty(), "the lossier component was not caught");
    assert!(failures(&lossier).is_empty(), "{:?}", failures(&lossier));
    let better = records.judge(&lib, &check(&losing(|_, _| false), name, &sampling()));
    for j in &better {
        println!("lossless: {j}");
    }
    assert!(failures(&better).is_empty() && worse(&better).is_empty());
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
}

/// Planted: a library gaining a provider (a copy of the first that fed the technique's check,
/// first in the library): the inputs of a check are its types' own generators, never the
/// library's by their order, so the copy feeds nothing, and every key is the one recorded,
/// equal to its record, none added and none gone.
#[test]
fn a_provider_planted_first_changes_no_check() {
    let lib = changing::library();
    let name = KEPT;
    let good = check(&lib, name, &sampling());
    let mut records = Records::default();
    let judged = records.judge(&lib, &good);
    records.take(&judged);
    let records = Records::parse(&records.text()).unwrap();

    let first = good.iter().find_map(|s| s.outcome.as_ref().ok()?.fed.first()?.first().cloned()).expect("a check fed by a provider");
    let provider = first.split(" (").next().unwrap().to_string();
    let mut gained = changing::library();
    let make = gained.components().iter().find(|(n, _)| *n == provider).expect("the provider is a component").1.clone();
    gained.components_mut().insert(0, ("a_planted_provider", make));
    let scores = check(&gained, name, &sampling());
    let fed = |s: &mr_core::check::Score| s.outcome.as_ref().is_ok_and(|i| i.fed.iter().flatten().any(|p| p.starts_with("a_planted_provider")));
    assert!(!scores.iter().any(fed), "the planted provider ({provider}) fed a check");
    let judged = records.judge(&gained, &scores);
    for j in &judged {
        println!("gained a provider: {j}");
    }
    assert!(failures(&judged).is_empty(), "{:#?}", failures(&judged));
    assert!(judged.iter().all(|j| matches!(j.verdict, Verdict::Equal | Verdict::Unchecked(_))), "{judged:#?}");
    let keys: std::collections::BTreeSet<&String> = judged.iter().map(|j| &j.key).collect();
    assert_eq!(keys, records.scores.keys().collect(), "a key added or gone");
}

/// A recorded key the technique, checked, no longer gives fails as gone (naming component and
/// key) until recorded anew; it is not judged when the technique did not run, when its score
/// at the key's placement was not checked, when it was recorded on a device the placement did
/// not run on, nor when it names a part the library's types do not state.
#[test]
fn a_recorded_key_no_longer_given_fails_until_recorded_anew() {
    let lib = changing::library();
    let name = KEPT;
    let good = check(&lib, name, &sampling());
    let mut records = Records::default();
    let judged = records.judge(&lib, &good);
    records.take(&judged);
    let records = Records::parse(&records.text()).unwrap();

    let k = records.scores.keys().next().unwrap().clone();
    // Key `k` with words added, last.
    let with = |words: &str| format!("{}; {words})", k.strip_suffix(')').unwrap());
    let gone = with("knob planted");
    let mut old = records.clone();
    let score = old.scores.remove(&k).unwrap();
    old.scores.insert(gone.clone(), score);
    let old = Records::parse(&old.text()).unwrap();
    let judged = old.judge(&lib, &good);
    let failed = failures(&judged);
    println!("{failed:?}");
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert!(failed[0].starts_with(&gone) && failed[0].contains(&format!("gone: {name} ran")) && failed[0].contains("record anew"), "{}", failed[0]);
    assert!(judged.iter().any(|j| j.key == k && j.verdict == Verdict::New));

    assert!(old.judge(&lib, &[]).is_empty(), "a component not run was judged");
    let mut unreached = good.clone();
    for s in unreached.iter_mut().filter(|s| key(s) == k) {
        s.outcome = Err(mr_core::check::Unscored { why: "planted: its device not reached".into(), unreachable: true });
    }
    assert!(failures(&old.judge(&lib, &unreached)).is_empty(), "a key hidden by a score not checked was judged gone");

    // A key recorded on another device is not one this run could give: not judged.
    match good.iter().find_map(|s| Some((key(s), s.outcome.as_ref().ok()?.devices.first()?.clone()))) {
        Some((on, device)) => {
            let elsewhere = on.replacen(&format!("; {device}"), "; a planted device", 1);
            let mut other = records.clone();
            let score = other.scores[&on].clone();
            other.scores.insert(elsewhere, score);
            assert!(failures(&other.judge(&lib, &good)).is_empty(), "a key recorded on another device was judged gone");
        }
        None => println!("no score names a device here: a key of another device not tried"),
    }

    // A key naming a part this library's types state nowhere is of another library: not
    // judged; naming one they state (the tests' build plants `mark` in hits), it is gone.
    for (part, judged) in [("a_planted_part", false), ("mark", true)] {
        let mut other = records.clone();
        let named = with(&format!("hits gives no {part}"));
        other.scores.insert(named.clone(), other.scores[&k].clone());
        let gone = other.judge(&lib, &good).iter().any(|j| j.key == named && j.verdict == Verdict::Gone);
        assert_eq!(gone, judged, "{named}");
    }

    let mut anew = old.clone();
    let judged = anew.judge(&lib, &good);
    anew.take(&judged);
    assert!(!anew.scores.contains_key(&gone) && anew.scores.contains_key(&k));
    assert!(failures(&anew.judge(&lib, &good)).is_empty());
}

/// The record is a file per component: the repository's reads back file by file as written,
/// holding no key below 100 % of a component stating no loss, and one written into a directory
/// holds each component's keys in its own file, rewrites only what changed and removes the file
/// of a component left with no key.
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
    let kept = all.scores.iter().map(|(key, was)| Judged { key: key.clone(), now: Some(was.clone()), was: None, verdict: Verdict::Equal, beyond: None, stated: None, otherwise: None, beside: vec![] });
    let unsaid = unstated(&mr_parts::library(), &kept.collect::<Vec<_>>());
    assert!(unsaid.is_empty(), "{}", unsaid.join("\n"));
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
    assert!(Records::load(&out).unwrap_err().contains("a line of another component"));
    std::fs::remove_dir_all(&out).unwrap();
}

/// Planted: a technique whose code offers no placement ([`mr_testing::unplaceable`]): its check
/// is one failed score saying so (never one not checked), a failure of the guard, and each key
/// recorded of it unplanted is gone besides.
#[test]
fn a_technique_offering_no_placement_fails() {
    let lib = changing::library();
    let name = KEPT;
    let planted = mr_testing::unplaceable(&lib, name);
    let mut records = Records::default();
    let judged = records.judge(&lib, &check(&lib, name, &sampling()));
    records.take(&judged);
    assert!(!records.scores.is_empty());
    let scores = check(&planted, name, &sampling());
    let said = |e: &mr_core::check::Unscored| !e.unreachable && e.why.contains("offers no placement") && e.why.contains("planted_nowhere");
    assert!(scores.len() == 1 && scores[0].outcome.as_ref().is_err_and(said), "{:?}", scores.iter().map(ToString::to_string).collect::<Vec<_>>());
    let judged = records.judge(&lib, &scores);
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
    let lib = changing::library();
    let name = KEPT;
    let good = check(&lib, name, &sampling());
    let mut records = Records::default();
    let judged = records.judge(&lib, &good);
    records.take(&judged);
    let k = records.scores.keys().next().unwrap().clone();
    let silent = k.replacen(name, "a_planted_component", 1);
    let score = records.scores[&k].clone();
    records.scores.insert(silent.clone(), score);
    assert!(failures(&records.judge(&lib, &good)).is_empty());
    for judged in [records.judge_whole(&lib, &good), records.judge_of(&lib, &good, &["a_planted_component"])] {
        let failed = failures(&judged);
        assert_eq!(failed.len(), 1, "{failed:#?}");
        assert!(failed[0].starts_with(&silent) && failed[0].contains("gone: a_planted_component"), "{}", failed[0]);
    }
}

/// Scores are not recorded while one failed: it is named ([`mr_core::guard::unrecordable`]);
/// new, equal, better, worse, gone and unchecked ones forbid nothing. A worse score recorded
/// reads back, and the same check is then equal to its record; so does one comparing less, a
/// failure until then.
#[test]
fn nothing_is_recorded_while_a_score_failed() {
    let lib = changing::library();
    let name = KEPT;
    let good = check(&lib, name, &sampling());
    let mut records = Records::default();
    let judged = records.judge(&lib, &good);
    assert!(mr_core::guard::unrecordable(&judged).is_empty());
    records.take(&judged);
    let mut unreached = good.clone();
    unreached[0].outcome = Err(mr_core::check::Unscored { why: "planted: its device not reached".into(), unreachable: true });
    assert!(mr_core::guard::unrecordable(&records.judge(&lib, &unreached)).is_empty());
    let mut failed = good.clone();
    failed[0].outcome = Err(mr_core::check::Unscored::failed("planted: a refusal"));
    let refused = mr_core::guard::unrecordable(&records.judge(&lib, &failed));
    assert!(refused.len() == 1 && refused[0].starts_with(&key(&failed[0])) && refused[0].contains("planted: a refusal"), "{refused:?}");
    // Asked to record it, the one way there is writes nothing and keeps the record; the good
    // scores it writes.
    let dir = std::env::temp_dir().join(format!("mr-guard-refused-{}", std::process::id()));
    let kept = records.scores.clone();
    let said = records.record(&records.judge(&lib, &failed), &dir, Some(&[name])).expect_err("a failed score recorded");
    assert!(said.contains(&refused[0]) && records.scores == kept && !dir.exists(), "{said}");
    let judged = records.judge(&lib, &good);
    assert_eq!(records.record(&judged, &dir, Some(&[name])), Ok(vec![]));
    assert_eq!(Records::load(&dir).unwrap().scores, kept);
    // Worse: recorded, read back, and equal to its record then.
    let lower = check(&losing(|_, before| before % 2 == 1), name, &sampling());
    let judged = records.judge(&lib, &lower);
    assert!(!worse(&judged).is_empty() && mr_core::guard::unrecordable(&judged).is_empty());
    assert_eq!(records.record(&judged, &dir, Some(&[name])), Ok(vec![]));
    let read = Records::load(&dir).unwrap();
    for j in judged.iter().filter(|j| matches!(j.verdict, Verdict::Worse(_))) {
        assert!(kept[&j.key] != read.scores[&j.key] && Some(&read.scores[&j.key]) == j.now.as_ref(), "{j}");
    }
    assert!(read.judge(&lib, &lower).iter().all(|j| matches!(j.verdict, Verdict::Equal | Verdict::Unchecked(_))));
    // Comparing less than a record of one more output: a failure until recorded anew.
    let mut more = read;
    for outputs in more.scores.values_mut() {
        let planted = mr_core::guard::Output { name: "a_planted_output".into(), ..outputs[0].clone() };
        outputs.push(planted);
    }
    let judged = more.judge(&lib, &lower);
    let less = failures(&judged);
    assert!(!less.is_empty() && less.iter().all(|l| l.contains("a_planted_output: no longer compared")), "{less:?}");
    assert!(worse(&judged).is_empty(), "lost coverage said as a lower score alone");
    assert_eq!(more.record(&judged, &dir, Some(&[name])), Ok(vec![]));
    assert!(failures(&Records::load(&dir).unwrap().judge(&lib, &lower)).is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Set for the child run of [`a_worse_score_is_said_out_of_a_passing_test`].
const WORSE_CHILD: &str = "MR_GUARD_WORSE_CHILD";

/// A worse score is said out of a test that passes, its output captured by the harness as every
/// test's is: shown by a run of this binary of its own, whose one test judges a planted worse
/// score, prints a line (captured) and passes; the line of the worse score, from a line's start,
/// holds the key, the score recorded and the one now.
#[test]
fn a_worse_score_is_said_out_of_a_passing_test() {
    let recorded = |equal: usize| Records::parse(&format!("a vs b (x)\thits\t{equal}/4\n")).unwrap().scores.remove("a vs b (x)").unwrap();
    if std::env::var_os(WORSE_CHILD).is_some() {
        let (was, now) = (recorded(4), recorded(3));
        let verdict = mr_core::guard::judge(Some(&was), &now);
        println!("a captured line");
        return tell_worse(&[Judged { key: "a vs b (x)".into(), now: Some(now), was: Some(was), verdict, beyond: None, stated: None, otherwise: None, beside: vec![] }]);
    }
    let this = mr_testing::test_name(module_path!(), "a_worse_score_is_said_out_of_a_passing_test");
    let out = std::process::Command::new(std::env::current_exe().unwrap()).args(["--exact", this.as_str()]).env_remove("RUST_TEST_NOCAPTURE").env(WORSE_CHILD, "1").output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && said.contains("1 passed") && !said.contains("a captured line"), "{said}");
    let lines: Vec<&str> = said.lines().filter(|l| l.starts_with(WORSE)).collect();
    assert!(lines.len() == 1 && lines[0].contains("a vs b (x): worse (") && lines[0].contains("recorded hits 4/4; now hits 3/4"), "{said}");
}

/// A component the whole run does not check (a reference, found by the meaning its metadata
/// states) asked to be recorded gets no record and one line saying why; a technique the whole
/// run checks is recorded.
#[test]
fn a_reference_asked_to_be_recorded_gets_no_record() {
    let lib = changing::library();
    let technique = KEPT;
    let reference = mr_core::meta::meanings(&lib).into_iter().find(|(_, _, m)| *m == Some(mr_core::Meaning::Reference)).expect("a reference").0;
    let (kept, said) = mr_core::guard::recordable(&lib, &[technique, reference]);
    assert_eq!(kept, [technique]);
    assert!(said.len() == 1 && said[0].starts_with(&format!("{reference}: not recorded: ")) && said[0].contains("Reference"), "{said:?}");
}

/// Set for a child run of [`a_device_that_cannot_be_opened_is_unchecked_unless_required`]: how
/// [`mr_core::compile::REQUIRE_GPU`] was set for it ("with" or "without").
const REQUIRED_CHILD: &str = "MR_GUARD_REQUIRED_CHILD";

/// Planted: an API whose one device cannot be opened, and a technique running natively given it
/// besides its own, checked in a run of this binary of its own without and with
/// [`mr_core::compile::REQUIRE_GPU`]=1. Without: its scores there are not checked (not
/// reachable here, the opener's words said), never failed; a recorded key there is not judged
/// gone; its other scores are judged. With: the device is tried still, and its scores there
/// fail, naming the device and the opener's words (a key recorded there fails or is gone);
/// the others are as without.
#[test]
fn a_device_that_cannot_be_opened_is_unchecked_unless_required() {
    let this = mr_testing::test_name(module_path!(), "a_device_that_cannot_be_opened_is_unchecked_unless_required");
    let Ok(how) = std::env::var(REQUIRED_CHILD) else {
        for how in ["without", "with"] {
            let mut run = std::process::Command::new(std::env::current_exe().unwrap());
            run.args(["--exact", this.as_str(), "--nocapture", "--test-threads=1"]).env(REQUIRED_CHILD, how);
            match how {
                "with" => run.env(mr_core::compile::REQUIRE_GPU, "1"),
                _ => run.env_remove(mr_core::compile::REQUIRE_GPU),
            };
            let out = run.output().unwrap();
            let said = String::from_utf8_lossy(&out.stdout);
            assert!(out.status.success() && said.contains("1 passed"), "{how}: {said}{}", String::from_utf8_lossy(&out.stderr));
        }
        return;
    };
    let mut lib = changing::library();
    let native = |a: &str| lib.apis().iter().any(|(n, d)| *n == a && d.facts.native);
    let (name, mut c) = (KEPT, lib.component(KEPT).unwrap());
    let (facts, forms, combines) = lib.apis().iter().find(|(n, _)| native(n)).map(|(_, d)| (d.facts, d.forms, d.combines)).expect("a native API");
    lib.apis_mut().push((
        "unopenable",
        mr_core::ApiDecl {
            facts: mr_core::ApiFacts { fuses: false, ..facts },
            reaches: || vec![mr_core::Reach { device: "nowhere", host: false }],
            open: mr_core::opener(|_| Err("planted: no such device".into())),
            cache: mr_core::Cache::None("it opens nothing"),
            forms,
            combines,
        },
    ));
    for f in &mut c.functions {
        f.apis.push("unopenable");
    }
    lib.components_mut().iter_mut().find(|(n, _)| *n == name).unwrap().1 = mr_core::component_maker(move || c.clone());
    let scores = check(&lib, name, &Sampling { seeds: vec![1], frames: 1, ways: Sampling::WAYS });
    let there = |s: &mr_core::check::Score| s.placement == "unopenable on nowhere";
    for s in &scores {
        println!("{s}");
    }
    assert!(scores.iter().any(there), "no score on the device not opened");
    assert!(scores.iter().filter(|s| !there(s)).all(|s| s.outcome.is_ok()));
    let mut record = Records::default();
    let gone = format!("{name} vs {} (unopenable on nowhere; a device of another run)", scores[0].reference);
    record.scores.insert(gone.clone(), vec![]);
    let judged = record.judge(&lib, &scores);
    let opener = |s: &mr_core::check::Score| s.outcome.as_ref().is_err_and(|e| e.why.contains("planted: no such device") && e.why.contains("nowhere"));
    if how == "with" {
        assert!(scores.iter().filter(|s| there(s)).all(|s| opener(s) && !s.outcome.as_ref().unwrap_err().unreachable));
        let failed = failures(&judged);
        assert!(!failed.is_empty() && judged.iter().filter(|j| j.key.contains("unopenable")).all(|j| matches!(j.verdict, Verdict::Failed(_) | Verdict::Gone)), "{failed:?}");
        return;
    }
    assert!(scores.iter().filter(|s| there(s)).all(|s| opener(s) && s.outcome.as_ref().unwrap_err().unreachable));
    assert!(failures(&judged).is_empty(), "{:?}", failures(&judged));
    assert!(judged.iter().filter(|j| j.key.contains("unopenable")).all(|j| matches!(j.verdict, Verdict::Unchecked(_))));
    assert!(!judged.iter().any(|j| j.key == gone), "a key on the device not opened judged");
}

/// A score of `name` (scalar on cpu) of 10 elements, `equal` of them equal, the others of kind
/// `kind`, `steps` steps off where it has steps; where `extreme`, at an end of a
/// knob's range, the knob at that value.
fn made(name: &str, equal: usize, kind: &'static str, steps: Option<u64>, extreme: Option<f64>) -> mr_core::check::Score {
    let mut out = mr_core::check::Compared::new("out", &mr_core::Stored::new(1, |_| vec![], |_, _, _| Box::new(())));
    out.equal = equal;
    out.total = 10;
    if equal < 10 {
        out.kinds.push(mr_core::check::Kind { name: kind, count: 10 - equal, steps: vec![], largest: steps });
    }
    let ideal = mr_core::check::Ideal { equal, total: 10, outputs: vec![out], ..Default::default() };
    mr_core::check::Score {
        component: name.into(),
        reference: "r".into(),
        placement: "scalar on cpu".into(),
        modes: vec![("level", if extreme.is_some() { "highest" } else { "two" })],
        departs: vec![],
        regions: vec![],
        made: None,
        cases: vec![],
        free: vec![],
        uncovered: vec![],
        unfed: vec![],
        uncompared: vec![],
        variant: vec![],
        end: extreme.is_some(),
        extreme,
        outcome: Ok(ideal),
    }
}

/// An output giving back the input it was compared with fails a technique, which did nothing
/// there, and stands for a reference against itself: the ideal of its type may be its input.
#[test]
fn only_a_reference_against_itself_may_give_its_input_back() {
    let lib = changing::library();
    let name = KEPT;
    let mut s = made(name, 10, "", None, None);
    let same = mr_core::check::Changed { input: "in".into(), count: 0, total: 10 };
    s.outcome.as_mut().unwrap().outputs[0].changed.push(same);
    let verdict = |s: &mr_core::check::Score| Records::default().judge(&lib, std::slice::from_ref(s)).remove(0).verdict;
    assert!(matches!(verdict(&s), Verdict::Failed(why) if why.contains("changed=0/10 of in")), "{:?}", verdict(&s));
    s.reference = name.into();
    assert_eq!(verdict(&s), Verdict::New);
}

/// At an end of a knob's range a score fails by the loss its component states alone: where it
/// states none, unless exact; where it states rounding, for a wrong element (a difference beyond its
/// bound is said, never failed); never where it is lossy by design. One failing is not recorded.
#[test]
fn a_score_at_a_knobs_end_is_judged_by_its_stated_loss_alone() {
    let name = KEPT;
    let exact = made(name, 10, "", None, Some(4.0));
    let wrong = made(name, 9, "wrong", None, Some(4.0));
    let rounded = made(name, 9, "rounding", Some(2), Some(4.0));
    for (loss, s, ok) in [
        (Loss::None, &exact, true),
        (Loss::None, &rounded, false),
        (Loss::Rounding(&[("cpu", 2)]), &rounded, true),
        (Loss::Rounding(&[("cpu", 1)]), &rounded, true),
        (Loss::Rounding(&[("cpu", 2)]), &wrong, false),
        (Loss::Design, &wrong, true),
    ] {
        let lib = stating(changing::library(), name, loss);
        assert_eq!(beyond_loss(&lib, s).is_none(), ok, "{loss:?} {s}");
        let mut records = Records::default();
        let j = records.judge(&lib, std::slice::from_ref(s));
        assert!(if ok { j[0].verdict == Verdict::New } else { matches!(j[0].verdict, Verdict::Failed(_)) }, "{loss:?} {s}: {j:?}");
        records.take(&j);
        assert_eq!(records.scores.len(), usize::from(ok), "{loss:?} {s}");
        // At no end, no loss fails a score judged against the record.
        let elsewhere = mr_core::check::Score { extreme: None, ..s.clone() };
        assert_eq!(Records::default().judge(&lib, &[elsewhere])[0].verdict, Verdict::New);
    }
}

/// A score at an end of a knob's range is recorded with the knob's value there and reads back;
/// one worse than it is said and fails nothing. Recorded at another value (the range has changed)
/// it is no record: the score is new, not worse, and recorded in its place.
#[test]
fn a_score_at_a_knobs_end_is_recorded_with_the_knobs_value() {
    let name = KEPT;
    let lib = stating(changing::library(), name, Loss::Design);
    let (exact, wrong) = (made(name, 10, "", None, Some(4.0)), made(name, 9, "wrong", None, Some(4.0)));
    let mut records = Records::default();
    let judged = records.judge(&lib, std::slice::from_ref(&exact));
    records.take(&judged);
    let mut records = Records::parse(&records.text()).unwrap();
    assert_eq!(records.scores[&key(&exact)][0].at, Some(4.0));
    let one = |records: &Records, s: &mr_core::check::Score| {
        let mut judged = records.judge(&lib, std::slice::from_ref(s));
        assert!(judged.len() == 1 && failures(&judged).is_empty(), "{judged:?}");
        judged.remove(0)
    };
    assert_eq!(one(&records, &exact).verdict, Verdict::Equal);
    assert!(matches!(one(&records, &wrong).verdict, Verdict::Worse(_)));
    let moved = mr_core::check::Score { extreme: Some(8.0), ..wrong };
    let new = one(&records, &moved);
    assert_eq!((&new.verdict, &new.was), (&Verdict::New, &None));
    records.take(&[new]);
    assert_eq!(records.scores[&key(&moved)][0].at, Some(8.0));
}

/// What remains changed where a part was withheld fails, against a record equal to it or none.
#[test]
fn what_remains_changed_where_a_part_was_withheld_fails() {
    let name = KEPT;
    let lib = changing::library();
    let mut s = made(name, 10, "", None, None);
    let mut records = Records::default();
    records.scores.insert(key(&s), mr_core::guard::recorded(s.outcome.as_ref().unwrap()));
    assert!(failures(&records.judge(&lib, std::slice::from_ref(&s))).is_empty());
    if let Ok(i) = &mut s.outcome {
        i.withheld.push("out differs where out gives no planted: seed 1, frame 1, element 0".into());
    }
    for r in [records, Records::default()] {
        let j = r.judge(&lib, std::slice::from_ref(&s));
        assert!(matches!(&j[0].verdict, Verdict::Failed(why) if why.contains("gives no planted")), "{j:?}");
    }
}

/// A walk checked in WGSL reads an open volume, which only code on the GPU can give: no
/// reference of a node type giving volumes has such code, so the volume type's generator (a
/// technique's own declaration) feeds it there; nothing of the walk's check on the GPU fails
/// for want of a provider (before, every one did: no way of feeding its inputs met).
#[test]
fn an_open_type_read_on_the_gpu_is_fed_by_its_generator() {
    let lib = changing::library();
    let scores = check(&lib, "dda", &sampling());
    let on_gpu: Vec<_> = scores.iter().filter(|s| s.placement.starts_with("wgsl")).collect();
    assert!(!on_gpu.is_empty(), "dda has a WGSL placement");
    for s in &on_gpu {
        match &s.outcome {
            Ok(i) => assert!(i.fed.iter().flatten().any(|p| p.starts_with("dense_volume")), "{}: {:?}", key(s), i.fed),
            Err(e) => assert!(e.unreachable, "{}: {}", key(s), e.why),
        }
    }
}

/// A walk choosing its code by optional functions of its volume, where every provider of the
/// check offers them (in WGSL the volume's generator alone feeds it, offering `empty`), is
/// also run on that volume with them hidden: what it does where no provider offers them is
/// checked, counted into that way's score (no key of its own). Before, it was met only where a
/// provider offering none happened to feed it.
#[test]
fn an_input_choosing_by_optional_functions_is_also_fed_offering_none() {
    let lib = changing::library();
    let scores = check(&lib, "dda", &sampling());
    let on_gpu: Vec<_> = scores.iter().filter(|s| s.placement.starts_with("wgsl") && s.outcome.is_ok()).collect();
    if on_gpu.is_empty() {
        println!("no GPU reached: nothing to judge");
        return;
    }
    let hidden = |s: &&&mr_core::check::Score| s.outcome.as_ref().is_ok_and(|i| i.fed.iter().flatten().any(|p| p == "volume: offering none"));
    assert!(on_gpu.iter().all(|s| hidden(&s)), "{:#?}", on_gpu.iter().map(|s| (key(s), s.outcome.as_ref().map(|i| i.fed.clone()))).collect::<Vec<_>>());
    assert!(on_gpu.iter().all(|s| s.variant.iter().all(|v| !v.contains("offers no empty"))), "a key of its own");
}

/// An input whose reference's corner case is exercised by values made inside a region, where
/// every way making them has a node without code at the placement (a join's two queries over
/// crowded meshes in WGSL: the meshes' references have none), is said not fed inside it there,
/// beside the scores without it, and no key inside it is made. Before, that key failed.
#[test]
fn an_input_made_inside_a_region_only_by_ways_without_code_is_said_unfed() {
    let lib = changing::library();
    let scores = check(&lib, "query_join", &sampling());
    let on_gpu: Vec<_> = scores.iter().filter(|s| s.placement.starts_with("wgsl")).collect();
    assert!(on_gpu.iter().all(|s| s.regions.is_empty()), "{:?}", on_gpu.iter().map(|s| key(s)).collect::<Vec<_>>());
    for s in on_gpu.iter().filter(|s| s.outcome.is_ok()) {
        assert_eq!(s.unfed, [("first", "crowded"), ("second", "crowded")], "{}", key(s));
    }
    let on_cpu: Vec<_> = scores.iter().filter(|s| s.placement.starts_with("scalar")).collect();
    assert!(on_cpu.iter().any(|s| !s.regions.is_empty()) && on_cpu.iter().all(|s| s.unfed.is_empty()), "on the CPU fed inside it");
    assert!(scores.iter().all(|s| s.outcome.as_ref().is_ok() || s.outcome.as_ref().is_err_and(|e| e.unreachable)), "none fails");
}
