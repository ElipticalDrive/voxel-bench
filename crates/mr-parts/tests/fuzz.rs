//! Fuzzing the node checks (`mr_core::fuzz`): scores judged against the distribution recorded
//! for their key. A technique recorded exact and planted wrong only for what one seed beyond the
//! fixed ones makes is found by a bounded fuzz run and replays by its seed alone; one planted
//! lossy by an amount varying with the seed runs round after round with no finding, and made
//! worse is found by the rank test; a single score below everything recorded and a new kind of
//! difference at one seed are reported, the kind at many seeds is a finding; a seed counts once;
//! a run started again continues. Records, findings and distributions here are made in the test's
//! own directory, never the repository's. Names no component: the technique is found by its type
//! and functions.
use std::collections::BTreeSet;
use std::path::PathBuf;

use mr_core::check::{Sampling, check, has_reference};
use mr_core::fuzz::scores::{Distributions, histogram, quantile, ranges, seeds};
use mr_core::fuzz::{self, Fuzz, Fuzzed, LEVEL, Limit, Replayed, Set, first_seed};
use mr_core::guard::{Checked, Kind, Output, Records, failures};
use mr_core::{Component, Domain, KnobDecl, Library};
use mr_parts::planted::Dropping;

/// Whether the call of the state update is dropped: the check's seed, and how many calls came
/// before it.
type Drops = fn(u32, usize) -> bool;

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
            if mr_core::meta::meaning(lib, &c) != Some(mr_core::Meaning::Compared) || !has_reference(lib, &c) || !c.functions.iter().all(native) {
                return None;
            }
            let f = c.functions.iter().position(|f| matches!(f.domain, Domain::Once) && f.writes_state() && f.writes.len() == 1 && f.chooses.is_none())?;
            Some((*name, f))
        })
        .expect("a technique with a state update to plant something in")
}

/// The library with technique `name` replaced, under its own name, by one taking the check's
/// seed (a knob `seed`, which every check sets) and dropping the state updates `drops` says.
fn planted(name: &'static str, function: usize, drops: Drops) -> Library {
    let mut lib = mr_parts::library();
    for (n, make) in lib.components.iter_mut() {
        if *n == name {
            let original = make.clone();
            *make = mr_core::component_maker(move || {
                let c = original();
                let new = c.new.clone();
                let mut knobs = c.knobs.clone();
                if !knobs.iter().any(|k| k.name == "seed") {
                    knobs.push(KnobDecl { name: "seed", doc: "the check's seed", ..Default::default() });
                }
                Component {
                    knobs,
                    new: mr_core::node_maker(move |k| {
                        let seed = k.get("seed") as u32;
                        let mut calls = 0;
                        Box::new(Dropping {
                            inner: new(k),
                            drop: Box::new(move |f| {
                                calls += (f == function) as usize;
                                f == function && drops(seed, calls - 1)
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

fn fuzz_of<'a>(lib: &'a Library, fixed: &'a Records, name: &'static str, dir: &std::path::Path) -> Fuzz<'a> {
    Fuzz {
        lib,
        fixed,
        components: vec![name],
        findings: dir.join("findings"),
        scores: dir.join("scores"),
        seed: None,
        frames: Sampling::default().frames,
        level: LEVEL,
    }
}

fn say(s: &str) {
    println!("{s}");
}

fn rounds(n: u64) -> Limit {
    Limit { rounds: Some(n), seconds: None }
}

/// The planted technique passes the ordinary check against the unbroken one's record, a fuzz
/// run of three rounds finds it at seed [`wrong`] alone (written to the findings file, its key
/// not counted), the finding replays by its seed (still worse planted, not worse unbroken); the
/// unbroken technique fuzzed over the same seeds yields no finding and is counted.
#[test]
fn an_exact_technique_wrong_beyond_the_fixed_seeds_is_found_and_replays() {
    let lib = mr_parts::library();
    let (name, function) = plantable(&lib);
    let records = records(&lib, name);
    let bad = planted(name, function, |seed, before| seed == wrong() && before >= 1);
    let ordinary = records.judge(&check(&bad, name, &Sampling::default()));
    assert!(failures(&ordinary).is_empty(), "the planted technique fails the ordinary check: {:?}", failures(&ordinary));

    let d = dir("found");
    let ran = fuzz::run(&fuzz_of(&bad, &records, name, &d), rounds(3), &mut say).unwrap();
    assert_eq!(ran.rounds.iter().map(|r| r.1).collect::<Vec<_>>(), vec![first_seed(), first_seed() + 1, first_seed() + 2]);
    assert!(!ran.findings.is_empty(), "the planted {name} was not found");
    assert!(ran.findings.iter().all(|f| f.seeds == BTreeSet::from([wrong()]) && f.component == name), "{:?}", ran.findings);
    let kept = fuzz::findings(&d.join("findings")).unwrap();
    assert_eq!(kept, ran.findings, "the file does not hold what was found");
    for f in &kept {
        assert!(f.key.starts_with(&format!("{name} vs ")) && !f.recorded.is_empty() && !f.now.is_empty() && f.why.contains("recorded exact"), "{f}");
    }
    let record = Distributions::load(&d.join("scores")).unwrap();
    assert!(kept.iter().all(|f| !record.keys.contains_key(&f.key)), "a key found worse was counted");
    let again = fuzz::replay(&bad, &record, &records, &kept, LEVEL);
    assert!(again.iter().all(|r| matches!(r, Replayed::Worse(_))), "{again:?}");
    let fixed = fuzz::replay(&lib, &record, &records, &kept, LEVEL);
    assert!(fixed.iter().all(|r| matches!(r, Replayed::NotWorse(_))), "{fixed:?}");

    let d = dir("unbroken");
    let ran = fuzz::run(&fuzz_of(&lib, &records, name, &d), rounds(3), &mut say).unwrap();
    assert_eq!(ran.rounds.len(), 3);
    assert!(ran.findings.is_empty(), "the unbroken {name} yields findings: {:?}", ran.findings);
    assert!(fuzz::findings(&d.join("findings")).unwrap().is_empty());
    let record = Distributions::load(&d.join("scores")).unwrap();
    assert!(!record.keys.is_empty() && record.keys.keys().all(|k| record.outputs(k).iter().all(|(_, m)| m.seeds.len() == 3)));
}

/// A technique lossy by an amount varying with the seed, run again and again: never a finding,
/// though its scores differ; the same made worse: found by the rank test, its keys not counted,
/// the finding replaying (not worse once mended); the seeds fuzzed again count once.
#[test]
fn a_lossy_technique_is_judged_by_its_distribution() {
    let lib = mr_parts::library();
    let (name, function) = plantable(&lib);
    // Lossy at some seeds more than at others (a fixed mix of the seed's bits).
    let lossy: Drops = |seed, before| before > (seed.wrapping_mul(0x9e37_79b1) >> 30) as usize;
    let bad = planted(name, function, lossy);
    let records = records(&bad, name);
    let d = dir("lossy");
    for _ in 0..4 {
        let ran = fuzz::run(&fuzz_of(&bad, &records, name, &d), rounds(16), &mut say).unwrap();
        assert!(ran.findings.is_empty(), "a lossy technique unchanged yields findings: {:?}", ran.findings);
        assert!(ran.replaced.is_empty(), "a set neither better nor worse replaced: {:?}", ran.replaced);
    }
    let path = d.join("scores");
    let record = Distributions::load(&path).unwrap();
    let varied = record.keys.keys().flat_map(|k| record.outputs(k)).filter(|(_, m)| m.scores.len() > 1 && m.seeds.len() == 64).count();
    assert!(varied > 0, "the planted technique's scores do not vary with the seed");

    // Seeds fuzzed again count once.
    let again = Fuzz { seed: Some(first_seed()), ..fuzz_of(&bad, &records, name, &d) };
    let ran = fuzz::run(&again, rounds(2), &mut say).unwrap();
    assert!(ran.findings.is_empty() && ran.reported.iter().any(|r| r.ends_with("no new scores")), "{:?}", ran.reported);
    assert_eq!(Distributions::load(&path).unwrap(), record);

    let worse = planted(name, function, |_, before| before >= 1);
    let ran = fuzz::run(&fuzz_of(&worse, &records, name, &d), rounds(16), &mut say).unwrap();
    assert!(ran.findings.iter().any(|f| f.why.contains("lower scores than recorded")), "made worse and not found: {:?}", ran.findings);
    assert!(ran.findings.iter().all(|f| f.seeds.len() == 16));
    let after = Distributions::load(&path).unwrap();
    assert!(ran.findings.iter().all(|f| after.keys[&f.key] == record.keys[&f.key]), "a set found worse was counted");
    let kept = fuzz::findings(&d.join("findings")).unwrap();
    let replayed = fuzz::replay(&worse, &after, &records, &kept, LEVEL);
    assert!(replayed.iter().all(|r| matches!(r, Replayed::Worse(_))), "{replayed:?}");
    let mended = planted(name, function, lossy);
    let replayed = fuzz::replay(&mended, &after, &records, &kept, LEVEL);
    assert!(replayed.iter().all(|r| matches!(r, Replayed::NotWorse(_))), "{replayed:?}");
}

/// A technique made better is found better and its recorded distribution is replaced (the file
/// then holds only the new seeds' scores of that output); the first technique's scores again are
/// a finding, where against the record as it was they are none.
#[test]
fn a_better_technique_replaces_the_recorded_distribution() {
    let lib = mr_parts::library();
    let (name, function) = plantable(&lib);
    let lossy: Drops = |seed, before| before > (seed.wrapping_mul(0x9e37_79b1) >> 30) as usize;
    let bad = planted(name, function, lossy);
    let records = records(&bad, name);
    let d = dir("better");
    let path = d.join("scores");
    for _ in 0..4 {
        fuzz::run(&fuzz_of(&bad, &records, name, &d), rounds(16), &mut say).unwrap();
    }
    let old = Distributions::load(&path).unwrap();
    let control = dir("better-control");
    old.save(&control.join("scores"), None).unwrap();

    let mended = planted(name, function, |_, _| false);
    let ran = fuzz::run(&fuzz_of(&mended, &records, name, &d), rounds(64), &mut say).unwrap();
    assert!(ran.findings.is_empty(), "{:?}", ran.findings);
    assert!(!ran.replaced.is_empty(), "made better and not found: {:?}", ran.reported);
    let new = Distributions::load(&path).unwrap();
    let new_seeds: BTreeSet<u32> = (first_seed() + 64..first_seed() + 128).collect();
    for r in &ran.replaced {
        let m = new.measure(&r.key, &r.output, "equal").unwrap();
        assert_eq!(m.seeds, new_seeds, "{r}");
        assert!(m.values().iter().all(|v| *v == 1.0), "{r}");
        assert!(new.keys[&r.key].keys().all(|(o, m)| *o != r.output || m == "equal"), "a kind stayed: {r}");
        assert!(r.recorded != r.now && r.seeds == new_seeds && r.chance > 0.0);
    }
    assert_eq!(new.next, old.next.iter().map(|(c, n)| (c.clone(), n + 64)).collect(), "the next seed moved");

    // The first technique's scores again, at seeds beyond: worse than what replaced the old ones,
    // none against the record as it was.
    // (The planted technique is one global: plant the first again.)
    let bad = planted(name, function, lossy);
    let again = |scores: &PathBuf, findings: &str| {
        let f = Fuzz { findings: scores.with_file_name(findings), seed: Some(first_seed() + 200), ..fuzz_of(&bad, &records, name, scores.parent().unwrap()) };
        fuzz::run(&f, rounds(64), &mut say).unwrap()
    };
    let fell = again(&path, "fell.txt");
    assert!(ran.replaced.iter().any(|r| fell.findings.iter().any(|f| f.key == r.key && f.why.contains("lower scores than recorded"))), "a fall back not found: {:?}", fell.findings);
    let control = again(&control.join("scores"), "fell.txt");
    assert!(control.findings.is_empty(), "{:?}", control.findings);
}

/// One output's score: `equal` of 100, the rest differing in kind `kind`.
fn score(equal: usize, kind: &str) -> Vec<Output> {
    let kinds = if equal < 100 { vec![Kind { name: kind.into(), count: 100 - equal, steps: None }] } else { vec![] };
    vec![Output { name: "out".into(), equal, total: 100, kinds }]
}

/// The scores of key `k` at seeds from `first`.
fn set(first: u32, scores: impl IntoIterator<Item = Vec<Output>>) -> Set {
    Set::from([("k".to_string(), Fuzzed { component: "c".into(), scores: (first..).zip(scores).collect(), fed: None })])
}

fn judged(record: &Distributions, set: &Set) -> fuzz::Judgement {
    let j = fuzz::judge(record, &Records::default(), set, &Checked::default(), LEVEL, 4);
    println!("{j:#?}");
    j
}

/// A single score below everything recorded, or with a new kind of difference, is reported with
/// its seed and is no failure (alone, and among others); many are found; too few said so; an
/// exact key fails at any; an output compared no more is found.
#[test]
fn the_judgement_is_the_rules() {
    let mut record = Distributions::default();
    let usual = |i: u32| score(60 + (i as usize * 7) % 20, "off");
    record.take(&set(4, (0..200).map(usual)));
    let said = |j: &fuzz::Judgement, what: &str| j.reported.iter().any(|r| r.contains(what));

    let alone = judged(&record, &set(1000, [score(10, "off")]));
    assert!(alone.findings.is_empty() && said(&alone, "seed 1000") && said(&alone, "below everything recorded") && said(&alone, "too few"));
    let mut one: Vec<_> = (0..20).map(usual).collect();
    one[3] = score(10, "wrong");
    let among = judged(&record, &set(1000, one));
    assert!(among.findings.is_empty() && said(&among, "seed 1003") && said(&among, "new kind of difference `wrong`") && !said(&among, "too few"));
    let better = judged(&record, &set(1000, (0..20).map(|_| score(95, "off"))));
    assert!(better.findings.is_empty() && better.better.len() == 1 && better.better[0].output == "out");
    assert!(judged(&record, &set(1000, (0..20).map(|i| score(52 + (i * 7) % 20, "off")))).better.is_empty());
    assert!(judged(&record, &set(1000, (0..20).map(usual))).better.is_empty());
    let mut replaced = record.clone();
    let all = set(1000, (0..20).map(|_| score(100, "")));
    replaced.replace("k", "out", &all["k"], &BTreeSet::new());
    assert_eq!(replaced.measure("k", "out", "equal").unwrap().seeds.len(), 20);
    assert!(replaced.measure("k", "out", "kind off").is_none());

    let worse = judged(&record, &set(1000, (0..20).map(|i| score(52 + (i * 7) % 20, "off"))));
    assert!(worse.findings.len() == 1 && worse.findings[0].why.contains("lower scores"), "{:?}", worse.findings);
    assert_eq!(ranges(&worse.findings[0].seeds), "1000-1019");
    let kind = judged(&record, &set(1000, (0..20).map(|i| score(60 + (i * 7) % 20, "wrong"))));
    assert!(kind.findings.len() == 1 && kind.findings[0].why.contains("`wrong` new kind"), "{:?}", kind.findings);

    let mut few = Distributions::default();
    few.take(&set(4, (0..2).map(usual)));
    let j = judged(&few, &set(1000, [score(1, "off"), score(1, "off")]));
    assert!(j.findings.is_empty() && said(&j, "too few scores to judge (2 new, 2 recorded)"));
    let j = judged(&Distributions::default(), &set(4, [score(1, "off"), score(99, "off")]));
    assert!(j.findings.is_empty() && said(&j, "nothing recorded"));

    let mut exact = Distributions::default();
    exact.take(&set(4, (0..3).map(|_| score(100, ""))));
    let j = judged(&exact, &set(1000, [score(100, ""), score(99, "off"), score(100, "")]));
    assert!(j.findings.len() == 1 && ranges(&j.findings[0].seeds) == "1001", "{:?}", j.findings);
    assert_eq!(fuzz::Finding::parse(&j.findings[0].line()).unwrap(), j.findings[0]);
    let j = judged(&exact, &set(1000, [vec![]]));
    assert!(j.findings.len() == 1 && j.findings[0].why.contains("no longer compared"));

    // A key recorded that a component which ran no longer gives is found; not when it did not
    // run, nor when its score at the key's placement was not checked.
    let keyed = |k: &str, first: u32| Set::from([(k.to_string(), Fuzzed { component: "c".into(), scores: (first..).zip((0..3).map(usual)).collect(), fed: None })]);
    let mut was = Distributions::default();
    was.take(&keyed("c vs r (x; m a)", 4));
    let now = keyed("c vs r (x; m b)", 1000);
    let ran = |unchecked: &[&str]| Checked(std::collections::BTreeMap::from([("c".to_string(), unchecked.iter().map(|s| s.to_string()).collect())]), Default::default());
    let j = fuzz::judge(&was, &Records::default(), &now, &ran(&[]), LEVEL, 4);
    let gone: Vec<_> = j.findings.iter().filter(|f| f.why.contains("gone")).collect();
    assert!(gone.len() == 1 && gone[0].key == "c vs r (x; m a)" && gone[0].component == "c" && ranges(&gone[0].seeds) == "1000-1002", "{:?}", j.findings);
    for checked in [Checked::default(), ran(&["x"]), ran(&["-"])] {
        let j = fuzz::judge(&was, &Records::default(), &now, &checked, LEVEL, 4);
        assert!(!j.findings.iter().any(|f| f.why.contains("gone")), "{checked:?}: {:?}", j.findings);
    }
}

/// The record reads back from its text as it was, a measure not known kept; a seed counts once
/// whatever its score; the summary's quantiles and the histogram are by hand.
#[test]
fn the_record_round_trips_and_counts_a_seed_once() {
    let mut record = Distributions::default();
    record.next.insert("c".into(), 12);
    record.take(&set(4, [score(90, "off"), score(80, "wrong"), score(90, "off"), score(100, "")]));
    let before = record.clone();
    record.take(&set(5, [score(10, "new")]));
    assert_eq!(record, before);
    let text = record.text();
    assert_eq!(Distributions::parse(&text).unwrap(), record);
    assert!(text.contains("\nk\n\tout\tequal\t4-7\n\t\t80/100\t1\n\t\t90/100\t2\n\t\t100/100\t1\n\tout\tkind off\t4,6\n\tout\tkind wrong\t5\n"), "{text}");
    let later = text + "\tout\tfurthest\t9\n\t\t1/2\t1\n";
    let kept = Distributions::parse(&later).unwrap();
    assert!(Distributions::parse(&kept.text()).unwrap() == kept && kept.text().contains("\tfurthest\t9\n\t\t1/2\t1\n"));
    assert!(Distributions::parse("k\n\tout\tequal\t4-7\n\t\t1/2\t1\n").is_err());
    // What fed a key is kept with it, not in it.
    let mut fed = Distributions::default();
    fed.take(&Set::from([("c vs r (x)".to_string(), Fuzzed { component: "c".into(), scores: vec![(4, score(90, ""))], fed: Some("g (wgsl), h".into()) })]));
    assert!(fed.text().contains("\nc vs r (x; fed by g (wgsl), h)\n\tout\tequal\t4\n"), "{}", fed.text());
    assert_eq!(Distributions::parse(&fed.text()).unwrap(), fed);
    // A file per component; written only for the components asked.
    let dir = std::env::temp_dir().join(format!("mr-fuzz-scores-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut both = record.clone();
    both.keys.extend(fed.keys.clone());
    both.fed.extend(fed.fed.clone());
    both.save(&dir, None).unwrap();
    let mut files: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
    files.sort();
    assert_eq!(files, ["c.txt", "k.txt"]);
    assert_eq!(Distributions::load(&dir).unwrap(), both);
    let mut moved = both.clone();
    moved.next.insert("c".into(), 99);
    moved.keys.remove("k");
    moved.save(&dir, Some(&["c"])).unwrap();
    let loaded = Distributions::load(&dir).unwrap();
    assert!(loaded.next["c"] == 99 && loaded.keys.contains_key("k"), "k not asked, not written");
    std::fs::write(dir.join("k.txt"), "next\tc\t5\n").unwrap();
    assert!(Distributions::load(&dir).unwrap_err().contains("another component"));
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(ranges(&seeds("4-6,9,11-12").unwrap()), "4-6,9,11-12");

    assert_eq!([0.0, 0.5, 0.95, 1.0].map(|q| quantile(&[0.0, 1.0, 2.0, 3.0], q)), [0.0, 1.5, 0.95 * 3.0, 3.0]);
    let h = histogram(record.measure("k", "out", "equal").unwrap());
    let rows: Vec<Vec<&str>> = h.lines().map(|l| l.split_whitespace().collect()).collect();
    assert_eq!(rows.iter().map(|r| (r[0], r[3], r[4].len())).collect::<Vec<_>>(), [("80.000", "1", 25), ("90.000", "2", 50), ("100.000", "1", 25)]);
    let mut many = Distributions::default();
    many.take(&set(4, (0..99).map(|i| score(i, "off"))));
    let h = histogram(many.measure("k", "out", "equal").unwrap());
    assert_eq!(h.lines().map(|l| l.split_whitespace().nth(2).unwrap().parse::<u64>().unwrap()).sum::<u64>(), 99);
}

/// A run of two rounds started again checks the next seeds, not the same ones;
/// a seed given starts there.
#[test]
fn a_run_started_again_continues() {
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
    let record = Distributions::load(&d.join("scores")).unwrap();
    assert_eq!(record.next.get(name), Some(&(first_seed() + 4)));
    let given = fuzz::run(&Fuzz { seed: Some(100), ..fuzz_of(&lib, &records, name, &d) }, Limit { rounds: Some(1), seconds: None }, &mut say).unwrap();
    assert_eq!(seeds(&given), vec![100]);
    // A time limit already reached: no round.
    let none = fuzz::run(&fuzz_of(&lib, &records, name, &d), Limit { rounds: None, seconds: Some(0.0) }, &mut say).unwrap();
    assert!(none.rounds.is_empty());
    // No limit: nothing would ever be judged.
    assert!(fuzz::run(&fuzz_of(&lib, &records, name, &d), Limit::default(), &mut say).is_err());
}

/// A component is tried only at what it declares: where its functions' APIs differ (the state
/// update on one API, the open function on another), no round is not checked for lacking code
/// at a placement the open function has none for.
#[test]
fn a_component_is_tried_only_where_its_open_functions_have_code() {
    let lib = mr_parts::library();
    let mixed: Vec<&'static str> = fuzz::checked(&lib)
        .into_iter()
        .filter(|n| {
            let c = lib.component(n).unwrap();
            c.functions.iter().any(|f| c.functions.iter().any(|g| f.apis.iter().any(|a| !g.apis.contains(a))))
        })
        .collect();
    assert!(!mixed.is_empty());
    for name in mixed {
        let sampling = Sampling { seeds: vec![first_seed()], ..Sampling::default() };
        for s in check(&lib, name, &sampling) {
            if let Err(e) = &s.outcome {
                assert!(!e.why.contains("has no `"), "{name}: {e}");
            }
        }
    }
}

/// Planted: a technique whose code for an API not native does not build
/// ([`mr_testing::unbuildable`]): a fuzz run of one round has a finding of each of its keys there,
/// failed with the compiler's words at its seed, never a score not checked; mended, none.
/// Where that API's device cannot be opened its scores there are not checked, said so.
#[test]
fn a_technique_whose_code_does_not_build_is_a_finding() {
    let lib = mr_parts::library();
    let (name, api, broken, mended) = mr_testing::unbuildable(&lib);
    let records = records(&lib, name);
    let there = format!("({api} on ");
    let ran = fuzz::run(&fuzz_of(&broken, &records, name, &dir("unbuildable")), rounds(1), &mut say).unwrap();
    if ran.findings.is_empty() && ran.unchecked.iter().any(|u| u.contains(&there)) {
        return eprintln!("SKIPPED: {api} cannot be reached here");
    }
    assert!(ran.unchecked.is_empty(), "{:?}", ran.unchecked);
    assert!(!ran.findings.is_empty(), "the unbuildable {name} was not found");
    let failed = |f: &fuzz::Finding| f.why.starts_with("failed: ") && f.why.contains("this is not") && f.key.contains(&there);
    assert!(ran.findings.iter().all(|f| failed(f) && f.seeds == BTreeSet::from([first_seed()])), "{:#?}", ran.findings);
    let ran = fuzz::run(&fuzz_of(&mended, &records, name, &dir("mended")), rounds(1), &mut say).unwrap();
    assert!(ran.findings.is_empty() && ran.unchecked.is_empty(), "{:?} {:?}", ran.findings, ran.unchecked);
}

/// Planted: a technique whose code offers no placement ([`mr_testing::unplaceable`]): a fuzz run
/// of one round has a finding of its check, failed saying why, and no key unchecked.
#[test]
fn a_technique_offering_no_placement_is_a_finding() {
    let lib = mr_parts::library();
    let (name, planted) = mr_testing::unplaceable(&lib);
    let records = records(&lib, name);
    let ran = fuzz::run(&fuzz_of(&planted, &records, name, &dir("unplaceable")), rounds(1), &mut say).unwrap();
    assert!(ran.unchecked.is_empty(), "{:?}", ran.unchecked);
    let failed = |f: &fuzz::Finding| f.why.starts_with("failed: ") && f.why.contains("offers no placement");
    assert!(ran.findings.iter().any(failed), "{:#?}", ran.findings);
}
