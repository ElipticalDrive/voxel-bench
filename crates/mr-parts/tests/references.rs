//! Every technique of the library against its type's reference (`mr_core::check`), at every
//! placement its code offers, on sampled inputs, once the reference passed its known answers
//! (`mr_core::known`). Names no component: they are found by their types and their meaning to
//! the checks, which their types' metadata forms give (`mr_core::meta`).
use mr_testing::unopened;
use mr_parts::planted::changing::{self, KEPT};
use std::any::{Any, TypeId};
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use mr_core::check::{Sampling, Score, check, has_reference, policies, policy};
use mr_core::known::{Known, trust};
use mr_core::known::Expect;
use mr_core::backend::{Backend, Bind, Buf, Built, Calls, Plan};
use mr_core::{
    Access, Cases, Component, Domain, DynNode, FnDecl, BuiltStructure, Io, Keeps, Library, Mode, Need, Out, Port, Read, Region, Takes,
    Write,
};
use mr_core::{Meaning, MakeComponent, Topology, UnitSpec};
use mr_core::meta::meaning;
use mr_core::structure::NodeSpec;
use mr_testing::{link, node_of, show};

/// The library's references (sources' contracts among them), found by their meaning.
fn references(lib: &Library) -> Vec<&'static str> {
    lib.components().iter().filter(|(_, c)| meaning(lib, &c()) == Some(Meaning::Reference)).map(|(n, _)| *n).collect()
}

/// The library's contracts: the references of source types (`references_of` a source of the
/// library).
fn contracts(lib: &Library) -> Vec<&'static str> {
    let sources: Vec<Component> = lib.components().iter().map(|(_, c)| c()).filter(|c| c.inputs.is_empty()).collect();
    references(lib).into_iter().filter(|n| sources.iter().any(|s| mr_core::check::references_of(lib, s).contains(n))).collect()
}

/// Metadata a planted component of `c`'s ports states to be compared with its type's
/// references: the value of its type's form carrying that meaning (the other fields at their
/// first values).
fn compared(lib: &Library, c: &Component) -> &'static [(&'static str, &'static str)] {
    let (_, t) = mr_core::meta::type_of(lib, c).expect("a declared type");
    let meta: Vec<(&'static str, &'static str)> = t
        .form
        .iter()
        .map(|f| (f.name, f.values.iter().find(|v| v.meaning == Some(Meaning::Compared)).unwrap_or(&f.values[0]).name))
        .collect();
    Box::leak(meta.into_boxed_slice())
}

/// Every reference passes its hand-checked known answers, of which it gives two at least
/// ([`mr_core::known::trust_reference`], the rule every check applies); one with fewer is
/// untrusted, a failure of the library.
#[test]
fn every_reference_passes_its_known_answers() {
    let lib = mr_parts::library();
    let names = references(&lib);
    assert!(!names.is_empty());
    let mut failed = vec![];
    for name in names {
        match mr_core::known::trust_reference(&lib.component(name).unwrap()) {
            Ok(n) => println!("{name}: {n} known answers passed"),
            Err(e) => failed.push(format!("{name} is untrusted: {e}")),
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

/// Every other component giving known answers passes them too (they also give the check of
/// state reads its inputs).
#[test]
fn every_component_passes_the_known_answers_it_gives() {
    let lib = mr_parts::library();
    let mut failed = vec![];
    let mut ran = 0;
    for (name, make) in lib.components() {
        let c = make();
        if (c.known)().is_empty() {
            continue;
        }
        ran += 1;
        if let Err(e) = trust(&c) {
            failed.push(format!("{name}: {e}"));
        }
    }
    assert!(ran > 0, "no component gives known answers");
    assert!(failed.is_empty(), "{failed:#?}");
}

/// The known answers of `reference` planted wrong: with `rotate`, its own with each case's expected
/// outputs moved to the next case (its inputs kept, frames paired in order as far as both
/// go), so every case expects what another world gives; without, none.
fn wrong_answers(reference: &Component, rotate: bool) -> Vec<Known> {
    if !rotate {
        return vec![];
    }
    let mut cases = (reference.known)();
    let mut expects: Vec<Vec<_>> = cases.iter_mut().map(|k| k.frames.iter_mut().map(|f| std::mem::take(&mut f.expect)).collect()).collect();
    expects.rotate_left(1);
    for (k, expect) in cases.iter_mut().zip(expects) {
        let n = k.frames.len().min(expect.len());
        k.frames.truncate(n);
        for (f, e) in k.frames.iter_mut().zip(expect) {
            f.expect = e;
        }
    }
    cases
}

/// The order is enforced: a reference whose expected outputs are planted wrong (another
/// case's), or with no known answers, is untrusted, and nothing is scored against it: checking
/// the reference itself, or a technique it judges, gives no score. Planted in every reference at once,
/// one library per way of being wrong, each component checked once.
#[test]
fn an_untrusted_reference_scores_nothing() {
    let lib = mr_parts::library();
    let references = references(&lib);
    assert!(!references.is_empty(), "no reference in the library");
    let judged = |p: &&mr_core::meta::Part| p.meaning == Some(Meaning::Compared) && !policies(&lib, &p.component, None).is_empty();
    let techniques: Vec<&'static str> = lib.made().parts.iter().filter(judged).map(|p| p.name).collect();
    let all = [references.clone(), techniques].concat();
    for rotate in [true, false] {
        let mut planted = lib.clone();
        for (_, make) in planted.components_mut().iter_mut().filter(|(n, _)| references.contains(n)) {
            let own = make();
            let right = own.clone();
            let wrong = Component { known: mr_core::known_maker(move || wrong_answers(&right, rotate)), ..own };
            *make = mr_core::component_maker(move || wrong.clone());
        }
        for name in &references {
            let e = trust(&planted.component(name).unwrap()).expect_err(&format!("{name}'s planted answers (rotated: {rotate}) passed"));
            println!("{name} (rotated: {rotate}): {e}");
        }
        for (c, scores) in all.iter().zip(mr_core::check::each_at_once(&all, |c| check(&planted, c, &Sampling::default()))) {
            assert!(
                !scores.is_empty() && scores.iter().all(|s| s.outcome.as_ref().is_err_and(|e| e.why.contains("untrusted"))),
                "{c} was scored against an untrusted reference: {:?}",
                scores.iter().map(ToString::to_string).collect::<Vec<_>>()
            );
        }
    }
}

/// Every technique with a reference of its type is scored at one placement at least, and at
/// every other unless what it needs cannot be reached here (a device that cannot be opened or
/// lacks a capability the code declares: a refusal or a failed run of any other kind fails);
/// scores are printed, not graded, and guarded: one worse than the last recorded for its key
/// (`records/node-scores/`, written only by `multirenderer scores record`) is said, out of the
/// test ([`mr_core::guard::tell_worse`]), and fails nothing; one comparing less fails, and a
/// component recorded that gives no score at all fails; keys without a record are listed.
/// Every component [`mr_core::check::checked`] lists is scored somewhere. A technique no reference covers fails; what states itself
/// unchecked is listed.
#[test]
fn every_technique_scores_against_its_reference() {
    let lib = mr_parts::library();
    let made = lib.components_made();
    let (scores, uncovered, ran) = mr_core::check::check_all_of(&lib, &Sampling::default(), true);
    let whole = mr_core::check::part().is_none();
    let made = lib.components_made() - made;
    for s in &scores {
        println!("{s}");
    }
    let components = lib.components().len();
    println!("check_all made {made} component declarations ({components} components)");
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(mr_core::guard::NODE_SCORES);
    let records = mr_core::guard::Records::load(&path).unwrap();
    // A share judges what it ran: the records of the components of the others' slices stay.
    let judged = if whole { records.judge_whole(&lib, &scores) } else { records.judge_of(&lib, &scores, &ran) };
    for j in judged.iter().filter(|j| !matches!(j.verdict, mr_core::guard::Verdict::Equal)) {
        println!("guard: {j}");
    }
    mr_core::guard::tell_worse(&judged);
    let failed: Vec<String> = scores.iter().filter(|s| s.outcome.as_ref().is_err_and(|e| !e.unreachable)).map(ToString::to_string).collect();
    assert!(failed.is_empty(), "checks refused or failed for more than what cannot be reached here:\n{}", failed.join("\n"));
    let failed = mr_core::guard::failures(&judged);
    assert!(failed.is_empty(), "scores failed, gone or comparing less than recorded:\n{}", failed.join("\n"));
    assert!(!scores.is_empty() || ran.is_empty());
    let lib = mr_parts::library();
    assert_eq!(uncovered, mr_core::check::unreferenced(&lib));
    println!("stated unchecked (their metadata carries no meaning to the checks): {:?}", mr_core::check::unchecked(&lib));
    assert!(uncovered.is_empty(), "techniques no reference of their type covers (to be compared, or stated unchecked): {uncovered:?}");
    // The rules of one component ([`its_rules`]), for each component scored or checked.
    let checked = mr_core::check::checked(&lib);
    let mut names: Vec<&str> = scores.iter().map(|s| s.component.as_str()).chain(checked.iter().copied().filter(|n| ran.contains(n))).collect();
    names.sort_unstable();
    names.dedup();
    let (mut modes, mut stated, mut broken) = (0, 0, vec![]);
    for name in names {
        match its_rules(&lib, &checked, name, &scores) {
            Ok((m, s)) => (modes, stated) = (modes + m, stated + s),
            Err(e) => broken.extend(e),
        }
    }
    assert!(broken.is_empty(), "{}", broken.join("\n"));
    // Across the library: a share's slice may hold no knob with modes, so the whole run asserts
    // this at once and CI's shares report it for `scripts/check.py counts` to sum.
    mr_core::check::whole_count("every_technique: knob modes tried", modes);
    mr_core::check::whole_count("every_technique: technique stating a case scored on made values", stated);
}

/// The rules the scores of the whole run (`scores`) are held to for one component `name`, from
/// this one place for the whole run and for one component alone
/// ([`the_components_mr_check_one_names`]): what [`mr_core::check::checked`] lists is scored
/// somewhere, not only refused; every declared mode of every knob of it is tried, and the score
/// names it (but a corner case the component covers: never swept, its modes its known answers'); a reference against itself is 100 % wherever it runs ([`matches_itself`]); on values
/// made inside the regions a reference states for a corner case, a technique compared with that
/// reference is scored (what it answers there otherwise than it states is measured and said,
/// [`Score::otherwise`], and breaks no rule). (That the
/// values made meet the case: values_made_for_a_case_meet_it.) The modes tried and the scores on
/// made values of a case stated, or what broke a rule.
fn its_rules(lib: &Library, checked: &[&str], name: &str, scores: &[Score]) -> Result<(usize, usize), Vec<String>> {
    let c = lib.component(name).unwrap();
    let of: Vec<&Score> = scores.iter().filter(|s| s.component == name).collect();
    let mut broken = vec![];
    let said = || of.iter().map(ToString::to_string).collect::<Vec<_>>();
    if checked.contains(&name) && !of.iter().any(|s| s.outcome.is_ok()) {
        broken.push(format!("{name} was not scored anywhere: {:?}", said()));
    }
    let mut modes = 0;
    let decided = |knob: &str| c.cases.covers.iter().any(|d| d.knob == knob);
    for k in c.knobs.iter().filter(|k| !decided(k.name)) {
        for m in k.modes {
            modes += 1;
            if !of.iter().any(|s| s.modes.contains(&(k.name, m.name)) && s.to_string().contains(&format!("{} {}", k.name, m.name))) {
                broken.push(format!("{name}: knob {} mode {} was not tried", k.name, m.name));
            }
        }
    }
    if meaning(lib, &c) == Some(Meaning::Reference) {
        broken.extend(of.iter().filter(|s| s.reference == name).filter_map(|s| matches_itself(s).err()));
    }
    let mut stated = 0;
    if meaning(lib, &c) == Some(Meaning::Compared) {
        let mut against: Vec<&str> = of.iter().map(|s| s.reference.as_str()).collect();
        against.dedup();
        for reference in against {
            let Some(r) = lib.component(reference) else { continue };
            for case in r.cases.covers.iter().filter(|d| !d.case.made.is_empty()) {
                let on_made = |s: &&&Score| s.reference == reference && s.made == Some(case.case.name);
                let states = |s: &&&Score| s.outcome.is_ok() && s.cases.iter().any(|(c, _)| *c == case.case.name);
                stated += of.iter().filter(on_made).filter(states).count();
                if !of.iter().filter(on_made).any(|s| s.outcome.is_ok()) {
                    broken.push(format!("{name}: not scored on made {}", case.case.name));
                }
            }
        }
    }
    if broken.is_empty() { Ok((modes, stated)) } else { Err(broken) }
}

/// A technique giving another answer to a corner case than the one it states, on values made for
/// that case, breaks no rule: it is said beside the score and with its verdict, naming the case, as
/// a score worse than its record is; stating the answer it gives, nothing is.
#[test]
fn a_case_answered_otherwise_than_stated_is_said_and_fails_nothing() {
    for (stated, other) in [("second", true), ("first", false)] {
        let mut lib = mr_parts::library();
        let mut c = lib.component("query_join").expect("listed");
        assert_eq!((c.cases.keeps[0].case, c.cases.keeps[0].mode), ("join", "first"));
        c.cases.keeps[0].mode = stated;
        lib.components_mut().push(("planted", mr_core::component_maker(move || c.clone())));
        let scores = check(&lib, "planted", &Sampling { seeds: vec![1, 2], frames: 3, ways: 1 });
        let broken = its_rules(&lib, &["planted"], "planted", &scores).err().unwrap_or_default();
        assert!(broken.is_empty(), "{}", broken.join("\n"));
        let said = format!("answers case join otherwise than stated ({stated})");
        assert_eq!(scores.iter().any(|s| s.to_string().contains(&said)), other, "{:?}", scores.iter().map(ToString::to_string).collect::<Vec<_>>());
        assert!(scores.iter().filter(|s| s.otherwise().is_some()).all(|s| s.made == Some("join")));
        let judged = mr_core::guard::Records::default().judge(&lib, &scores);
        assert_eq!(mr_core::guard::failures(&judged), Vec::<String>::new());
        assert_eq!(mr_core::guard::otherwise(&judged).iter().any(|l| l.contains(&said)), other);
    }
}

/// Whether score `s` of a reference against itself is 100 %, having compared something.
fn matches_itself(s: &Score) -> Result<(), String> {
    let ideal = s.outcome.as_ref().map_err(|e| format!("{}: {e}", s.component))?;
    if ideal.total > 0 && ideal.equal == ideal.total { Ok(()) } else { Err(format!("{s}")) }
}

/// The components `MR_CHECK_ONE` names, apart by spaces (`scripts/check.py one NAME...`): what
/// the whole run does for every component, for them alone, side by side as it does. The known
/// answers of each pass (if it gives any); each is checked against its reference as
/// [`every_technique_scores_against_its_reference`] checks it (the reference's known answers and
/// the state it reads among it), the scores printed; none fails for more than what cannot be
/// reached here, none compares less than its record and no recorded key of theirs is gone; one
/// worse than its record is said and fails nothing.
/// Each that got a score is said (`scored: NAME`; `scripts/check.py changed` holds these lines
/// against what it asked for). With `MR_CHECK_RECORD` set, these scores are then their records
/// ([`mr_core::guard::Records::record`], refusing them where one failed; one the whole run does not
/// check
/// gets none, said why), each below 100 % of a component stating no loss said (`unstated loss: `;
/// `scripts/check.py component` reads these lines). Ignored by the whole run, which does all of
/// this but record.
#[test]
#[ignore = "run by `scripts/check.py one NAME...`"]
fn the_components_mr_check_one_names() {
    let asked = std::env::var("MR_CHECK_ONE").expect("MR_CHECK_ONE names components");
    let asked: Vec<&str> = asked.split_whitespace().collect();
    let lib = mr_parts::library();
    let unknown: Vec<&str> = asked.iter().copied().filter(|n| lib.component(n).is_none()).collect();
    assert!(!asked.is_empty() && unknown.is_empty(), "no component: {unknown:?} of those named, {asked:?}");
    let (kept, not) = match std::env::var_os("MR_CHECK_RECORD") {
        Some(_) => mr_core::guard::recordable(&lib, &asked),
        None => (vec![], vec![]),
    };
    for n in not {
        println!("{n}");
    }
    // Each with the component whose check checks it: itself, or a probe's technique.
    let mut through: Vec<(&str, &str)> = vec![];
    for &name in &asked {
        let c = lib.component(name).unwrap();
        if !(c.known)().is_empty() {
            let n = trust(&c).unwrap_or_else(|e| panic!("{name}: {e}"));
            println!("{name}: {n} known answers passed");
        }
        // A generator the whole run does not check (its type declares no reference checking it)
        // is held to what a generator promises, decided by its declared meaning alone.
        if meaning(&lib, &c) == Some(Meaning::Generator) && !mr_core::check::checked(&lib).contains(&name) {
            println!("{name}: a generator no reference of its type checks: scoring skipped; held to what a generator promises");
            a_generator_keeps_its_promises(&lib, name);
            continue;
        }
        // A probe has no reference of its type: checked through the first technique whose output
        // its check turns into stored values by this probe.
        let by = through_a_technique(&lib, name);
        if let Some(t) = by {
            println!("{name}: a probe, checked through `{t}`, whose output it probes");
        }
        through.push((name, by.unwrap_or(name)));
    }
    let mut names: Vec<&str> = through.iter().map(|t| t.1).collect();
    names.sort_unstable();
    names.dedup();
    let each = |n: &&str| check(&lib, n, &Sampling::default());
    let scores: Vec<Score> =
        mr_core::check::in_spans(&names, |some| mr_core::check::each_at_once(some, each)).into_iter().flatten().collect();
    for s in &scores {
        println!("{s}");
    }
    for &name in &names {
        if let Some(mark) = mr_core::check::not_fully_tested(&mr_core::check::untested(&lib, name, &lib.component(name).unwrap())) {
            println!("{name}: {mark}");
        }
    }
    for (name, _) in through.iter().filter(|(_, by)| scores.iter().any(|s| s.component == *by && s.outcome.is_ok())) {
        println!("scored: {name}");
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(mr_core::guard::NODE_SCORES);
    let mut records = mr_core::guard::Records::load(&path).unwrap();
    let judged = records.judge_of(&lib, &scores, &names);
    for j in &judged {
        println!("guard: {j}");
    }
    mr_core::guard::tell_worse(&judged);
    let failed: Vec<String> = scores.iter().filter(|s| s.outcome.as_ref().is_err_and(|e| !e.unreachable)).map(ToString::to_string).collect();
    assert!(failed.is_empty(), "checks refused or failed for more than what cannot be reached here:\n{}", failed.join("\n"));
    let failed = mr_core::guard::failures(&judged);
    assert!(failed.is_empty(), "scores failed, gone or comparing less than recorded:\n{}", failed.join("\n"));
    let checked = mr_core::check::checked(&lib);
    let broken: Vec<String> = names.iter().filter_map(|n| its_rules(&lib, &checked, n, &scores).err()).flatten().collect();
    assert!(broken.is_empty(), "{}", broken.join("\n"));
    if !kept.is_empty() {
        for u in mr_core::guard::unstated(&lib, &judged) {
            println!("{u}");
        }
        records.record(&judged, &path, Some(&kept)).unwrap_or_else(|e| panic!("{e}"));
    }
}

/// What a generator no reference checks promises, for [`the_components_mr_check_one_names`]:
/// each stored output runs natively and gives the same three frames when made again (the same
/// seed: its knobs at their defaults), and on every GPU API its code offers what it gives
/// natively ([`stored_differing`]). An output of open functions is skipped, saying so.
fn a_generator_keeps_its_promises(lib: &Library, name: &str) {
    let c = lib.component(name).expect("a component");
    for o in c.outputs.iter() {
        if o.stored_form().is_none() {
            println!("{name}.{}: no stored values: skipped (read only through its readers' checks)", o.name);
            continue;
        }
        let frames = || stored_frames(lib, name, o.name, None).expect("natively");
        let (first, again) = (frames(), frames());
        let alike = first.iter().zip(&again).all(|((x, _), (y, _))| x == y);
        assert!(alike, "{name}.{}: made again with the same knobs, it gives otherwise", o.name);
        println!("{name}.{}: runs natively; three frames alike when made again", o.name);
    }
    let on_both: Vec<_> = stored_on_both(lib).into_iter().filter(|(g, ..)| *g == name).collect();
    if on_both.is_empty() {
        println!("{name}: no stored output with code natively and on the GPU: that comparison skipped");
    }
    for (_, port, apis) in &on_both {
        println!("{name}.{port}: compared natively and in {}", apis.join(", "));
    }
    let differing = stored_differing(lib, on_both);
    assert!(differing.is_empty(), "{differing:#?}");
}

/// Where `name` is a probe: the library's first technique with an output its check probes by
/// `name` (the probe stating an input of the output's type, as the check picks it:
/// [`mr_core::check::probe_of`]). None for any other part; a probe no technique's check draws on panics.
fn through_a_technique(lib: &Library, name: &str) -> Option<&'static str> {
    let made = lib.made();
    made.parts.iter().find(|p| p.name == name && p.meaning == Some(Meaning::Probe))?;
    let picked = |ty| mr_core::check::probe_of(&made, ty).map(|(p, _)| p.name);
    let t = made.parts.iter().filter(|p| p.meaning == Some(Meaning::Compared)).find(|p| p.component.outputs.iter().any(|o| picked(o.typed()) == Some(name)));
    Some(t.unwrap_or_else(|| panic!("{name}: a probe no technique's check draws on: nothing checks it")).name)
}

/// The type of the library's first technique with inputs, its form allowing one more value in
/// every field but a subtype (which lists none), carrying no meaning to the checks.
fn allowing_unchecked() -> mr_core::NodeType {
    let lib = mr_parts::library();
    let made = lib.made();
    let p = made.parts.iter().find(|p| p.meaning == Some(Meaning::Compared) && !p.component.inputs.is_empty()).expect("a technique with inputs");
    let mut t = made.types[p.ty.expect("typed")].1.clone();
    let none = mr_core::MetaValue { name: "unchecked", meaning: None };
    let form: Vec<mr_core::MetaField> =
        t.form.iter().map(|f| if f.subtype { *f } else { mr_core::MetaField { values: Box::leak([f.values, &[none]].concat().into_boxed_slice()), ..*f } }).collect();
    t.form = Box::leak(form.into_boxed_slice());
    t
}

/// Planted: a technique's type without its references, and a copy of the technique stating a
/// value of its type's form that carries no meaning. The techniques are found unreferenced
/// (what [`every_technique_scores_against_its_reference`] fails on), the copy stated unchecked.
#[test]
fn a_technique_no_reference_covers_is_found_unless_stated_unchecked() {
    let lib = mr_parts::library();
    assert!(mr_core::check::unreferenced(&lib).is_empty());
    let made = lib.made();
    let p = made.parts.iter().find(|p| p.meaning == Some(Meaning::Compared) && !p.component.inputs.is_empty()).unwrap();
    let ty = made.type_name(p).unwrap();
    let of = |m| made.of_type(ty).filter(move |q| q.meaning == Some(m)).map(|q| q.name).collect::<Vec<_>>();
    let (references, techniques) = (of(Meaning::Reference), of(Meaning::Compared));
    let mut planted = lib.clone();
    planted.components_mut().retain(|(n, _)| !references.contains(n));
    planted.types_mut().iter_mut().find(|(n, _)| *n == ty).unwrap().1 = allowing_unchecked;
    let c = p.component.clone();
    let meta: &'static [(&'static str, &'static str)] = Box::leak(c.meta.iter().map(|(f, _)| (*f, "unchecked")).collect::<Vec<_>>().into_boxed_slice());
    planted.components_mut().push(("stated_unchecked", mr_core::component_maker(move || Component { meta, ..c.clone() })));
    let unreferenced = mr_core::check::unreferenced(&planted);
    println!("{ty} without its references {references:?}: unreferenced {unreferenced:?}");
    assert_eq!(unreferenced, techniques);
    assert_eq!(mr_core::meta::refusal(&planted, "stated_unchecked", &planted.component("stated_unchecked").unwrap()), None);
    assert!(mr_core::check::unchecked(&planted).contains(&"stated_unchecked"));
    assert!(!mr_core::check::unchecked(&lib).contains(&"stated_unchecked"));
}

/// Every input of the library is of a type listing a generator giving it, and every name listed
/// is a generator of the library; a type listing none, and a name that is none, are refused by
/// name.
#[test]
fn every_type_read_lists_what_feeds_it() {
    let mut lib = mr_parts::library();
    assert_eq!(mr_core::meta::unfed(&lib), Vec::<String>::new());
    let name = lib.components().iter().find(|(_, m)| !m().inputs.is_empty()).expect("a component reading").0;
    for (list, n) in [(&[][..], 1), (&["nowhere"][..], 2)] {
        let mut c = lib.component(name).unwrap();
        c.inputs[0].generators = list;
        lib.components_mut().iter_mut().find(|(n, _)| *n == name).unwrap().1 = mr_core::component_maker(move || c.clone());
        let refused = mr_core::meta::unfed(&lib);
        assert_eq!(refused.len(), n, "{refused:?}");
        assert!(refused[n - 1].contains(&format!("`{name}`")) && refused[n - 1].contains("lists no generator giving it"), "{refused:?}");
        assert!(n == 1 || refused[0].contains("lists `nowhere`, which is no generator"), "{refused:?}");
    }
}

/// Planted: a copy of a probe of the library, so that two probe one edge type: each is refused,
/// naming both and the type.
#[test]
fn two_probes_of_one_edge_type_are_refused() {
    let mut lib = mr_parts::library();
    let made = lib.made();
    let probe = made.parts.iter().find(|p| p.meaning == Some(Meaning::Probe)).expect("a probe");
    let make = lib.listed(probe.name).unwrap().1.clone();
    lib.components_mut().push(("planted_probe", make));
    let ty = probe.component.inputs[probe.component.probes.expect("it says which input")].category_name();
    let refused = mr_core::meta::refused(&lib);
    println!("{refused:#?}");
    let named = |why: &String| [probe.name, "planted_probe", ty.as_str()].iter().all(|n| why.contains(&format!("`{n}`")));
    assert!(refused.len() == 2 && refused.iter().all(named), "{refused:#?}");
}

/// Planted ([`mr_testing::formless`]): a node type left with its empty form and a component of it
/// are refused, in words naming both, and the component is not listed unchecked; with the form
/// stated (a value carrying a meaning, one carrying none), the component stating the latter is
/// not refused, and is listed unchecked.
#[test]
fn a_type_whose_form_offers_no_meaning_is_refused() {
    let lib = mr_parts::library();
    assert!(mr_core::meta::refused(&lib).is_empty(), "{:?}", mr_core::meta::refused(&lib));
    let (ty, name, planted, stated) = mr_testing::formless(&lib);
    let why = mr_core::meta::refusal(&planted, name, &planted.component(name).unwrap()).expect("refused");
    println!("{why}");
    assert!(why.contains(&format!("`{ty}`")) && why.contains(&format!("`{name}`")), "{why}");
    assert_eq!(mr_core::meta::refused(&planted), vec![why]);
    assert!(!mr_core::check::unchecked(&planted).contains(&name));
    assert!(mr_core::meta::refused(&stated).is_empty(), "{:?}", mr_core::meta::refused(&stated));
    assert!(mr_core::check::unchecked(&stated).contains(&name));
}

/// `c` stating `value` for its field `field` (its other metadata kept), made by a maker.
fn stating(c: &Component, field: &'static str, value: &'static str) -> MakeComponent {
    let kept = c.meta.iter().copied().filter(|(f, _)| *f != field);
    let meta: &'static [(&'static str, &'static str)] = Box::leak(kept.chain([(field, value)]).collect::<Vec<_>>().into_boxed_slice());
    let c = Component { meta, ..c.clone() };
    mr_core::component_maker(move || c.clone())
}

/// Planted, no file of any node type touched: of the library's first technique with inputs
/// whose type has a subtype field, a copy of its reference stating a value of that field no
/// component states (first in the library's order, then last), and a copy of the technique
/// stating it. The value exists because that reference declares it: nothing is refused, and
/// each technique is compared with the reference of its own subtype whatever the order. A copy
/// stating a value no reference declares is refused in plain words naming it, the field, the
/// value and the values declared, and has no reference. In a type without a subtype a copy of the
/// reference judges as well as it does: the technique is refused, naming both.
#[test]
fn a_technique_is_compared_only_with_references_of_its_subtype() {
    const NEW: &str = "planted_new";
    const UNDECLARED: &str = "planted_undeclared";
    let lib = mr_parts::library();
    let made = lib.made();
    let techniques = || made.parts.iter().filter(|p| p.meaning == Some(Meaning::Compared) && !p.component.inputs.is_empty());
    let subtype_of = |p: &mr_core::meta::Part| made.types[p.ty.expect("typed")].1.form.iter().find(|f| f.subtype).map(|f| f.name);
    let p = techniques().find(|p| subtype_of(p).is_some()).expect("a technique of a type with a subtype");
    let field = subtype_of(p).unwrap();
    let reference = policy(&lib, &p.component, None).map(|q| q.reference).expect("referenced");
    let r = lib.component(reference).unwrap();
    let own = r.meta.iter().find(|(f, _)| *f == field).map(|(_, v)| *v).expect("the reference states its subtype");
    for first in [true, false] {
        let mut planted = lib.clone();
        let b = ("reference_b", stating(&r, field, NEW));
        if first { planted.components_mut().insert(0, b) } else { planted.components_mut().push(b) }
        planted.components_mut().push(("technique_b", stating(&p.component, field, NEW)));
        assert!(planted.types().iter().map(|(n, f)| (*n, *f as usize)).eq(lib.types().iter().map(|(n, f)| (*n, *f as usize))));
        assert_eq!(mr_core::meta::refused(&planted), Vec::<String>::new());
        let tb = planted.component("technique_b").unwrap();
        println!("{field}, reference_b first {first}: {} -> {:?}, technique_b -> {:?}", p.name, policy(&planted, &p.component, None).map(|q| q.reference), policy(&planted, &tb, None).map(|q| q.reference));
        assert_eq!(policy(&planted, &p.component, None).map(|q| q.reference), Some(reference));
        assert_eq!(policy(&planted, &tb, None).map(|q| q.reference), Some("reference_b"));
        assert_eq!(mr_core::check::references_of(&planted, &tb), vec!["reference_b"]);
        planted.components_mut().push(("technique_c", stating(&p.component, field, UNDECLARED)));
        let tc = planted.component("technique_c").unwrap();
        let why = mr_core::meta::refusal(&planted, "technique_c", &tc).expect("refused");
        println!("{why}");
        assert!(why.contains("`technique_c`") && why.contains(&format!("`{field}` states `{UNDECLARED}`")), "{why}");
        let declared = why.split_once("(declared: ").and_then(|(_, r)| r.split_once(')')).map(|(s, _)| s).unwrap_or_else(|| panic!("{why}"));
        let declared: Vec<&str> = declared.split(", ").collect();
        assert!(declared.contains(&NEW) && declared.contains(&own) && !declared.contains(&UNDECLARED), "{why}");
        assert!(mr_core::meta::refused(&planted).contains(&why));
        assert_eq!(policy(&planted, &tc, None).map(|q| q.reference), None);
    }
    let q = techniques().find(|q| subtype_of(q).is_none()).expect("a technique of a type without a subtype");
    let reference = policy(&lib, &q.component, None).map(|q| q.reference).expect("referenced");
    let r = lib.component(reference).unwrap();
    let mut twice = lib.clone();
    let copy = mr_core::component_maker(move || r.clone());
    twice.components_mut().insert(0, ("reference_copy", copy));
    let why = mr_core::meta::refusal(&twice, q.name, &q.component).expect("refused");
    println!("{why}");
    assert!([q.name, reference, "reference_copy"].iter().all(|n| why.contains(&format!("`{n}`"))), "{why}");
}

/// Technique `name`, the default of its knob `knob` the value.
fn set_otherwise(name: &'static str, knob: &'static str, value: f64) -> Component {
    let mut c = mr_parts::library().component(name).unwrap();
    c.knobs.iter_mut().find(|k| k.name == knob).expect("declared").default = Some(value);
    c
}

/// A technique's tolerance is a knob of its code on every API: of every technique declaring a
/// knob `behind`, at another value every score is lower than at the default, and it is scored on
/// every API of its functions giving an output (one keeping state alone is no answer to score).
/// (That a copy at the default scores as the library's own is
/// [`a_region_takes_its_number_from_a_knob`]'s claim.)
#[test]
fn a_tolerance_of_another_value_scores_otherwise() {
    const KNOB: &str = "behind";
    let lib = mr_parts::library();
    let found: Vec<(&'static str, f64)> = lib
        .components()
        .iter()
        .filter_map(|(name, make)| {
            let c = make();
            let k = c.knobs.iter().find(|k| k.name == KNOB)?;
            (meaning(&lib, &c) == Some(Meaning::Compared)).then_some((*name, k.default_value()))
        })
        .collect();
    assert!(!found.is_empty(), "no technique declares the knob `{KNOB}`");
    let sampling = Sampling { seeds: vec![1], frames: 2, ways: Sampling::WAYS };
    // Each technique at its default and at 0.5, all checked at once first, judged after in order.
    let jobs: Vec<(&'static str, f64)> = found.iter().flat_map(|&(name, default)| [(name, default), (name, 0.5)]).collect();
    let mut checked = mr_core::check::each_at_once(&jobs, |&(name, value)| {
        let mut lib = lib.clone();
        lib.components_mut().push(("set_otherwise", mr_core::component_maker(move || set_otherwise(name, KNOB, value))));
        check(&lib, "set_otherwise", &sampling)
    })
    .into_iter();
    for (name, _) in found {
        let (same, other) = (checked.next().unwrap(), checked.next().unwrap());
        assert!(!same.is_empty() && same.len() == other.len(), "{name}");
        for (same, other) in same.iter().zip(&other) {
            println!("{same}\n  {KNOB} 0.5: {other}");
            let [a, c] = [same, other].map(|s| s.outcome.as_ref().unwrap_or_else(|e| panic!("{s}: {e}")));
            assert!(c.total == a.total && c.equal < a.equal, "{other} against {same}");
        }
        let apis: Vec<&str> = same.iter().map(|s| s.placement.split(' ').next().unwrap()).collect();
        let gives = |f: &mr_core::FnDecl| f.writes.iter().any(|w| matches!(w, mr_core::Write::Output { .. }));
        let code = lib.component(name).unwrap().functions.into_iter().filter(gives).flat_map(|f| f.apis);
        for api in code {
            assert!(apis.contains(&api), "{name}: not scored on {api}");
        }
    }
}

/// The comparer itself: each reference against itself is 100 % wherever it runs.
#[test]
fn references_match_themselves() {
    let lib = mr_parts::library();
    let references = references(&lib);
    assert!(!references.is_empty());
    let checked = mr_core::check::each_at_once(&references, |name| check(&lib, name, &Sampling::default()));
    for (name, scores) in references.into_iter().zip(checked) {
        for s in scores {
            println!("{s}");
            matches_itself(&s).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
    }
}

/// One frame of an output: its words and their stored form.
type Shown = (Vec<u32>, mr_core::Stored);

/// The first generator the type of `input` lists: its name, its declaration and its output of
/// the type.
fn listed(lib: &Library, input: &Port) -> Option<(&'static str, Component, &'static str)> {
    listed_at(lib, input, 0)
}

/// The generator of number `nth` of those the type of `input` lists, the last where there are
/// fewer: its name, its declaration and its output of the type.
fn listed_at(lib: &Library, input: &Port, nth: usize) -> Option<(&'static str, Component, &'static str)> {
    let gives = |g: &&'static str| {
        let c = lib.component(g)?;
        let port = c.outputs.iter().find(|o| o.typed() == input.typed())?.name;
        Some((*g, c, port))
    };
    input.generators.iter().filter_map(gives).take(nth + 1).last()
}

/// The most generators listed by an input of `c`, or of a generator [`fed_whole`] feeds it from.
fn feedings(lib: &Library, c: &Component) -> usize {
    let of = |input: &Port| {
        let from = |n| listed_at(lib, input, n).map_or(0, |(_, made, _)| feedings(lib, &made));
        (0..input.generators.len()).map(from).fold(input.generators.len(), usize::max)
    };
    c.inputs.iter().map(of).max().unwrap_or(1).max(1)
}

/// Feeds each input of node `into` of `g` (component `c`) but `but` from the first generator its
/// type lists, node `i{K}` for input K.
fn fed(g: &mut BuiltStructure, lib: &Library, into: &str, c: &Component, but: Option<usize>) {
    for (i, input) in c.inputs.iter().enumerate().filter(|&(i, _)| Some(i) != but) {
        let (from, _, port) = listed(lib, input).unwrap_or_else(|| panic!("no generator gives input `{}` of `{into}`", input.name));
        g.nodes.push(node_of(&format!("i{i}"), from));
        g.edges.push(link(&format!("i{i}.{port}"), &format!("{into}.{}", input.name)));
    }
}

/// Every input of node `into` of `c` fed by the generator of number `nth` of those its type lists
/// ([`listed_at`]), node `INTO_i{K}` for input K, and so on, each generator's inputs fed alike.
fn fed_whole(g: &mut BuiltStructure, lib: &Library, into: &str, c: &Component, nth: usize) {
    for (i, input) in c.inputs.iter().enumerate() {
        let (from, made, port) = listed_at(lib, input, nth).unwrap_or_else(|| panic!("no generator gives input `{}` of `{into}`", input.name));
        let id = format!("{into}_i{i}");
        g.nodes.push(node_of(&id, from));
        g.edges.push(link(&format!("{id}.{port}"), &format!("{into}.{}", input.name)));
        fed_whole(g, lib, &id, &made, nth);
    }
}

/// A structure of the one unit `k`, on the device `device`.
fn on_device(device: &str) -> BuiltStructure {
    BuiltStructure { topology: Topology { units: vec![UnitSpec::on("k", &[device])], ..Topology::default() }, ..BuiltStructure::default() }
}

/// The node `id` of `component`, in the unit `k`.
fn in_k(id: &str, component: &str) -> NodeSpec {
    NodeSpec { unit: Some("k".into()), ..node_of(id, component) }
}

/// Three frames of the first output of `g`; `None` where the device does not open.
fn three_frames(lib: &Library, g: &BuiltStructure) -> Option<Vec<Shown>> {
    frames(lib, g, 3)
}

/// The first `n` frames of the first output of `g`; `None` where the device does not open.
fn frames(lib: &Library, g: &BuiltStructure, n: usize) -> Option<Vec<Shown>> {
    let mut p = match mr_testing::compile_feeding(g, lib, Default::default()) {
        Ok(p) => p,
        Err(e) if unopened(&e) => return None,
        Err(e) => panic!("{g}{e:?}"),
    };
    let mut frame = || p.next_stored().unwrap_or_else(|f| panic!("{g}{f}")).remove(0);
    Some((0..n).map(|_| frame()).map(|(_, words, stored)| (words.to_vec(), stored)).collect())
}

fn probed(
    lib: &Library,
    (generator, made, port): (&str, &Component, &str),
    (name, probe): (&str, &Component),
    at: usize,
    (unit, nth): (&str, usize),
) -> Option<Vec<Shown>> {
    let mut g = on_device(unit);
    g.nodes.extend([node_of("g", generator), in_k("p", name)]);
    g.edges.push(link(&format!("g.{port}"), &format!("p.{}", probe.inputs[at].name)));
    // A generator made from other types' values (a ray query of a volume) is fed by theirs.
    fed_whole(&mut g, lib, "g", made, nth);
    fed(&mut g, lib, "p", probe, Some(at));
    show(&mut g, "out", &format!("p.{}", probe.outputs[0].name));
    three_frames(lib, &g)
}

/// A generator of open functions moves each frame whoever calls them: read only by code on the
/// GPU (skipped where it cannot be opened), each frame differs from the native one of its number
/// in fewer of its elements, in the type's measure, than from any other that differs. What feeds it
/// may stand still (no change to the world, an eye moved by whole cells) or move where the probe
/// does not look, so it is fed by the generators listed first, then by the next, until no two
/// native frames are equal: one feeding has to give that.
#[test]
fn a_generator_read_only_on_the_gpu_moves_as_natively() {
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let made = lib.made();
    let differing = |(x, stored): &Shown, (y, _): &Shown| {
        assert!(!x.is_empty() && x.len() == y.len());
        let mut compared = mr_core::check::Compared::new("out", stored);
        compared.add(x, y);
        // Each element once, in however many of its parts it differs: one rounded in all of them
        // is no further off than one wholly another.
        compared.total - compared.equal
    };
    let mut found = 0;
    for (generator, c) in made.parts.iter().filter(|p| p.meaning == Some(Meaning::Generator)).map(|p| (p.name, &p.component)) {
        // One with native code alone is read nowhere else.
        if c.code.iter().all(|(a, _)| lib.apis().iter().any(|(n, d)| n == a && d.facts.native)) {
            continue;
        }
        for port in c.outputs.iter().filter(|o| o.stored_form().is_none()) {
            let (probe, at) = mr_core::check::probe_of(&made, port.typed()).expect("a probe of the generator's open type");
            found += 1;
            let mut moved = false;
            for nth in 0..feedings(&lib, c) {
                let on = |unit| probed(&lib, (generator, c, port.name), (probe.name, &probe.component), at, (unit, nth));
                let native = on("cpu").expect("the CPU");
                let Some(gpu) = on("gpu") else {
                    eprintln!("SKIPPED: {generator} on the GPU");
                    moved = true;
                    break;
                };
                let pairs = (0..native.len()).flat_map(|f| (0..native.len()).map(move |g| (f, g))).filter(|(f, g)| f != g);
                let (differ, equal): (Vec<_>, Vec<_>) = pairs.partition(|&(f, g)| differing(&native[f], &native[g]) > 0);
                for (f, g) in differ {
                    let (own, other) = (differing(&gpu[f], &native[f]), differing(&gpu[f], &native[g]));
                    assert!(
                        own < other,
                        "{generator} (feeding {nth}): frame {f} on the GPU differs in {own} from the native one, in {other} from frame {g}"
                    );
                }
                moved = equal.is_empty();
                if moved {
                    break;
                }
                println!("{generator} (feeding {nth}): native frames equal: {equal:?}");
            }
            assert!(moved, "{generator}: some native frames are equal, whichever generators feed it");
        }
    }
    assert!(found > 0, "no generator of open functions");
}

/// The elements generator `c`, named `name`, gives on its output `port` in a check's frames at each of `seeds`, as
/// their words: of an open type, as its probe shows it, its other inputs fed as in a check.
fn elements(lib: &Library, (name, c, port): (&str, &Component, &Port), seeds: impl Iterator<Item = u32>) -> BTreeSet<Vec<u32>> {
    let made = lib.made();
    let mut all = BTreeSet::new();
    for seed in seeds {
        let mut g = BuiltStructure::default();
        g.nodes.push(node_of("g", name));
        if c.knobs.iter().any(|k| k.name == "seed") {
            g.nodes[0].knobs.push(("seed".into(), seed.into()));
        }
        fed_whole(&mut g, lib, "g", c, 0);
        if port.stored_form().is_some() {
            show(&mut g, "out", &format!("g.{}", port.name));
        } else {
            let (probe, at) = mr_core::check::probe_of(&made, port.typed()).expect("a probe of an open type");
            g.nodes.push(node_of("p", probe.name));
            g.edges.push(link(&format!("g.{}", port.name), &format!("p.{}", probe.component.inputs[at].name)));
            // What asks it is the same at every seed, but for the frame's number.
            fed(&mut g, lib, "p", &probe.component, Some(at));
            show(&mut g, "out", &format!("p.{}", probe.component.outputs[0].name));
        }
        for (words, stored) in frames(lib, &g, Sampling::FRAMES).expect("the CPU") {
            all.extend(words.chunks(stored.words.max(1)).map(<[u32]>::to_vec));
        }
    }
    all
}

/// The first generator a type lists, for each part its readers may read, gives cases picked by
/// hand alone: what it gives at seeds a check does not use is all among what it gives at those
/// it does. Asked of the generators reading no other type's value (what is made from others'
/// gives as many as they do); some other generator of the library, drawing at random, is told
/// so.
#[test]
fn the_first_generator_of_each_type_gives_picked_cases_alone() {
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let made = lib.made();
    // Each list once, whoever's port has it.
    let lists: BTreeSet<&[&'static str]> = made.parts.iter().flat_map(|p| &p.component.inputs).map(|i| i.generators).collect();
    let picked = |name: &str, c: &Component, port: &Port| {
        let met = elements(&lib, (name, c, port), Sampling::default().seeds.into_iter());
        assert!(!met.is_empty(), "{name} gives nothing");
        elements(&lib, (name, c, port), 4..=12).is_subset(&met)
    };
    let (mut first, mut drawn) = (vec![], vec![]);
    for list in lists {
        let mut given: Vec<&str> = vec![];
        for (k, p) in list.iter().filter_map(|g| made.part(g)).enumerate() {
            let c = &p.component;
            if p.meaning != Some(Meaning::Generator) || c.functions.iter().any(|f| f.reads.iter().any(|r| matches!(r, Read::Input { .. }))) {
                continue;
            }
            let port = &c.outputs[0];
            let leads = k == 0 || port.gives.iter().any(|g| !given.contains(g));
            given.extend(&port.gives);
            if picked(p.name, c, port) {
                first.extend(leads.then_some(p.name));
            } else {
                assert!(!leads, "`{}`, listed first of {list:?} for {:?}, gives at other seeds what no check is fed: it lists no cases", p.name, port.gives);
                drawn.push(p.name);
            }
        }
    }
    println!("picked, first of their type: {first:?}; drawn: {drawn:?}");
    assert!(!first.is_empty() && !drawn.is_empty(), "{first:?} {drawn:?}");
}

/// Planted: a camera technique wrong only where the eye stands exactly on a corner of cells (it
/// keeps the view of the frame before). Fed random views alone it scores as the technique does; fed as its type
/// lists, the picked ones first, it scores worse.
#[test]
fn a_camera_wrong_only_on_a_corner_of_cells_scores_lower() {
    let lib = mr_parts::library();
    let made = lib.made();
    let native = |a: &&str| lib.apis().iter().any(|(n, d)| n == a && d.facts.native);
    let camera = lib.component("picked_camera").expect("a generator of cameras").outputs[0].typed();
    let view = lib.component("random_pose").expect("a generator of views").outputs[0].clone();
    // The eye, by its fields' names in the stored form.
    let stored = view.stored_form().expect("a view is stored");
    let eye = ["x", "y", "z"].map(|n| stored.fields.iter().find(|f| f.name == n).expect("a field of the eye").word);
    let technique = made.parts.iter().find(|p| {
        let c = &p.component;
        let alone = |f: &FnDecl| f.writes.len() == 1 && f.writes_state();
        p.meaning == Some(Meaning::Compared) && has_reference(&lib, c) && c.inputs.len() == 1 && c.inputs[0].typed() == view.typed()
            && c.outputs[0].typed() == camera && c.functions.first().is_some_and(alone)
    });
    let mut right = technique.expect("a camera of a view alone").component.clone();
    right.functions.iter_mut().for_each(|f| f.apis.retain(native));
    right.code.retain(|(a, _)| native(a));
    // Alike: the original in the same wrapping, dropping nothing.
    let wrapped = |right: &Component, wrong: bool, random: bool| {
        let (mut c, new) = (right.clone(), right.new.clone());
        if random {
            c.inputs[0].generators = &["random_pose"];
        }
        c.new = mr_core::node_maker(move |k| {
            let on_corner = move |f: usize, io: &Io| {
                let words = (stored.upload)(io.value(0).expect("a view"));
                wrong && f == 0 && eye.iter().all(|&w| f32::from_bits(words[w]).fract() == 0.0)
            };
            Box::new(Planted::dropping(new(k), on_corner))
        });
        c
    };
    let score = |wrong, random| {
        let (mut planted, c) = (lib.clone(), wrapped(&right, wrong, random));
        planted.components_mut().push(("planted", mr_core::component_maker(move || c.clone())));
        check(&planted, "planted", &Sampling::default()).remove(0).outcome.expect("checked natively")
    };
    for (random, found) in [(true, false), (false, true)] {
        let (good, bad) = (score(false, random), score(true, random));
        println!("random alone {random}: {} of {} equal, planted {} of {}", good.equal, good.total, bad.equal, bad.total);
        assert_eq!(bad.worse_than(&good), found, "random alone {random}");
    }
}

/// Every generator's stored output written by a function with code on a native API and on
/// others: the generator, the port and those other APIs.
fn stored_on_both(lib: &Library) -> Vec<(&'static str, &'static str, Vec<&'static str>)> {
    let native = |a: &str| lib.apis().iter().any(|(n, d)| *n == a && d.facts.native);
    let mut out = vec![];
    for p in lib.made().parts.iter().filter(|p| p.meaning == Some(Meaning::Generator)) {
        for (at, port) in p.component.outputs.iter().enumerate().filter(|(_, o)| o.stored_form().is_some()) {
            let writes = |f: &&FnDecl| f.writes.iter().any(|w| matches!(w, Write::Output { port, .. } if *port == at));
            for f in p.component.functions.iter().filter(writes) {
                let others: Vec<&'static str> = f.apis.iter().copied().filter(|a| !native(a)).collect();
                if f.apis.iter().any(|a| native(a)) && !others.is_empty() {
                    out.push((p.name, port.name, others));
                }
            }
        }
    }
    out
}

fn stored_frames(lib: &Library, generator: &str, port: &str, api: Option<&str>) -> Option<Vec<Shown>> {
    let mut g = match api {
        None => BuiltStructure { nodes: vec![node_of("g", generator)], ..BuiltStructure::default() },
        Some(api) => {
            let node = NodeSpec { api: Some(api.into()), ..in_k("g", generator) };
            BuiltStructure { nodes: vec![node], ..on_device("gpu") }
        }
    };
    let c = lib.component(generator).expect("a component");
    fed(&mut g, lib, "g", &c, None);
    show(&mut g, "out", &format!("g.{port}"));
    three_frames(lib, &g)
}

/// Where each of `on_both` (as [`stored_on_both`] gives them) differs on a GPU API from
/// natively, frame by frame, in its type's measure (skipped, saying so, where the GPU cannot
/// be opened); worked through in [`mr_core::check::in_spans`].
fn stored_differing(lib: &Library, on_both: Vec<(&'static str, &'static str, Vec<&'static str>)>) -> Vec<String> {
    mr_core::check::in_spans(&on_both, |some| some.iter().flat_map(|(generator, port, apis)| differing_on(lib, generator, port, apis)).collect())
}

/// Where `generator`'s stored output `port` differs in each of `apis` from natively, for
/// [`stored_differing`].
fn differing_on(lib: &Library, generator: &str, port: &str, apis: &[&str]) -> Vec<String> {
    let mut out = vec![];
    let native = stored_frames(lib, generator, port, None).expect("natively");
    for api in apis {
        let Some(gpu) = stored_frames(lib, generator, port, Some(api)) else {
            eprintln!("SKIPPED: {generator} on the GPU");
            continue;
        };
        for (f, ((x, stored), (y, _))) in native.iter().zip(&gpu).enumerate() {
            let mut compared = mr_core::check::Compared::new(port, stored);
            compared.add(x, y);
            let differing: usize = compared.kinds.iter().map(|k| k.count).sum();
            if x.len() != y.len() || differing > 0 {
                out.push(format!("{generator}.{port} in {api}, frame {f}: {differing} elements differ from natively ({} against {} words)", y.len(), x.len()));
            }
        }
    }
    out
}

/// A generator's stored output gives on every GPU API it has code for what it gives natively.
#[test]
fn a_generators_stored_output_is_the_same_on_the_gpu() {
    let lib = mr_parts::library();
    println!("stored generator outputs with code natively and on the GPU: {:?}", stored_on_both(&lib));
    let differing = stored_differing(&lib, stored_on_both(&lib));
    assert!(differing.is_empty(), "{differing:#?}");
}

/// Planted: the library's first generator writing one stored output once, of a type with a form in
/// a GPU API, its function given code (WGSL) there too, giving the default of its
/// type's words each frame. Found where the GPU
/// can be opened.
#[test]
fn a_generator_giving_otherwise_on_the_gpu_is_found() {
    let lib = mr_parts::library();
    let made = lib.made();
    let native = |a: &str| lib.apis().iter().any(|(n, d)| *n == a && d.facts.native);
    let on_gpu = |c: &Component| c.outputs[0].stored_form()?.types.iter().find(|t| !native(t.api)).map(|t| (t.api, t.name));
    let (name, mut c, (api, ty)) = made
        .parts
        .iter()
        .filter(|p| p.meaning == Some(Meaning::Generator) && p.component.inputs.is_empty() && p.component.functions.len() == 1 && p.component.outputs.len() == 1)
        .filter(|p| p.component.functions[0].domain == Domain::Once)
        .find_map(|p| Some((p.name, p.component.clone(), on_gpu(&p.component)?)))
        .expect("a generator writing one stored output once, of a type with a form on the GPU");
    let code: &'static str = Box::leak(format!("fn $self.{}() -> {ty} {{ var v: {ty}; return v; }}\n", c.functions[0].name).into_boxed_str());
    c.functions[0].apis.push(api);
    c.functions[0].reads.clear();
    c.functions[0].writes = vec![Write::Output { port: 0, how: Out::One }];
    c.code.push((api, code));
    let mut planted = lib.clone();
    planted.components_mut().iter_mut().find(|(n, _)| *n == name).unwrap().1 = mr_core::component_maker(move || c.clone());
    assert_eq!(stored_on_both(&planted).len(), stored_on_both(&lib).len() + 1);
    if stored_frames(&planted, name, planted.component(name).unwrap().outputs[0].name, Some(api)).is_none() {
        eprintln!("SKIPPED: the GPU cannot be opened");
        return;
    }
    let alone = stored_on_both(&planted).into_iter().filter(|(n, ..)| *n == name).collect();
    let differing = stored_differing(&planted, alone);
    println!("{differing:#?}");
    assert!(differing.iter().any(|d| d.starts_with(&format!("{name}."))), "{name} planted otherwise on the GPU was not found");
}

fn probed_inside(probe: (&str, &Component), feeds: &[Feed], unit: &str) -> Option<Vec<Shown>> {
    let (name, c) = probe;
    let mut g = on_device(unit);
    g.nodes.push(in_k("p", name));
    for (i, (generator, port, knobs)) in feeds.iter().enumerate() {
        let knobs = knobs.iter().map(|&(k, v)| (k.to_string(), v)).collect();
        g.nodes.push(NodeSpec { knobs, ..node_of(&format!("g{i}"), generator) });
        g.edges.push(link(&format!("g{i}.{port}"), &format!("p.{}", c.inputs[i].name)));
    }
    show(&mut g, "out", &format!("p.{}", c.outputs[0].name));
    three_frames(&mr_parts::library(), &g)
}

/// A generator, its output port, the knobs under which it states a region, and the region.
type Stating<'a> = (&'a str, &'a str, &'static [(&'static str, f64)], &'a str);

/// A generator, its output port and its knobs.
type Feed<'a> = (&'a str, &'a str, &'static [(&'static str, f64)]);

/// Cameras inside a region their generator states, seen through a view inside a region its own
/// generator states (a frame of odd width and height), give the same rays on the GPU as natively,
/// in rounding steps only; and where a region puts the middle column's rays in a plane between
/// two layers of cells, those of that column are exact on both: origin on a whole cell, no
/// direction along x.
#[test]
fn cameras_made_inside_a_region_give_the_same_rays_on_the_gpu() {
    let lib = mr_parts::library();
    let parts = mr_core::meta::meanings(&lib);
    let mut compared = 0;
    for (name, probe, _) in parts.iter().filter(|(_, p, m)| *m == Some(Meaning::Probe) && p.inputs.len() == 2) {
        // Per input: the generators of its type stating a region of it, with the knobs it holds.
        let stating = |ty: std::any::TypeId| -> Vec<Stating> {
            parts
                .iter()
                .filter(|(_, _, m)| *m == Some(Meaning::Generator))
                .flat_map(|(n, c, _)| c.outputs.iter().flat_map(move |o| o.within.iter().filter(move |_| o.typed() == ty).map(move |w| (*n, o.name, w.when, w.region.name))))
                .collect()
        };
        let per_input: Vec<_> = probe.inputs.iter().map(|i| stating(i.typed())).collect();
        if per_input.iter().any(Vec::is_empty) || probe.outputs[0].stored_form().is_none() {
            continue;
        }
        // Each input's in turn, round and round: every one is met, no pair of them is sought.
        for i in 0..per_input.iter().map(Vec::len).max().unwrap_or(0) {
            let [choice, second] = [0, 1].map(|k| &per_input[k][i % per_input[k].len()]);
            let feeds: Vec<Feed> = [choice, second].iter().map(|(g, p, when, _)| (*g, *p, *when)).collect();
            let size = |k| second.2.iter().find(|(n, _)| *n == k).map(|(_, v)| *v as usize);
            let (Some(w), Some(h)) = (size("w"), size("h")) else { continue };
            let native = probed_inside((name, probe), &feeds, "cpu").expect("the CPU");
            let Some(gpu) = probed_inside((name, probe), &feeds, "gpu") else {
                eprintln!("SKIPPED: {name} on the GPU");
                continue;
            };
            for (f, (n, g)) in native.iter().zip(&gpu).enumerate() {
                assert!(n.0.len() == w * h * n.1.words && g.0.len() == n.0.len(), "frame {f}: {} words", g.0.len());
                let mut c = mr_core::check::Compared::new("out", &n.1);
                c.add(&g.0, &n.0);
                let other: Vec<_> = c.kinds.iter().filter(|k| k.largest.is_none()).collect();
                assert!(other.is_empty(), "frame {f}: rays differ otherwise than in steps: {other:?}");
                println!("frame {f}: {} of {} rays differ, in steps {:?}", c.total - c.equal, c.total, c.kinds);
                if choice.3 == "between" {
                    let word = |field: &str| n.1.fields.iter().find(|f| f.name == field).expect("a field").word;
                    let (ox, dx) = (word("ox"), word("dx"));
                    for (what, words) in [("native", &n.0), ("GPU", &g.0)] {
                        for y in 0..h {
                            let at = (y * w + w / 2) * n.1.words;
                            let (o, d) = (f32::from_bits(words[at + ox]), f32::from_bits(words[at + dx]));
                            assert!(o == o.floor() && d == 0.0, "{what}, frame {f}: middle column, row {y}: origin x {o}, direction x {d}");
                        }
                    }
                }
                compared += 1;
            }
        }
    }
    assert!(compared > 0, "no probe of cameras inside regions run on the GPU");
}

/// A component's node with something planted in each call: `call` is given the node inside, the
/// function and what the call sees.
struct Planted {
    inner: Box<dyn DynNode>,
    call: Box<Calling>,
}

/// What a planted node does when called.
type Calling = dyn FnMut(&mut dyn DynNode, usize, &mut Io) + Send;

impl Planted {
    /// A node whose `drop` says, before each call, whether it is dropped.
    fn dropping(inner: Box<dyn DynNode>, mut drop: impl FnMut(usize, &Io) -> bool + Send + 'static) -> Planted {
        let call = move |inner: &mut dyn DynNode, f: usize, io: &mut Io| {
            if !drop(f, io) {
                inner.call(f, io);
            }
        };
        Planted { inner, call: Box::new(call) }
    }
}

impl DynNode for Planted {
    fn call(&mut self, function: usize, io: &mut Io) {
        (self.call)(&mut *self.inner, function, io);
    }
    fn words_version(&self) -> u64 {
        self.inner.words_version()
    }
    fn words(&self) -> Vec<Vec<u32>> {
        self.inner.words()
    }
    fn grow(&mut self, read: &mut dyn FnMut(usize) -> Vec<u32>) -> Option<Vec<Vec<u32>>> {
        self.inner.grow(read)
    }
    fn grow_reads(&self) -> Vec<usize> {
        self.inner.grow_reads()
    }
    fn refusal_reads(&self) -> Vec<usize> {
        self.inner.refusal_reads()
    }
    fn refused(&self, read: &mut dyn FnMut(usize) -> Vec<u32>) -> Option<String> {
        self.inner.refused(read)
    }
    fn takes_words(&self) -> bool {
        self.inner.takes_words()
    }
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        self.inner.take_words(words);
    }
}

/// Technique `make` with a bug planted: the original but for its nodes, which drop one update
/// of their state: the second call of `function`, writing only state (a frame's changes lost).
fn planted(make: &MakeComponent, function: usize) -> MakeComponent {
    let make = make.clone();
    mr_core::component_maker(move || planted_in(make(), function))
}

fn planted_in(c: Component, function: usize) -> Component {
    let new = c.new.clone();
    Component {
        new: mr_core::node_maker(move |k| {
            let mut calls = 0;
            let drop = move |f: usize, _: &Io| {
                calls += (f == function) as usize;
                f == function && calls == 2
            };
            Box::new(Planted::dropping(new(k), drop))
        }),
        ..c
    }
}

/// The techniques with a reference of their type and a once-a-frame function writing only
/// state with code in a native API, each with that function's index; a function stating that
/// its state only chooses among equally good samplings is none (losing an update of it samples
/// a frame otherwise, not worse: [`a_state_choosing_among_samplings_scores_alike_for_its_values`]
/// checks it instead).
fn plantable(lib: &Library) -> Vec<(&'static str, usize)> {
    lib.components()
        .iter()
        .filter_map(|(name, make)| {
            let c = make();
            if meaning(lib, &c) != Some(Meaning::Compared) || !has_reference(lib, &c) {
                return None;
            }
            let f = c.functions.iter().position(|f| {
                matches!(f.domain, Domain::Once)
                    && f.writes_state()
                    && f.writes.len() == 1
                    && f.chooses.is_none()
                    && f.apis.iter().any(|a| {
                        lib.apis().iter().any(|(n, d)| n == a && d.facts.native)
                    })
            })?;
            Some((*name, f))
        })
        .collect()
}

/// How many techniques [`a_planted_bug_is_caught`] plants a bug in per run: the piece under test
/// is the check, so its work does not grow with the library; each run draws others.
const PLANTED: usize = 4;

/// A planted bug is caught: each technique whose node drops one frame's state update scores
/// worse than the technique itself ([`mr_core::check::Ideal::worse_than`]: fewer elements equal,
/// or as many and farther, so a technique rarely exact is not blind) at some placement where
/// both are checked (techniques checked nowhere, for want of a device, are skipped; one at least
/// is checked). [`PLANTED`] of the techniques it can be planted in are drawn per run
/// ([`mr_testing::drawn`], the seed printed).
#[test]
fn a_planted_bug_is_caught() {
    let lib = mr_parts::library();
    let candidates = plantable(&lib);
    assert!(!candidates.is_empty(), "no technique with a state update to plant a bug in");
    let candidates = mr_testing::drawn::drawn("a_planted_bug_is_caught", &candidates, PLANTED);
    let sampling = Sampling::default();
    let both = mr_core::check::each_at_once(&candidates, |&(name, f)| {
        let mut lib = lib.clone();
        let make = lib.listed(name).unwrap().1.clone();
        lib.components_mut().push(("planted", planted(&make, f)));
        (check(&lib, name, &sampling), check(&lib, "planted", &sampling))
    });
    let mut checked = 0;
    for ((name, f), (good, bad)) in candidates.into_iter().zip(both) {
        for s in good.iter().chain(&bad) {
            println!("{s}");
        }
        let pairs: Vec<_> = good.iter().zip(&bad).filter(|(g, _)| g.outcome.is_ok()).collect();
        if pairs.is_empty() {
            continue;
        }
        checked += 1;
        let caught = pairs.iter().any(|(g, b)| match (&g.outcome, &b.outcome) {
            (Ok(g), Ok(b)) => b.worse_than(g),
            _ => true,
        });
        let s = mr_testing::drawn::seed();
        assert!(caught, "the bug planted in {name} (function {f}'s second call dropped) was not caught (MR_DRAW_SEED={s})");
    }
    assert!(checked > 0, "none of the techniques drawn was checked with a bug planted");
}

/// Technique `make` with the state its once-a-frame function `function` writes moved on: its
/// nodes call that function `ahead` more times at their first call of it.
fn ahead(make: &MakeComponent, function: usize, ahead: usize) -> MakeComponent {
    let make = make.clone();
    mr_core::component_maker(move || {
        let c = make();
        let new = c.new.clone();
        Component {
            new: mr_core::node_maker(move |k| {
                let mut first = true;
                let call = move |inner: &mut dyn DynNode, f: usize, io: &mut Io| {
                    if f == function && std::mem::take(&mut first) {
                        (0..ahead).for_each(|_| inner.call(f, io));
                    }
                    inner.call(f, io);
                };
                Box::new(Planted { inner: new(k), call: Box::new(call) })
            }),
            ..c
        }
    })
}

/// The techniques with a reference of their type and a once-a-frame function stating that its
/// state only chooses among equally good samplings, each with that function and its spread.
fn choosing(lib: &Library) -> Vec<(&'static str, usize, f64)> {
    lib.components()
        .iter()
        .filter_map(|(name, make)| {
            let c = make();
            if meaning(lib, &c) != Some(Meaning::Compared) || !has_reference(lib, &c) {
                return None;
            }
            c.functions.iter().enumerate().find_map(|(f, d)| Some((*name, f, d.chooses?.spread)))
        })
        .collect()
}

/// How many values of a choosing state are checked: its own, and moved on by 1, 2 and 3 updates.
const VALUES: usize = 4;

/// Technique `name` checked with the state of its function `f` at [`VALUES`] values: per
/// placement and mode where every value scored, the score at its own value and how far apart
/// the shares are: of the elements equal, and of those differing otherwise than in steps
/// ([`mr_core::check::Ideal::distance`]; the share equal alone is blind where a technique is
/// rarely exact: an image of misses only scores as often equal as a jittered one).
fn spreads(lib: &Library, name: &'static str, f: usize) -> Vec<(String, f64)> {
    let make = lib.listed(name).unwrap().1.clone();
    let checks = mr_core::check::each_at_once(&(0..VALUES).collect::<Vec<_>>(), |&n| {
        let mut lib = lib.clone();
        lib.components_mut().push(("moved_on", ahead(&make, f, n)));
        check(&lib, "moved_on", &Sampling::default())
    });
    (0..checks[0].len())
        .filter_map(|i| {
            let ideals: Vec<_> = checks.iter().map(|c| c[i].outcome.as_ref().ok()).collect::<Option<_>>()?;
            let share = |n: usize, o: &mr_core::check::Ideal| n as f64 / o.total.max(1) as f64;
            let equal: Vec<f64> = ideals.iter().map(|o| share(o.equal, o)).collect();
            let otherwise: Vec<f64> = ideals.iter().map(|o| share(o.distance().0, o)).collect();
            let apart = |v: &[f64]| v.iter().fold(0.0f64, |m, a| v.iter().fold(m, |m, b| m.max(a - b)));
            println!("{name} at {VALUES} values: shares equal {equal:?}, differing otherwise than in steps {otherwise:?}");
            Some((checks[0][i].to_string(), apart(&equal).max(apart(&otherwise))))
        })
        .collect()
}

/// A once-a-frame function stating that its state only chooses among equally good samplings
/// (a frame counter choosing a jitter or a checkerboard's phase) is no free pass: the technique
/// checked with that state at several values scores alike, its shares of equal elements, and
/// of elements differing otherwise than in steps, within the spread it states of each other, at every placement where each value scored (one at
/// least). That the check catches a false statement: [`a_state_said_to_choose_among_samplings_that_shifts_the_image_is_caught`].
#[test]
fn a_state_choosing_among_samplings_scores_alike_for_its_values() {
    let lib = mr_parts::library();
    for (name, f, spread) in choosing(&lib) {
        let found = spreads(&lib, name, f);
        assert!(!found.is_empty(), "{name}: checked nowhere at every value of its state");
        for (score, apart) in found {
            assert!(apart <= spread, "{name}: shares {apart} apart for values of its state, more than the {spread} it states: {score}");
        }
    }
}

/// Planted: a node of a technique whose counter shifts the image, so that a statement that its
/// state only chooses among equally good samplings is false: until its counter passes 1 it is
/// the technique's node `a`, from then on another, `b`, made with every knob at zero,
/// the view's it is made by among them (how far it sees).
struct Shifting {
    a: Box<dyn DynNode>,
    b: Box<dyn DynNode>,
    function: usize,
    counter: usize,
}

impl DynNode for Shifting {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == self.function {
            self.counter += 1;
            self.a.call(f, io);
            self.b.call(f, io);
        } else if self.counter > 1 {
            self.b.call(f, io);
        } else {
            self.a.call(f, io);
        }
    }
}

/// A false statement that a state only chooses among equally good samplings is caught: each
/// technique stating it (one at least), its node replaced by one whose counter shifts the image
/// ([`Shifting`]), scores apart for different values of its state, beyond the spread it states.
#[test]
fn a_state_said_to_choose_among_samplings_that_shifts_the_image_is_caught() {
    let lib = mr_parts::library();
    let choosing = choosing(&lib);
    assert!(!choosing.is_empty(), "no technique states that a state of it chooses among samplings");
    for (name, function, spread) in choosing {
        let make = lib.listed(name).unwrap().1.clone();
        let claimant = mr_core::component_maker(move || {
            let c = make();
            let new = c.new.clone();
            Component {
                new: mr_core::node_maker(move |k| {
                    let mut zero = k.clone();
                    zero.values.iter_mut().for_each(|v| v.1 = 0.0);
                    zero.recompiling.iter_mut().for_each(|v| v.1 = 0.0);
                    Box::new(Shifting { a: new(k), b: new(&zero), function, counter: 0 })
                }),
                ..c
            }
        });
        let mut lib = lib.clone();
        lib.components_mut().push(("claimant", claimant));
        let found = spreads(&lib, "claimant", function);
        assert!(!found.is_empty(), "{name}'s claimant was checked nowhere");
        assert!(found.iter().any(|(_, apart)| *apart > spread), "{name}'s claimant's shares agree within {spread}: {found:?}");
    }
}

/// How the calls of functions that declare no write of state are watched.
#[derive(Clone, Copy, PartialEq)]
enum Watch {
    /// Each is made twice (the second's outputs stand) and must leave the node's words and
    /// their version as they were.
    Twice,
    /// Each function's are made on node objects of its own, given every state-writing call the
    /// node is: one object until the last frame, in it another, never called before.
    Apart,
}

/// Functions run, and what was changed undeclared (said).
type Seen<F> = (BTreeSet<F>, BTreeSet<String>);

/// How many frames a check runs.
const FRAMES: usize = 3;

/// Whether the last of the frames is being made: set by [`run`], read by the nodes it watches.
type Last = Arc<AtomicBool>;

/// The component watched, and how; none, while nothing is.
type Watched = Arc<Mutex<Option<(&'static str, Watch)>>>;

/// `lib`, its components' nodes watched while `on` names them as it says when they are made, what
/// they did put in `seen`: the functions called natively, and those that changed their node's
/// state without declaring it. One library for every component watched: its declarations are made once.
fn watched(lib: &Library, on: &Watched, seen: &Arc<Mutex<Seen<&'static str>>>, last: &Last) -> Library {
    let mut lib = lib.clone();
    for (name, make) in lib.components_mut() {
        let (name, own) = (*name, make.clone());
        let (on, seen, last) = (on.clone(), seen.clone(), last.clone());
        *make = mr_core::component_maker(move || watched_of(name, own(), on.clone(), seen.clone(), last.clone()));
    }
    lib
}

fn watched_of(name: &'static str, c: Component, on: Watched, seen: Arc<Mutex<Seen<&'static str>>>, last: Last) -> Component {
    let (new, functions) = (c.new.clone(), c.functions.clone());
    Component {
        new: mr_core::node_maker(move |k| {
            let inner = new(k);
            let Some((_, watch)) = on.lock().unwrap().filter(|(n, _)| *n == name) else { return inner };
            let (functions, seen, last) = (functions.clone(), seen.clone(), last.clone());
            let mut apart: Vec<[Box<dyn DynNode>; 2]> = match watch {
                Watch::Twice => vec![],
                Watch::Apart => functions.iter().map(|_| [new(k), new(k)]).collect(),
            };
            let call = move |inner: &mut dyn DynNode, f: usize, io: &mut Io| {
                let function = &functions[f];
                seen.lock().unwrap().0.insert(function.name);
                if function.writes_state() {
                    for n in apart.iter_mut().flatten() {
                        n.call(f, io);
                    }
                    return inner.call(f, io);
                }
                if let Some(own) = apart.get_mut(f) {
                    return own[last.load(Ordering::SeqCst) as usize].call(f, io);
                }
                let state = |n: &dyn DynNode| (n.words_version(), n.words());
                let before = state(inner);
                inner.call(f, io);
                inner.call(f, io);
                if state(inner) != before {
                    seen.lock().unwrap().1.insert(format!("`{}` changed the node's words", function.name));
                }
            };
            Box::new(Planted { inner, call: Box::new(call) })
        }),
        ..c
    }
}

/// A component, its name and its meaning to the checks.
type Part = (&'static str, Component, Option<Meaning>);

/// An API on a device slot nodes are put on.
#[derive(Clone, Copy, PartialEq)]
struct Place {
    api: &'static str,
    device: &'static str,
}

/// Every API of the library that is native (`native`) or is not, on the first slot it reaches on
/// this host: its code is the same on each.
fn places(lib: &Library, native: bool) -> Vec<Place> {
    let apis = lib.apis().iter().filter(|a| a.1.facts.native == native);
    apis.flat_map(|(api, d)| (d.reaches)().into_iter().next().map(|r| Place { api, device: r.device })).collect()
}

/// An output to read open functions of, by index, and the API they are called in.
type CalledIn = (usize, &'static str);

/// A structure being written: each input bound to a node of its type made for it.
struct Wiring<'a> {
    lib: &'a Library,
    parts: &'a [Part],
    /// Where nodes are put: each on the first place whose API its functions have code in.
    places: &'a [Place],
    /// Whether a value is read by every input it can be bound to (else each has a node of its
    /// own): reads can be fused only of writers over the same grid, stated by the same value.
    sharing: bool,
    structure: BuiltStructure,
    nodes: usize,
    /// When sharing: the outputs there are.
    made: Vec<Made>,
}

/// An output made: its type, the regions it stays in, the APIs its functions (if open) are
/// called in, and where it is.
struct Made {
    ty: TypeId,
    inside: Vec<Region>,
    apis: Vec<&'static str>,
    from: String,
}

impl<'a> Wiring<'a> {
    fn new(lib: &'a Library, parts: &'a [Part], places: &'a [Place], sharing: bool) -> Wiring<'a> {
        let unit = |(i, p): (usize, &Place)| UnitSpec::on(&format!("k{i}"), &[p.device]);
        let units = places.iter().enumerate().map(unit).collect();
        let structure = BuiltStructure { topology: Topology { units, ..Topology::default() }, ..BuiltStructure::default() };
        Wiring { lib, parts, places, sharing, structure, nodes: 0, made: vec![] }
    }
    /// What is kept to undo the nodes made since.
    fn mark(&self) -> (BuiltStructure, usize, usize) {
        (self.structure.clone(), self.nodes, self.made.len())
    }
    fn undo(&mut self, (structure, nodes, made): (BuiltStructure, usize, usize)) {
        (self.structure, self.nodes) = (structure, nodes);
        self.made.truncate(made);
    }
    /// A node of `c`, named `name`, `knobs` set (others at their defaults), on the first place
    /// of `on` it has code for, its open functions called as `called` says, its inputs bound
    /// (`given`: one to an output there is; one that need not be bound, where it can be), `path`
    /// the components it is made for. `None` where an input it needs has no provider.
    fn node(
        &mut self,
        (name, c): (&'static str, &Component),
        knobs: &[(&str, f64)],
        on: &[Place],
        called: &[CalledIn],
        given: Option<(usize, &str)>,
        path: &[&str],
    ) -> Option<String> {
        let place = *on.iter().find(|p| self.lib.has_code(c, p.api))?;
        let k = self.places.iter().position(|p| *p == place).expect("one of the places");
        let id = format!("n{}", self.nodes);
        self.nodes += 1;
        self.structure.nodes.push(NodeSpec {
            unit: Some(format!("k{k}")),
            api: Some(place.api.into()),
            knobs: knobs.iter().map(|&(k, v)| (k.to_string(), v)).collect(),
            ..node_of(&id, name)
        });
        let path = [path, &[name]].concat();
        let default = |k: &str| c.knobs.iter().find(|d| d.name == k).map_or(f64::NAN, |d| d.default_value());
        for (i, input) in c.inputs.iter().enumerate() {
            let from = match given {
                Some((at, from)) if at == i => Some(from.to_string()),
                _ => {
                    let inside: Vec<Region> = input.within.iter().filter(|w| w.holds(knobs, default)).map(|w| w.region).collect();
                    let mut apis: Vec<&str> = vec![];
                    for f in c.functions.iter().filter(|f| f.reads_input(i)) {
                        match f.domain {
                            Domain::Open => apis.extend(called.iter().filter(|c| f.writes_output(c.0)).map(|c| c.1)),
                            _ => apis.push(place.api),
                        }
                    }
                    apis.sort();
                    apis.dedup();
                    self.provider(input, &inside, &apis, &path)
                }
            };
            match from {
                Some(from) => self.structure.edges.push(link(&from, &format!("{id}.{}", input.name))),
                None if input.need == Need::Always => return None,
                None => {}
            }
        }
        Some(id)
    }
    /// An output of `input`'s type, its functions (if it is open) with code in each of `apis`,
    /// of a node staying in the regions `inside`: sharing values, one a read may be fused of
    /// where there is one, then a generator's, else that of the first component that can be
    /// bound.
    fn provider(&mut self, input: &Port, inside: &[Region], apis: &[&'static str], path: &[&str]) -> Option<String> {
        let fits = |m: &&Made| m.ty == input.typed() && m.inside == inside && apis.iter().all(|a| m.apis.contains(a));
        if let Some(m) = self.made.iter().find(fits) {
            return Some(m.from.clone());
        }
        let parts = self.parts;
        let mut order: Vec<&Part> = parts.iter().filter(|p| !path.contains(&p.0)).collect();
        let fused = |p: &Part| self.sharing && p.1.outputs.iter().position(|o| o.typed() == input.typed()).is_some_and(|o| fuses(&p.1, o));
        order.sort_by_key(|p| (!fused(p), p.2 != Some(Meaning::Generator)));
        for (name, c, _) in order {
            let Some(port) = c.outputs.iter().position(|o| o.typed() == input.typed()) else { continue };
            let out = &c.outputs[port];
            if out.stored_form().is_none() && !apis.iter().all(|a| opens(c, port, a)) {
                continue;
            }
            let staying: Option<Vec<_>> = inside.iter().map(|r| out.within.iter().find(|w| w.region == *r)).collect();
            let Some(staying) = staying else { continue };
            let knobs: Vec<(&str, f64)> = staying.iter().flat_map(|w| w.when.iter().copied()).collect();
            let called: Vec<CalledIn> = apis.iter().map(|a| (port, *a)).collect();
            let was = self.mark();
            match self.node((name, c), &knobs, self.places, &called, None, path) {
                Some(id) => {
                    let from = format!("{id}.{}", out.name);
                    if self.sharing {
                        let (inside, apis) = (inside.to_vec(), apis.to_vec());
                        self.made.push(Made { ty: input.ty, inside, apis, from: from.clone() });
                    }
                    return Some(from);
                }
                None => self.undo(was),
            }
        }
        None
    }
}

/// Whether a read of `c`'s output `port` may be fused, by the facts of the function writing it.
fn fuses(c: &Component, port: usize) -> bool {
    c.functions.iter().any(|f| {
        matches!(f.domain, Domain::Grid(_))
            && f.pure
            && f.writes == [Write::Output { port, how: Out::One }]
            && f.reads.iter().all(|r| matches!(r, Read::Input { how: Access::AtOwn | Access::Calls, .. }))
    })
}

/// Whether `c`'s output `port`, of open functions, has code in `api`.
fn opens(c: &Component, port: usize, api: &str) -> bool {
    c.functions.iter().any(|f| f.domain == Domain::Open && f.writes_output(port) && f.apis.contains(&api))
}

/// The structure of a node (`n0`) of component `name`, `knobs` set, each node on the first of
/// `places` it has code for: its stored outputs shown, each open one through a component reading
/// it (a probe where there is one) at the first place it has code for; `sharing` values, each
/// stored output also through a component reading it at its own index, where there is one.
/// `None` where a needed input has no provider or an output cannot be shown.
fn shown(
    lib: &Library,
    parts: &[Part],
    (name, c): (&'static str, &Component),
    knobs: &[(&str, f64)],
    places: &[Place],
    sharing: bool,
) -> Option<BuiltStructure> {
    let mut w = Wiring::new(lib, parts, places, sharing);
    let read_at = |p: usize| places.iter().copied().find(|x| c.outputs[p].stored_form().is_none() && opens(c, p, x.api));
    let read_at: Vec<Option<Place>> = (0..c.outputs.len()).map(read_at).collect();
    let called: Vec<CalledIn> = read_at.iter().enumerate().filter_map(|(p, x)| Some((p, (*x)?.api))).collect();
    let id = w.node((name, c), knobs, places, &called, None, &[])?;
    let mut shown = vec![];
    for (p, port) in c.outputs.iter().enumerate() {
        let from = format!("{id}.{}", port.name);
        let stored = port.stored_form().is_some();
        if stored {
            shown.push(from.clone());
            if !sharing {
                continue;
            }
        }
        let on: Vec<Place> = if stored { places.to_vec() } else { vec![read_at[p]?] };
        let count = shown.len();
        let probes = parts.iter().filter(|p| p.2 == Some(Meaning::Probe));
        let others = parts.iter().filter(|p| p.2 != Some(Meaning::Probe));
        for (reader, r, _) in probes.chain(others) {
            let reads = |i: usize, f: &FnDecl| match stored {
                true => matches!(f.domain, Domain::Grid(_)) && f.reads.contains(&Read::Input { input: i, how: Access::AtOwn }),
                false => f.domain != Domain::Open && f.reads_input(i),
            };
            let takes = |i: &usize| r.inputs[*i].typed() == port.typed() && r.functions.iter().any(|f| reads(*i, f));
            let Some(at) = (0..r.inputs.len()).find(takes) else { continue };
            let Some(out) = r.outputs.iter().find(|o| o.stored_form().is_some()) else { continue };
            let was = w.mark();
            match w.node((reader, r), &[], &on, &[], Some((at, &from)), &[]) {
                Some(id) => {
                    shown.push(format!("{id}.{}", out.name));
                    break;
                }
                None => w.undo(was),
            }
        }
        if shown.len() == count && !stored {
            return None;
        }
    }
    for (i, from) in shown.iter().enumerate() {
        show(&mut w.structure, &format!("out{i}"), from);
    }
    (!shown.is_empty()).then_some(w.structure)
}

/// The structures a component is run in at `places`, each with what is set in it: its knobs at
/// their defaults, each mode of one (a fault only two knobs' modes together show is not seen: none
/// is known, and pairs grow with the square of the modes), and each feature its outputs support
/// off; and the settings no structure could be made for.
fn settings(
    lib: &Library,
    parts: &[Part],
    part: (&'static str, &Component),
    places: &[Place],
    sharing: bool,
) -> (Vec<(String, BuiltStructure)>, Vec<String>) {
    let mut sets: Vec<Vec<(&str, f64)>> = vec![vec![]];
    sets.extend(part.1.knobs.iter().flat_map(|k| k.modes.iter().map(|m| vec![(k.name, m.value)])));
    let (mut structures, mut not) = (vec![], vec![]);
    for knobs in sets {
        let said = format!("{} {knobs:?}", part.0);
        let Some(structure) = shown(lib, parts, part, &knobs, places, sharing) else {
            not.push(format!("{said}: not run, an input has no provider or an output no reader"));
            continue;
        };
        if knobs.is_empty() {
            let (_, supported) = mr_core::features::apply(&structure, lib).unwrap_or_else(|e| panic!("{said}:\n{structure}{e:?}"));
            for feature in supported.iter().flat_map(|s| &s.supported).collect::<BTreeSet<_>>() {
                // Not requested by the input nodes whose type states it.
                let mut off = structure.clone();
                for i in &mut off.inputs {
                    let port = mr_core::input::stored_type(lib, &i.ty).ok();
                    if port.and_then(|p| p.parts).is_some_and(|p| p.stated.contains(feature)) {
                        i.fields.retain(|f| f.0 != **feature);
                        i.fields.push((feature.to_string(), 0.0));
                    }
                }
                structures.push((format!("{said} {feature} off"), off));
            }
        }
        structures.push((said, structure));
    }
    (structures, not)
}

/// The words of every output of each frame.
type Frames = Vec<Vec<Vec<u32>>>;

/// The program of `structure` and its frames, each on other made values; `None` (said) where a device cannot be opened or lacks
/// what the code needs.
fn run(said: &str, structure: &BuiltStructure, lib: &Library, options: mr_core::Options, last: &Last) -> Option<(mr_core::Program, Frames)> {
    last.store(false, Ordering::SeqCst);
    let mut p = match mr_testing::compile_feeding(structure, lib, options) {
        Ok(p) => p,
        Err(e) if mr_core::compile::unreachable(&e) => {
            eprintln!("SKIPPED: {said}: {e:?}");
            return None;
        }
        Err(e) => panic!("{said}:\n{structure}{e:?}"),
    };
    // A generator that writes no state gives the same in every frame: it is given another seed.
    let still = |c: &Component| {
        mr_core::meta::meaning(lib, c) == Some(Meaning::Generator) && !c.functions.iter().any(|f| f.writes_state())
    };
    let seeded = |c: &Component| c.knobs.iter().any(|k| k.name == "seed");
    let reseeded: Vec<&str> = structure.nodes[1..]
        .iter()
        .filter(|n| lib.component(&n.component).is_some_and(|c| still(&c) && seeded(&c)))
        .map(|n| n.id.as_str())
        .collect();
    let mut frames = vec![];
    for i in 0..FRAMES {
        last.store(i + 1 == FRAMES, Ordering::SeqCst);
        for id in reseeded.iter().filter(|_| i > 0) {
            p.set_knob(id, "seed", (i + 1) as f64).unwrap_or_else(|e| panic!("{said}:\n{structure}{e}"));
        }
        let outputs = p.next_stored().unwrap_or_else(|f| panic!("{said}:\n{structure}{f}"));
        frames.push(outputs.into_iter().map(|(_, words, _)| words.to_vec()).collect());
    }
    Some((p, frames))
}

/// Every function running apart, nothing compared.
fn unfused() -> mr_core::Options {
    mr_core::Options { fuse: false, builds: mr_core::Builds::Wait, swap_checks: 0, ..mr_core::Options::default() }
}

/// A function that does not declare that it writes its node's state changes none: every
/// component of the library with native code, in every structure of [`settings`] (its functions
/// without native code, and what reads them, on a device), over three frames on made inputs. A
/// call of such a function leaves the node's words as they were; made twice instead of once it
/// leaves every frame of the component's outputs, stored or read through another component, as
/// it was (state with no words); made on a node object of the function's own, in the last frame
/// one it was never called on, it leaves them so too (state that doing it again does not change:
/// a cache set once). Not seen: what neither words nor the outputs of three frames show.
#[test]
fn a_function_changes_no_state_it_does_not_declare() {
    // The structures answering on a device find it open.
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let parts = mr_core::meta::meanings(&lib);
    let at = [places(&lib, true), places(&lib, false)].concat();
    let native = |f: &FnDecl| f.apis.iter().any(|a| places(&lib, true).iter().any(|p| p.api == *a));
    let (mut failed, mut structures) = (vec![], 0);
    let (on, seen, last) = (Watched::default(), Arc::new(Mutex::new(Seen::default())), Last::default());
    let with = watched(&lib, &on, &seen, &last);
    for (name, c, _) in parts.iter().filter(|p| p.1.functions.iter().any(native)) {
        let (made, not) = settings(&lib, &parts, (name, c), &at, false);
        failed.extend(not);
        let mut skipped = false;
        for (said, structure) in made {
            let Some((_, once)) = run(&said, &structure, &lib, unfused(), &last) else {
                skipped = true;
                continue;
            };
            structures += 1;
            assert!(once.iter().flatten().any(|words| !words.is_empty()), "{said}: nothing shown\n{structure}");
            let how = [
                (Watch::Twice, "calling its functions that declare no write of state twice"),
                (Watch::Apart, "calling its functions that declare no write of state on nodes of their own"),
            ];
            for (watch, how) in how {
                *on.lock().unwrap() = Some((*name, watch));
                let (_, frames) = run(&said, &structure, &with, unfused(), &last).expect("it ran before");
                if frames != once {
                    failed.push(format!("{said}: {how} changed its outputs"));
                }
            }
        }
        let (called, undeclared) = std::mem::take(&mut *seen.lock().unwrap());
        failed.extend(undeclared.into_iter().map(|u| format!("{name}: {u} and does not declare that it writes its state")));
        for f in c.functions.iter().filter(|f| !skipped && native(f) && !called.contains(f.name)) {
            failed.push(format!("{name}: `{}` was not called", f.name));
        }
    }
    println!("{structures} structures run, {} declarations of the watched library made", with.components_made());
    assert!(structures > 0);
    assert!(with.components_made() <= 2 * parts.len(), "declarations made anew per component watched");
    assert!(failed.is_empty(), "{failed:#?}");
}

/// Code built together changes no state its functions do not declare: every component of the
/// library, in every structure of [`settings`] sharing values so that reads are fused, its built
/// code run again in its unfused form after every frame, on the same nodes
/// ([`mr_core::SwapCheck`]): the outputs of both are equal, and every frame is as it is where
/// nothing runs again. Not seen: a function built nowhere; built code beside which nothing can run
/// (said); state a call again does not change.
#[test]
fn built_code_changes_no_state_its_functions_do_not_declare() {
    let lib = mr_parts::library();
    let parts = mr_core::meta::meanings(&lib);
    let at = places(&lib, true);
    let (mut failed, mut built) = (vec![], BTreeSet::new());
    let (mut fused, mut beside) = (BTreeSet::new(), BTreeSet::new());
    for (name, c, _) in &parts {
        let (made, not) = settings(&lib, &parts, (name, c), &at, true);
        not.iter().for_each(|n| println!("{n} (natively)"));
        for (said, structure) in made {
            let options = |swap_checks| mr_core::Options { fuse: true, swap_checks, ..unfused() };
            let (p, again) = run(&said, &structure, &lib, options(FRAMES as u32), &Last::default()).expect("native");
            if p.swap_checks().is_empty() {
                continue;
            }
            // `node.port` with the node's component (a node made per feature: `node with ..`).
            let named = |at: &str| {
                let (id, rest) = at.split_once('.').expect("node.name");
                let id = id.split(' ').next().expect("a name");
                let node = structure.nodes.iter().find(|n| n.id == id).expect("a node of the structure");
                format!("{}.{rest}", node.component)
            };
            for e in p.edges().iter().filter(|e| e.how == mr_core::EdgeHow::Fused) {
                fused.insert(named(e.edge.split_once(" -> ").expect("an edge").0));
            }
            for s in p.swap_checks() {
                let function = named(&s.function);
                match &s.equal {
                    Ok(_) if s.runs == 0 => {}
                    Ok(1.0) => _ = built.insert(function),
                    Ok(x) => failed.push(format!("{said}: {} built gives {x} of what it gives unfused\n{structure}", s.function)),
                    Err(why) => _ = beside.insert(format!("{function}: {why}")),
                }
            }
            let (_, once) = run(&said, &structure, &lib, options(0), &Last::default()).expect("native");
            if once != again {
                failed.push(format!("{said}: running its built functions again changed later frames\n{structure}"));
            }
        }
    }
    println!("built and run again: {built:?}, with the writers of {fused:?} computed in them");
    println!("not run again: {beside:#?}");
    assert!(!built.is_empty());
    assert!(failed.is_empty(), "{failed:#?}");
}

/// A back end holding words passing everything through to the wrapped API's, reading the state
/// bound to each function back before and after it runs: only what the function declares it
/// writes may change.
struct Reading {
    inner: Box<dyn Backend>,
    /// What the functions run on a device did: every (node, function) run there, itself or
    /// compiled into one that was, and those that changed a state they do not declare they write.
    run: Arc<Mutex<Seen<(String, &'static str)>>>,
    /// The buffers made and their words (no buffer kept alive).
    sizes: Mutex<Vec<(Weak<dyn Any + Send + Sync>, usize)>>,
}

/// A build of the wrapped API's, with its function's name, what runs in it, and which bindings
/// are state (of the node named) it may not change.
struct Watching {
    built: Built,
    name: String,
    runs: Vec<(String, &'static str)>,
    kept: Vec<(usize, String)>,
}

fn watching(b: &Built) -> &Watching {
    b.downcast_ref().expect("built by this back end")
}

impl Reading {
    fn sized(&self, buf: Buf, words: usize) -> Buf {
        self.sizes.lock().unwrap().push((Arc::downgrade(&buf), words));
        buf
    }
    fn state(&self, r: &Watching, binds: &[Option<&Buf>]) -> Vec<Vec<u32>> {
        let sizes = self.sizes.lock().unwrap();
        let of = |b: &Buf| sizes.iter().find(|(w, _)| Weak::as_ptr(w).addr() == Arc::as_ptr(b).addr()).expect("made here").1;
        r.kept.iter().map(|(i, _)| binds[*i].expect("state is bound")).map(|b| self.inner.download(b, of(b))).collect()
    }
}

impl Backend for Reading {
    fn device_name(&self) -> String {
        self.inner.device_name()
    }
    fn offers(&self, plan: &Plan, n: usize, f: usize) -> Result<(), String> {
        self.inner.offers(plan, n, f)
    }
    fn can_fuse(&self, plan: &Plan, reader: (usize, usize), writer: (usize, usize)) -> Result<(), String> {
        self.inner.can_fuse(plan, reader, writer)
    }
    fn build(&self, plan: &Plan, n: usize, f: usize) -> Result<(Built, Vec<Bind>), mr_core::Invalid> {
        let (built, binds) = self.inner.build(plan, n, f)?;
        let writes = plan.nodes[n].decl.functions[f].writes_state();
        let kept = binds.iter().enumerate().filter_map(|(i, b)| match *b {
            Bind::State(m, _) if !(m == n && writes) => Some((i, plan.nodes[m].id.clone())),
            _ => None,
        });
        // Itself, the writers it computes in place and the open functions these call.
        let mut all = vec![(n, f)];
        let mut next = 0;
        while let Some(&(m, g)) = all.get(next) {
            next += 1;
            for r in &plan.nodes[m].decl.functions[g].reads {
                if let Read::Input { input, how } = *r
                    && let Some(slot) = plan.nodes[m].bound[input]
                    && (how == Access::Calls || plan.inline.contains(&(m, g, input)))
                    && !all.contains(&plan.writer[&slot])
                {
                    all.push(plan.writer[&slot]);
                }
            }
        }
        let runs = all.iter().map(|&(m, g)| (plan.nodes[m].id.clone(), plan.nodes[m].decl.functions[g].name)).collect();
        Ok((Box::new(Watching { built, name: plan.name(n, f), runs, kept: kept.collect() }), binds))
    }
    fn source(&self, plan: &Plan, n: usize, f: usize) -> Option<String> {
        self.inner.source(plan, n, f)
    }
    fn build_note(&self, built: &Built) -> String {
        self.inner.build_note(&watching(built).built)
    }
    fn bakes_knobs(&self, plan: &Plan, n: usize) -> bool {
        self.inner.bakes_knobs(plan, n)
    }
    fn run(&self, built: &Built, binds: &[Option<&Buf>], calls: Calls<'_>, extent: [u32; 2], limit: Option<Duration>) {
        let r = watching(built);
        let before = self.state(r, binds);
        self.inner.run(&r.built, binds, calls, extent, limit);
        let after = self.state(r, binds);
        let mut seen = self.run.lock().unwrap();
        seen.0.extend(r.runs.iter().cloned());
        for (k, (_, node)) in r.kept.iter().enumerate() {
            if before[k] != after[k] {
                seen.1.insert(format!("`{}` changed the state of {node}", r.name));
            }
        }
    }
    fn upload(&self, words: &[u32]) -> Buf {
        self.sized(self.inner.upload(words), words.len())
    }
    fn alloc(&self, words: usize) -> Buf {
        self.sized(self.inner.alloc(words), words)
    }
    fn copy(&self, buf: &Buf, words: usize, into: Option<Buf>) -> Buf {
        self.sized(self.inner.copy(buf, words, into), words)
    }
    fn read(&self, bufs: &[(&Buf, usize)], into: &mut [Vec<u32>]) {
        self.inner.read(bufs, into)
    }
}

/// Code on a device changes no state its functions do not declare: every component of the
/// library with code in an API that is not native, at each place such an API reaches, in every
/// structure of [`settings`], apart and (sharing values) fused, over three frames. The state bound
/// to a function's code (of its node, of the nodes whose functions are compiled into it) is all it
/// could change besides its outputs: read back before and after it runs, what is not declared is
/// as it was.
#[test]
fn code_on_a_device_changes_no_state_its_functions_do_not_declare() {
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let parts = mr_core::meta::meanings(&lib);
    let (mut failed, mut structures) = (vec![], 0);
    let ran_on = Arc::new(Mutex::new(Seen::default()));
    for place in places(&lib, false) {
        let mut with = lib.clone();
        let api = &mut with.apis_mut().iter_mut().find(|a| a.0 == place.api).expect("listed").1;
        let inner = api.open.clone();
        let ran = ran_on.clone();
        api.open = mr_core::opener(move |device| Ok(Box::new(Reading { inner: inner(device)?, run: ran.clone(), sizes: Mutex::new(vec![]) })));
        let at = [vec![place], places(&lib, true)].concat();
        let has = |f: &FnDecl| f.apis.contains(&place.api);
        for (name, c, _) in parts.iter().filter(|p| p.1.functions.iter().any(has)) {
            *ran_on.lock().unwrap() = Default::default();
            let mut skipped = false;
            for fuse in [false, true] {
                let (made, not) = settings(&lib, &parts, (name, c), &at, fuse);
                failed.extend(not);
                for (said, structure) in made {
                    match run(&said, &structure, &with, mr_core::Options { fuse, ..unfused() }, &Last::default()) {
                        Some(_) => structures += 1,
                        None => skipped = true,
                    }
                }
            }
            let (ran, undeclared) = std::mem::take(&mut *ran_on.lock().unwrap());
            failed.extend(undeclared.into_iter().map(|u| format!("{name} in {}: {u}", place.api)));
            let ran = |f: &FnDecl| ran.iter().any(|(id, g)| id.split(' ').next() == Some("n0") && *g == f.name);
            for f in c.functions.iter().filter(|f| !skipped && has(f) && !ran(f)) {
                failed.push(format!("{name}: `{}` was not run in {}", f.name, place.api));
            }
        }
    }
    println!("{structures} structures run");
    assert!(failed.is_empty(), "{failed:#?}");
}

/// Technique `name` narrowed: its nodes accept less than the original, failing on a value of
/// input `input` outside `region`; with the region stated on that input when `stated`.
fn narrowed(name: &'static str, input: usize, region: Region, stated: bool) -> Component {
    let lib = mr_parts::library();
    let mut c = lib.component(name).unwrap();
    // Its native code alone: the wrapper watches what native code is fed, and only native
    // placements are judged, so none on another device is checked for nothing.
    let native = |a: &&str| lib.apis().iter().any(|(n, d)| n == a && d.facts.native);
    c.functions.iter_mut().for_each(|f| f.apis.retain(native));
    c.code.retain(|(a, _)| native(a));
    let new = c.new.clone();
    if stated {
        c.inputs[input] = c.inputs[input].clone().within(region, &[]);
    }
    c.new = mr_core::node_maker(move |k| {
        let drop = move |_: usize, io: &Io| {
            if let Some(v) = io.value(input) {
                assert!(region.contains(v), "planted: a value of input {input} outside the region `{}`", region.name);
            }
            false
        };
        Box::new(Planted::dropping(new(k), drop))
    });
    c
}

/// A planted region is respected: a technique of the library wrapped to accept only values of
/// one input inside a region some generator can stay inside (and failing on any other) is
/// scored at every native placement, the score naming the region; the same wrapping without
/// the region stated fails there, so the generators were asked.
#[test]
fn a_planted_region_is_respected() {
    let mut lib = mr_parts::library();
    let apis = lib.apis().to_vec();
    let native = |api: &str| apis.iter().any(|(n, d)| *n == api && d.facts.native);
    let regions: Vec<Region> = lib.components().iter().filter(|(_, c)| meaning(&lib, &c()) == Some(Meaning::Generator)).flat_map(|(n, c)| {
        let c = c();
        let default = |k: &str| c.knobs.iter().find(|d| d.name == k).expect("declared").default_value();
        // Only regions it stays inside under a setting of its own: at its defaults it may leave
        // them, so a technique not stating one is seen fed outside. A stored output's first
        // frame at the defaults shows whether they do leave it (the size it gives may lie inside).
        let own = |w: &&mr_core::Within| w.when.iter().any(|&(k, v)| default(k) != v);
        let first = |p: &mr_core::Port| {
            let stored = p.stored_form()?;
            let mut g = BuiltStructure { nodes: vec![node_of("g", n)], ..BuiltStructure::default() };
            show(&mut g, "out", &format!("g.{}", p.name));
            let mut program = mr_testing::compile_feeding(&g, &lib, Default::default()).ok()?;
            Some((stored.download)(&program.next_values().unwrap_or_else(|f| panic!("{g}{f}")).remove(0).words, None, stored.held))
        };
        c.outputs.iter().flat_map(|p| {
            let value = first(p);
            p.within.iter().filter(own).map(|w| w.region.at(default)).filter(move |r| !value.as_ref().is_some_and(|v| r.contains(v)))
        }).collect::<Vec<_>>()
    }).collect();
    assert!(!regions.is_empty(), "no generator states a region it can stay inside");
    let (name, input, region) = lib
        .components()
        .iter()
        .find_map(|(name, make)| {
            let c = make();
            if meaning(&lib, &c) != Some(Meaning::Compared) || !has_reference(&lib, &c) || !c.functions.iter().all(|f| f.apis.iter().any(|a| native(a))) {
                return None;
            }
            c.inputs.iter().enumerate().find_map(|(i, p)| regions.iter().find(|r| (r.ty)() == p.typed() && p.within.is_empty()).map(|r| (*name, i, *r)))
        })
        .expect("a technique with an input some generator's region is of");
    let sampling = Sampling { seeds: vec![1], frames: 2, ways: Sampling::WAYS };
    for stated in [true, false] {
        lib.components_mut().retain(|(n, _)| *n != "narrowed");
        lib.components_mut().push(("narrowed", mr_core::component_maker(move || narrowed(name, input, region, stated))));
        let scores: Vec<_> = check(&lib, "narrowed", &sampling).into_iter().filter(|s| native(s.placement.split(' ').next().unwrap())).collect();
        assert!(!scores.is_empty(), "{name} has no native placement");
        for s in &scores {
            println!("{name}, region {} stated: {stated}: {s}", region.name);
            if stated {
                assert!(s.outcome.is_ok() && s.to_string().contains(region.name), "{s}");
            } else {
                assert!(s.outcome.as_ref().is_err_and(|e| e.why.contains("outside the region")), "{s}");
            }
        }
    }
}

/// A technique whose region takes a knob's value: its name, the input, the region as it states
/// it, the knob's value, and the number the region is stated with in place of the knob, if any.
type Numbered = (&'static str, usize, Region, f64, Option<f64>);

/// Of the values a planted technique was fed in native code: how many there were, and how many
/// of those lay outside the region at the knob's library default.
type Fed = Arc<Mutex<(usize, usize)>>;

/// How a technique whose region takes a knob's value is checked: as it is (`None`), or with
/// the knob's value and, if any, the number the region is stated with in its place.
type At = Option<(f64, Option<f64>)>;

/// How a component is checked: as it is (`None`), or as a reference's case knob set to a mode
/// and stated as another (the knob, the mode, the stated mode's name).
type SetAs = Option<(&'static str, Mode, &'static str)>;

/// That technique, the knob's default and the region's number as set; native code holds every
/// value it is fed against the region at the knob's value, counting in `fed` those outside it
/// at `own` (the knob's default in the library).
fn numbered((name, input, region, value, stated): Numbered, own: f64, fed: Fed) -> Component {
    let Takes::Knob(knob) = region.takes else { panic!("takes no knob's value") };
    let mut c = mr_parts::library().component(name).unwrap();
    let (new, within) = (c.new.clone(), c.inputs[input].within.clone());
    c.knobs.iter_mut().find(|k| k.name == knob).expect("declared").default = Some(value);
    if let Some(n) = stated {
        for w in c.inputs[input].within.iter_mut().filter(|w| w.region == region) {
            w.region.takes = Takes::Number(n);
        }
    }
    c.new = mr_core::node_maker(move |k| {
        // In a mode the region does not hold in, it is fed anything.
        let holds = within.iter().any(|w| w.region == region && w.holds(&k.values, |_| f64::NAN));
        let fed = fed.clone();
        let drop = move |_: usize, io: &Io| {
            if let Some(v) = io.value(input).filter(|_| holds) {
                let at = |n: f64| region.at(|_| n).contains(v);
                assert!(at(stated.unwrap_or(value)), "planted: a value outside the region `{}` it was asked inside", region.name);
                let mut fed = fed.lock().unwrap();
                *fed = (fed.0 + 1, fed.1 + usize::from(!at(own)));
            }
            false
        };
        Box::new(Planted::dropping(new(k), drop))
    });
    c
}

/// A region taking a knob's value follows it: of every technique stating one, at the knob's
/// default every score is the library's own and every value fed lies inside; at a larger value
/// the values sampled are the wider region's (some outside the default's, all inside the wider)
/// and the technique is scored on every API; with the wider region's values and the knob at its
/// default the technique refuses them on every API.
#[test]
fn a_region_takes_its_number_from_a_knob() {
    let lib = mr_parts::library();
    let found: Vec<Numbered> = lib
        .components()
        .iter()
        .filter_map(|(name, make)| {
            let c = make();
            (meaning(&lib, &c) == Some(Meaning::Compared)).then_some(())?;
            c.inputs.iter().enumerate().find_map(|(i, p)| {
                let r = p.within.iter().map(|w| w.region).find(|r| matches!(r.takes, Takes::Knob(_)))?;
                let Takes::Knob(knob) = r.takes else { unreachable!() };
                let default = c.knobs.iter().find(|k| k.name == knob).expect("declared").default_value();
                Some((*name, i, r, default, None))
            })
        })
        .collect();
    assert!(!found.is_empty(), "no technique states a region taking a knob's value");
    let sampling = Sampling { seeds: vec![1, 2], frames: 2, ways: Sampling::WAYS };
    // Of each technique, its own scores (`None`) and those at each value the knob is set to and
    // the region is stated with: checked at once first, judged after in order.
    let jobs: Vec<(usize, At)> = (0..found.len())
        .flat_map(|i| {
            let (default, wide) = (found[i].3, 1000.0 * found[i].3);
            [None, Some((default, None)), Some((wide, None)), Some((default, Some(wide)))].map(|how| (i, how))
        })
        .collect();
    let checked = mr_core::check::each_at_once(&jobs, |&(i, how)| {
        let (name, input, region, default, _) = found[i];
        let inside = |s: &Score| s.regions.iter().any(|(_, r)| *r == region.name);
        let Some((value, stated)) = how else {
            return (check(&mr_parts::library(), name, &sampling).into_iter().filter(inside).collect::<Vec<_>>(), (0, 0));
        };
        let fed: Fed = Arc::default();
        let mut lib = lib.clone();
        let counted = fed.clone();
        lib.components_mut().push(("numbered", mr_core::component_maker(move || numbered((name, input, region, value, stated), default, counted.clone()))));
        let scores: Vec<Score> = check(&lib, "numbered", &sampling).into_iter().filter(inside).collect();
        let fed = *fed.lock().unwrap();
        (scores, fed)
    });
    let mut checked = checked.into_iter();
    for (name, _, region, default, _) in found {
        let wide = 1000.0 * default;
        // Its jobs above, in their order.
        let mut next = || checked.next().expect("checked");
        let (own, _) = next();
        let apis: Vec<&str> = own.iter().map(|s| s.placement.split(' ').next().unwrap()).collect();
        for api in lib.component(name).unwrap().functions.into_iter().flat_map(|f| f.apis) {
            assert!(apis.contains(&api), "{name}: not scored on {api}");
        }
        let (same, fed) = next();
        assert!(fed.0 > 0 && fed.1 == 0, "{name}: {fed:?}");
        assert_eq!(own.len(), same.len(), "{name}");
        for (a, b) in own.iter().zip(&same) {
            let [x, y] = [a, b].map(|s| s.outcome.as_ref().unwrap_or_else(|e| panic!("{s}: {e}")));
            assert_eq!((x.equal, x.total), (y.equal, y.total), "{b}");
        }
        let (wider, fed) = next();
        assert!(fed.1 > 0, "{name}: nothing outside the default's region sampled ({fed:?})");
        assert_eq!(own.len(), wider.len(), "{name}");
        for s in &wider {
            println!("{region:?} of {name} at {wide}: {s}");
            assert!(s.outcome.as_ref().is_ok_and(|i| i.total > 0), "{s}");
        }
        let (refused, _) = next();
        assert_eq!(own.len(), refused.len(), "{name}");
        for s in &refused {
            println!("{name}, its values from {wide}, its knob {default}: {s}");
            assert!(s.outcome.as_ref().is_err_and(|e| e.why.contains("refused")), "{s}");
        }
    }
}

/// A region taking the value of a knob its component does not declare is refused, naming both.
#[test]
fn a_region_of_an_undeclared_knob_is_refused() {
    fn undeclared() -> Component {
        let lib = mr_parts::library();
        let mut c = lib.components().iter().map(|(_, c)| c()).find(|c| c.inputs.iter().any(|p| p.within.iter().any(|w| matches!(w.region.takes, Takes::Knob(_))))).expect("a region taking a knob's value");
        for w in c.inputs.iter_mut().flat_map(|p| &mut p.within) {
            w.region.takes = Takes::Knob("undeclared");
        }
        c
    }
    let mut lib = mr_parts::library();
    lib.components_mut().push(("planted", mr_core::component_maker(undeclared)));
    let said = mr_core::meta::refused(&lib);
    assert!(said.len() == 1 && said[0].contains("`planted`") && said[0].contains("knob `undeclared`"), "{said:?}");
}

/// A planted source: each frame its outputs are the inputs of a contract's case (its name and
/// the case).
struct Source(&'static str, usize);

impl DynNode for Source {
    fn call(&mut self, _: usize, io: &mut Io) {
        let (name, case) = (self.0, self.1);
        let mut cases = (mr_parts::library().component(name).unwrap().known)();
        for (i, v) in std::mem::take(&mut cases[case].frames[0].inputs).into_iter().enumerate() {
            io.put_value(i, v.expect("a value per input"));
        }
    }
}

/// A source (code in the library's first native API only) of a node type contract `name` checks,
/// giving the inputs of its case `case`.
fn breaking(name: &'static str, case: usize) -> Component {
    let lib = mr_parts::library();
    let native = lib.apis().iter().find(|(_, d)| d.facts.native).expect("a native API").0;
    let contract = lib.component(name).unwrap();
    let made = lib.made();
    let checked = |c: &&Component| c.inputs.is_empty() && mr_core::check::references_of(&lib, c).contains(&name);
    let source = made.parts.iter().map(|p| &p.component).find(checked).expect("a source it checks");
    let named = |p: &Port| source.outputs.iter().find(|o| o.typed() == p.typed()).expect("an output of each type it takes").name;
    let functions = (0..contract.inputs.len())
        .map(|p| {
            let port = &contract.inputs[p];
            let (domain, how) = match port.stored_form() {
                None => (Domain::Open, Out::Callable),
                Some(_) => (Domain::Once, Out::Emit),
            };
            FnDecl { name: "out", domain, reads: vec![], writes: vec![Write::Output { port: p, how }], pure: true, apis: vec![native], chooses: None, band: 1 }
        })
        .collect();
    let mut planted = Component {
        doc: "a planted source",
        is: source.is,
        inputs: vec![],
        // Each giving the parts its input reads (a port of members gives the members read).
        outputs: contract
            .inputs
            .iter()
            .map(|p| Port { name: named(p), within: vec![], gives: p.reads.iter().map(|r| r.0).collect(), reads: vec![], ..p.clone() })
            .collect(),
        knobs: vec![],
        functions,
        new: mr_core::node_maker(move |_| Box::new(Source(name, case))),
        code: vec![],
        meta: &[],
        probes: None,
        known: mr_core::known_maker(mr_core::known::none),
        cases: Default::default(),
        loss: Default::default(),
        settles: None,
    };
    planted.meta = compared(&lib, &planted);
    planted
}

/// The references a source's type declares check it are exactly those taking its outputs whose
/// every output is of breaches (a kept value, zero words, told from another as a breach only).
#[test]
fn the_declared_checks_of_every_source_are_the_contracts_of_its_outputs() {
    let lib = mr_parts::library();
    assert_eq!(mr_core::meta::refused(&lib), Vec::<String>::new());
    let types = |ports: &[Port]| {
        let mut t: Vec<_> = ports.iter().map(|p| p.typed()).collect();
        t.sort();
        t
    };
    let breaches = |p: &Port| {
        p.stored_form().is_some_and(|s| s.measure.is_some_and(|m| {
            let d = m(&vec![0; s.words], &vec![1; s.words], s.held);
            !d.is_empty() && d.iter().all(|d| d.kind == "breach")
        }))
    };
    let mut found = 0;
    let made = lib.made();
    let of_breaches = |p: &&mr_core::meta::Part| p.meaning == Some(Meaning::Reference) && !p.component.outputs.is_empty() && p.component.outputs.iter().all(breaches);
    let of_breaches: Vec<_> = made.parts.iter().filter(of_breaches).map(|p| (p.name, types(&p.component.inputs))).collect();
    for (name, c) in made.parts.iter().map(|p| (p.name, &p.component)).filter(|(_, c)| c.inputs.is_empty()) {
        let given = types(&c.outputs);
        let contracts: Vec<&str> = of_breaches.iter().filter(|(_, t)| *t == given).map(|(r, _)| *r).collect();
        println!("{name}: {contracts:?}");
        assert_eq!(mr_core::check::references_of(&lib, c), contracts, "{name}");
        found += contracts.len();
    }
    assert!(found > 0, "no source with a contract in the library");
}

/// A planted contract breach of a source is caught: for every contract of the library, a
/// source giving the inputs of its first known answer that expects a breach (on that case's
/// screen) scores below 100 % against it, counted as breaches.
#[test]
fn a_planted_contract_breach_is_caught() {
    let lib = mr_parts::library();
    let contracts = contracts(&lib);
    assert!(!contracts.is_empty(), "no contract in the library");
    for name in contracts {
        let c = lib.component(name).unwrap();
        let cases = (c.known)();
        let breaching = |k: &Known| {
            k.frames[0].expect.iter().zip(&c.outputs).any(|(e, port)| match (e, port.stored_form()) {
                (Some(Expect::Stored(v)), Some(s)) => (s.upload)(v).iter().any(|w| *w != 0),
                _ => false,
            })
        };
        let case = cases.iter().position(breaching).unwrap_or_else(|| panic!("{name}: no known answer expects a breach"));
        let mut planted = lib.clone();
        planted.components_mut().push(("breaking", mr_core::component_maker(move || breaking(name, case))));
        let sampling = Sampling { seeds: vec![1], frames: 2, ways: Sampling::WAYS };
        let scores = check(&planted, "breaking", &sampling);
        assert!(scores.iter().any(|s| s.outcome.is_ok()), "{name}: {:?}", scores.iter().map(ToString::to_string).collect::<Vec<_>>());
        for s in scores.iter().filter(|s| s.outcome.is_ok()) {
            println!("{s}");
            assert_eq!(s.reference, name);
            let ideal = s.outcome.as_ref().unwrap();
            assert!(ideal.fraction() < 1.0 && ideal.outputs.iter().any(|o| o.kinds.iter().any(|k| k.name != mr_core::check::MISSING)), "{s}");
        }
    }
}

/// Planted: a technique whose code for an API not native does not build, its native form sound
/// ([`mr_testing::unbuildable`]): each of its scores there is a failure of the guard, said with
/// the compiler's words (never a score not checked), the native ones score; mended, none fails.
/// Where that API's device cannot be opened its scores there are not checked, said so.
#[test]
fn a_technique_whose_code_does_not_build_fails() {
    let lib = changing::library();
    let name = KEPT;
    let (api, broken, mended) = mr_testing::unbuildable(&lib, name);
    let sampling = Sampling { seeds: vec![1], frames: 1, ways: Sampling::WAYS };
    let empty = mr_core::guard::Records::default();
    let there = |s: &Score| s.placement.starts_with(&format!("{api} on "));
    let scores = check(&broken, name, &sampling);
    let shown = |scores: &[Score]| scores.iter().map(ToString::to_string).collect::<Vec<_>>();
    assert!(scores.iter().any(there) && scores.iter().filter(|s| !there(s)).all(|s| s.outcome.is_ok()), "{:#?}", shown(&scores));
    let judged = empty.judge(&lib, &scores);
    if scores.iter().filter(|s| there(s)).all(|s| s.outcome.as_ref().is_err_and(|e| e.unreachable)) {
        assert!(mr_core::guard::failures(&judged).is_empty());
        return eprintln!("SKIPPED: {api} cannot be reached here");
    }
    assert!(scores.iter().filter(|s| there(s)).all(|s| s.outcome.as_ref().is_err_and(|e| !e.unreachable && e.why.contains("this is not"))), "{:#?}", shown(&scores));
    let failures = mr_core::guard::failures(&judged);
    println!("{}", failures.join("\n"));
    assert!(failures.len() == scores.iter().filter(|s| there(s)).count() && failures.iter().all(|f| f.contains(": failed: ")), "{failures:#?}");
    let scores = check(&mended, name, &sampling);
    assert!(scores.iter().all(|s| s.outcome.is_ok()), "{:#?}", shown(&scores));
    assert!(mr_core::guard::failures(&empty.judge(&lib, &scores)).is_empty());
}

/// Planted: every technique whose reference gives itself a part its type would give in its place
/// ([`mr_core::Follows`]: a thin hit's exit), left without that part: refused, naming the
/// output, the part and the reference, never scored with the part unasked and its readers
/// given what the type says of it.
#[test]
fn a_technique_forgetting_a_part_its_type_would_give_is_refused() {
    let lib = mr_parts::library();
    let sampling = Sampling { seeds: vec![1], frames: 1, ways: Sampling::WAYS };
    let mut planted = 0;
    for p in lib.made().parts.iter().filter(|p| p.meaning == Some(Meaning::Compared)) {
        let mut c = p.component.clone();
        let Some((output, part)) = c.outputs.iter_mut().find_map(|o| {
            let follows = o.follows?.parts;
            let k = o.gives.iter().position(|g| follows.contains(g))?;
            Some((o.name, o.gives.remove(k)))
        }) else {
            continue;
        };
        planted += 1;
        let mut l = lib.clone();
        l.components_mut().iter_mut().find(|(n, _)| *n == p.name).unwrap().1 = mr_core::component_maker(move || c.clone());
        let scores = check(&l, p.name, &sampling);
        let said: Vec<String> = scores.iter().map(ToString::to_string).collect();
        let named = |s: &Score| s.outcome.as_ref().is_err_and(|e| !e.unreachable && [output, part, s.reference.as_str()].iter().all(|n| e.why.contains(&format!("`{n}`"))));
        assert!(!scores.is_empty() && scores.iter().all(named), "{} without `{part}`: {said:#?}", p.name);
        println!("{}", said.join("\n"));
    }
    assert!(planted > 0, "no technique gives a part its type would give");
}

/// Planted: a technique one of whose functions lists an API the library lacks, and one with
/// code for an API (not native) none of its functions lists: each refused in plain words naming
/// the API, by the library and by its check (one failed score, a failure of the guard).
#[test]
fn a_component_naming_an_api_wrongly_is_refused() {
    let lib = mr_parts::library();
    let made = lib.made();
    let native = |a: &str| lib.apis().iter().any(|(n, d)| *n == a && d.facts.native);
    let (name, c, api) = made
        .parts
        .iter()
        .filter(|p| p.meaning == Some(Meaning::Compared))
        .find_map(|p| Some((p.name, p.component.clone(), p.component.code.iter().map(|(a, _)| *a).find(|a| !native(a))?)))
        .expect("a technique with code for an API not native");
    let with = |c: Component| {
        let mut l = lib.clone();
        l.components_mut().iter_mut().find(|(n, _)| *n == name).unwrap().1 = mr_core::component_maker(move || c.clone());
        l
    };
    let mut typo = c.clone();
    typo.functions[0].apis.push("no_such_api");
    let mut stray = c.clone();
    for f in &mut stray.functions {
        f.apis.retain(|a| *a != api);
    }
    let sampling = Sampling { seeds: vec![1], frames: 1, ways: Sampling::WAYS };
    for (planted, said) in [(with(typo), ["`no_such_api`", "lacks"]), (with(stray), [&format!("`{api}`"), "none of its functions lists"])] {
        let why = mr_core::meta::refusal(&planted, name, &planted.component(name).unwrap()).expect("refused");
        println!("{why}");
        assert!(said.iter().all(|s| why.contains(s)), "{why}");
        assert!(mr_core::meta::refused(&planted).contains(&why));
        let scores = check(&planted, name, &sampling);
        let failed = mr_core::guard::failures(&mr_core::guard::Records::default().judge(&lib, &scores));
        assert!(scores.len() == 1 && failed.len() == 1 && failed[0].contains(&why), "{failed:#?}");
    }
}

/// Planted: a technique ([`KEPT`]) whose code for an API not native does not build, that API, the
/// library so and mended, and its input's generator: a copy of the generator differs from it
/// only in where it runs.
fn fed_by_a_generator(lib: &Library) -> (&'static str, &'static str, Library, Library, Component) {
    let (api, broken, mended) = mr_testing::unbuildable(lib, KEPT);
    (KEPT, api, broken, mended, lib.component(changing::SOURCE).expect("listed"))
}

/// `l` with technique `name`'s first input listing the generators `first` before its own.
fn listing_first(l: &mut Library, name: &str, first: &[&'static str]) {
    let entry = l.components_mut().iter_mut().find(|(n, _)| *n == name).expect("listed");
    let mut c = (entry.1)();
    let own = c.inputs[0].generators;
    c.inputs[0].generators = Box::leak(first.iter().chain(own).copied().collect::<Vec<_>>().into_boxed_slice());
    entry.1 = mr_core::component_maker(move || c.clone());
}

/// Planted: a technique whose code for an API not native does not build ([`fed_by_a_generator`]),
/// its first input fed besides by a planted provider running only in an API whose device cannot
/// be opened ([`mr_testing::unopenable`]; a copy of its generator). At the unbuilt API
/// the check fails with the compiler's words, the unreachable way set aside, not hiding the
/// fault; mended, it scores; mended and fed only by the planted provider, it is not checked.
#[test]
fn a_fault_found_one_way_is_not_hidden_by_a_way_not_reachable_here() {
    if std::env::var(mr_core::compile::REQUIRE_GPU).is_ok_and(|v| v == "1") {
        // Under the requirement no device is "not reachable here": the planted one is a fault
        // (guard.rs a_device_that_cannot_be_opened_is_unchecked_unless_required shows both ways).
        return eprintln!("SKIPPED: {}=1 leaves nothing unreachable here", mr_core::compile::REQUIRE_GPU);
    }
    let lib = changing::library();
    let (name, api, broken, mended, provider) = fed_by_a_generator(&lib);
    let ty = lib.component(name).unwrap().inputs[0].typed();
    let gives = |c: &Component| c.outputs.iter().any(|o| o.typed() == ty);
    let mut planted = provider.clone();
    for f in &mut planted.functions {
        f.apis = vec!["unopenable"];
    }
    planted.code.clear();
    let plant = |mut l: Library, only: bool| {
        l.apis_mut().push(mr_testing::unopenable(&lib));
        if only {
            l.components_mut().retain(|(_, m)| !gives(&m()));
        }
        let c = planted.clone();
        l.components_mut().insert(0, ("planted_unreachable", mr_core::component_maker(move || c.clone())));
        listing_first(&mut l, name, &["planted_unreachable"]);
        l
    };
    let sampling = Sampling { seeds: vec![1], frames: 1, ways: Sampling::WAYS };
    let there = |s: &&Score| s.placement.starts_with(&format!("{api} on "));
    let shown = |scores: &[Score]| scores.iter().map(ToString::to_string).collect::<Vec<_>>();
    let unreachable = |s: &Score| s.outcome.as_ref().is_err_and(|e| e.unreachable && e.why.contains("planted: no such device"));
    let scores = check(&plant(mended.clone(), false), name, &sampling);
    if scores.iter().filter(there).all(|s| s.outcome.as_ref().is_err_and(|e| e.unreachable)) {
        return eprintln!("SKIPPED: {api} cannot be reached here");
    }
    assert!(scores.iter().all(|s| s.outcome.is_ok()), "{:#?}", shown(&scores));
    let scores = check(&plant(broken, false), name, &sampling);
    println!("{:#?}", shown(&scores));
    let fault = |s: &&Score| s.outcome.as_ref().is_err_and(|e| !e.unreachable && e.why.contains("this is not") && !e.why.contains("planted: no such device"));
    assert!(scores.iter().any(|s| there(&s)) && scores.iter().filter(there).all(|s| fault(&s)), "{:#?}", shown(&scores));
    assert!(!mr_core::guard::failures(&mr_core::guard::Records::default().judge(&lib, &scores)).is_empty());
    let scores = check(&plant(mended, true), name, &sampling);
    println!("{:#?}", shown(&scores));
    assert!(!scores.is_empty() && scores.iter().all(unreachable), "{:#?}", shown(&scores));
}

/// Planted: the technique of [`a_fault_found_one_way_is_not_hidden_by_a_way_not_reachable_here`],
/// its first input fed besides by two copies of a provider of that type: one running only in an
/// API whose device cannot be opened ([`mr_testing::unopenable`]), one with code in no API (its
/// functions list none), left to the compiler refused as a way that does not fit
/// ([`mr_core::Invalid::unfit`]). Fed only by both, the check is not checked and a recorded key
/// of it is not gone; fed only by the one with no code, it fails, saying so; with the library's
/// providers too, mended it scores, its code broken it fails with the compiler's words.
#[test]
fn a_way_that_does_not_fit_is_set_aside_only_beside_one_not_reachable_here() {
    if std::env::var(mr_core::compile::REQUIRE_GPU).is_ok_and(|v| v == "1") {
        // Under the requirement no device is "not reachable here": the planted one is a fault
        // (guard.rs a_device_that_cannot_be_opened_is_unchecked_unless_required shows both ways).
        return eprintln!("SKIPPED: {}=1 leaves nothing unreachable here", mr_core::compile::REQUIRE_GPU);
    }
    let lib = changing::library();
    let (name, api, broken, mended, provider) = fed_by_a_generator(&lib);
    let ty = lib.component(name).unwrap().inputs[0].typed();
    let gives = |c: &Component| c.outputs.iter().any(|o| o.typed() == ty);
    let copy = |apis: Vec<&'static str>| {
        let mut c = provider.clone();
        for f in &mut c.functions {
            f.apis = apis.clone();
        }
        c.code.clear();
        c
    };
    let (unopened, codeless) = (copy(vec!["unopenable"]), copy(vec![]));
    let mut with_api = lib.clone();
    with_api.apis_mut().push(mr_testing::unopenable(&lib));
    assert!(with_api.apis().iter().all(|(a, _)| !with_api.has_code(&codeless, a)), "the copy has code somewhere");
    let plant = |mut l: Library, unreachable: bool, only: bool| {
        l.apis_mut().push(mr_testing::unopenable(&lib));
        if only {
            l.components_mut().retain(|(_, m)| !gives(&m()));
        }
        let planted = [("planted_codeless", codeless.clone())].into_iter().chain(unreachable.then(|| ("planted_unreachable", unopened.clone())));
        let names: Vec<&'static str> = planted.clone().map(|(n, _)| n).rev().collect();
        for (n, c) in planted {
            l.components_mut().insert(0, (n, mr_core::component_maker(move || c.clone())));
        }
        listing_first(&mut l, name, &names);
        l
    };
    let sampling = Sampling { seeds: vec![1], frames: 1, ways: Sampling::WAYS };
    let there = |s: &&Score| s.placement.starts_with(&format!("{api} on "));
    let shown = |scores: &[Score]| scores.iter().map(ToString::to_string).collect::<Vec<_>>();
    let scores = check(&plant(mended.clone(), true, false), name, &sampling);
    if scores.iter().filter(there).all(|s| s.outcome.as_ref().is_err_and(|e| e.unreachable)) {
        return eprintln!("SKIPPED: {api} cannot be reached here");
    }
    assert!(scores.iter().all(|s| s.outcome.is_ok()), "{:#?}", shown(&scores));
    let scores = check(&plant(mended.clone(), true, true), name, &sampling);
    println!("{:#?}", shown(&scores));
    let unreachable = |s: &Score| s.outcome.as_ref().is_err_and(|e| e.unreachable && e.why.contains("planted: no such device"));
    assert!(!scores.is_empty() && scores.iter().all(unreachable), "{:#?}", shown(&scores));
    let mut record = mr_core::guard::Records::default();
    let kept = mr_core::guard::key(&scores[0]);
    record.scores.insert(kept.clone(), vec![]);
    let judged = record.judge(&lib, &scores);
    assert!(mr_core::guard::failures(&judged).is_empty(), "{:?}", mr_core::guard::failures(&judged));
    assert!(judged.iter().any(|j| j.key == kept && matches!(j.verdict, mr_core::guard::Verdict::Unchecked(_))), "{judged:#?}");
    let scores = check(&plant(mended, false, true), name, &sampling);
    println!("{:#?}", shown(&scores));
    let unfit = |s: &Score| s.outcome.as_ref().is_err_and(|e| !e.unreachable && e.why.contains("code"));
    assert!(!scores.is_empty() && scores.iter().all(unfit), "{:#?}", shown(&scores));
    assert!(!mr_core::guard::failures(&mr_core::guard::Records::default().judge(&lib, &scores)).is_empty());
    let scores = check(&plant(broken, true, false), name, &sampling);
    println!("{:#?}", shown(&scores));
    let fault = |s: &&Score| s.outcome.as_ref().is_err_and(|e| !e.unreachable && e.why.contains("this is not") && !e.why.contains("planted: no such device"));
    assert!(scores.iter().any(|s| there(&s)) && scores.iter().filter(there).all(|s| fault(&s)), "{:#?}", shown(&scores));
    assert!(!mr_core::guard::failures(&mr_core::guard::Records::default().judge(&lib, &scores)).is_empty());
}

/// Planted: a technique whose code for an API chooses by `$if INPUT.NAME`, the chosen branch made
/// not to build, fed by a part offering NAME and one not, in both orders (which way compiles
/// first, said by what fed it, differs): the check fails with the compiler's words wherever the
/// API is reached, though a way compiles; mended it scores.
#[test]
fn a_fault_in_code_one_provider_chooses_fails_in_either_order() {
    let lib = mr_parts::library();
    let b = mr_testing::unbuildable_branch(&lib);
    let sampling = Sampling { seeds: vec![1], frames: 1, ways: Sampling::WAYS };
    let there = |s: &&Score| s.placement.starts_with(&format!("{} on ", b.api));
    let shown = |scores: &[Score]| scores.iter().map(ToString::to_string).collect::<Vec<_>>();
    for offering_first in [true, false] {
        let scores = check(&b.library(&lib, false, offering_first), b.name, &sampling);
        if scores.iter().filter(there).all(|s| s.outcome.as_ref().is_err_and(|e| e.unreachable)) {
            return eprintln!("SKIPPED: {} cannot be reached here", b.api);
        }
        assert!(scores.iter().all(|s| s.outcome.is_ok()), "{:#?}", shown(&scores));
        let (first, second) = if offering_first { (b.offering, b.plain) } else { (b.plain, b.offering) };
        let fed = |s: &&Score| s.outcome.as_ref().is_ok_and(|i| i.fed.iter().flatten().any(|f| f.starts_with(first)) && !i.fed.iter().flatten().any(|f| f.starts_with(second)));
        assert!(scores.iter().find(there).is_some_and(|s| fed(&s)), "fed first by {first}: {:#?}", shown(&scores));
        let scores = check(&b.library(&lib, true, offering_first), b.name, &sampling);
        println!("{:#?}", shown(&scores));
        let fault = |s: &&Score| s.outcome.as_ref().is_err_and(|e| !e.unreachable && e.why.contains("this is not"));
        assert!(scores.iter().any(|s| there(&s)) && scores.iter().filter(there).all(|s| fault(&s)), "{:#?}", shown(&scores));
        assert!(!mr_core::guard::failures(&mr_core::guard::Records::default().judge(&lib, &scores)).is_empty());
    }
}

/// Each score of `broken` at a placement in `api` beside the score of `mended` of the same key
/// but the words `planted` (the choice planted in `broken`, which `mended` does not make, so a
/// key of a technique making choices of its own names it in `broken` only; a key names no
/// provider, and the planted libraries differ in providers): both run (else none); `mended` scoring
/// at every key `broken` has.
fn beside<'a>(broken: &'a [Score], mended: &'a [Score], api: &str, planted: &str) -> Vec<(&'a Score, f64, f64)> {
    let key = mr_core::guard::key;
    let there = |s: &&Score| s.placement.starts_with(&format!("{api} on "));
    let mut pairs = vec![];
    for b in broken.iter().filter(there) {
        let want = key(b).replace(&format!("; {planted}"), "");
        let m = mended.iter().find(|m| key(m) == key(b) || key(m) == want).unwrap_or_else(|| panic!("no mended score of {}", key(b)));
        if let (Ok(bi), Ok(mi)) = (&b.outcome, &m.outcome) {
            pairs.push((b, bi.fraction(), mi.fraction()));
        }
    }
    pairs
}

/// Planted: a technique whose node gives stale values only where its input's provider offers a
/// function (chosen as native code chooses), fed by a provider not offering it first and one
/// offering it second: the variant the second makes scores below the technique's own there,
/// every other as the technique; mended, it scores as the technique in both.
#[test]
fn a_wrong_value_in_code_a_provider_that_is_not_first_chooses_scores_lower() {
    let lib = mr_parts::library();
    let b = mr_testing::stale_branch(&lib);
    let sampling = Sampling { seeds: vec![1], frames: 3, ways: Sampling::WAYS };
    let mended = check(&b.library(&lib, false, false), b.name, &sampling);
    let broken = check(&b.library(&lib, true, false), b.name, &sampling);
    let shown = |scores: &[Score]| scores.iter().map(ToString::to_string).collect::<Vec<_>>();
    let lacks = format!("{} offers no {}", b.input, b.offered);
    let pairs = beside(&broken, &mended, b.api, &lacks);
    let chosen = |s: &Score| !s.variant.contains(&lacks);
    assert!(pairs.iter().any(|(s, ..)| chosen(s)) && pairs.iter().any(|(s, ..)| !chosen(s)), "{:#?}", shown(&broken));
    for (s, bf, mf) in &pairs {
        assert!(if chosen(s) { bf < mf } else { bf == mf }, "{s}: broken {bf}, mended {mf}");
        let fed_first = s.outcome.as_ref().is_ok_and(|i| i.fed.iter().flatten().any(|f| f.starts_with(b.plain)));
        assert!(chosen(s) || fed_first, "{s}");
    }
    assert!(mended.iter().filter(|s| s.placement.starts_with(&format!("{} on ", b.api))).all(|s| s.outcome.is_ok()), "{:#?}", shown(&mended));
}

/// Planted: a technique whose node gives stale values only where one of its outputs does not
/// hold a part of its type (chosen as native code chooses): withholding that part changes what
/// remains, so its scores there fail by the rule, recorded or not, naming the output and part;
/// mended, nothing remaining changes. No score has a key of its own for a part withheld.
#[test]
fn a_wrong_value_in_code_for_a_part_not_held_breaks_the_rule() {
    let lib = mr_parts::library();
    let u = mr_testing::stale_unheld(&lib);
    let sampling = Sampling { seeds: vec![1], frames: 3, ways: Sampling::WAYS };
    let mended = check(&u.library(&lib, false), u.name, &sampling);
    let broken = check(&u.library(&lib, true), u.name, &sampling);
    let shown = |scores: &[Score]| scores.iter().map(ToString::to_string).collect::<Vec<_>>();
    let unheld = format!("{} gives no {}", u.output, u.part);
    let on = |s: &&Score| s.placement.starts_with(&format!("{} on ", u.api));
    for scores in [&mended, &broken] {
        assert!(scores.iter().all(|s| !s.variant.iter().any(|v| v.contains(" gives no "))), "{:#?}", shown(scores));
    }
    let breaks = |s: &Score| s.outcome.as_ref().is_ok_and(|i| i.withheld.iter().any(|w| w.contains(&unheld)));
    assert!(broken.iter().filter(on).any(breaks), "{:#?}", shown(&broken));
    for s in broken.iter().filter(on).filter(|s| breaks(s)) {
        let (_, v) = mr_core::guard::verdict(None, &s.outcome, s.end);
        assert!(matches!(&v, mr_core::guard::Verdict::Failed(why) if why.contains(&unheld)), "{s}: {v:?}");
    }
    assert!(mended.iter().all(|s| s.outcome.as_ref().is_ok_and(|i| i.withheld.is_empty()) || s.outcome.is_err()), "{:#?}", shown(&mended));
    assert!(mended.iter().filter(on).all(|s| s.outcome.is_ok()), "{:#?}", shown(&mended));
}

/// Reference `name` planted as a technique: its case `case` decided in mode `mode` (a knob set
/// so, none of its knobs swept), stated to be kept in mode `stated`.
fn set(name: &'static str, case: &'static str, mode: Mode, stated: &'static str) -> Component {
    let lib = mr_parts::library();
    let mut c = lib.component(name).expect("listed");
    c.meta = compared(&lib, &c);
    c.cases = Cases { covers: vec![], rank: None, keeps: vec![Keeps { case, mode: stated, apis: &[] }], ..Default::default() };
    for k in &mut c.knobs {
        k.modes = &[];
        if k.name == case {
            k.default = Some(mode.value);
        }
    }
    c
}

/// Values made inside the regions a reference states for a corner case meet it: there each of the
/// case's modes gives other answers than another does; and some case is met there only, its
/// modes alike on values sampled as usual. (That every technique compared with the reference is
/// scored there too is
/// judged on the scores of [`every_technique_scores_against_its_reference`].)
#[test]
fn values_made_for_a_case_meet_it() {
    let lib = mr_parts::library();
    let sampling = Sampling { seeds: vec![1, 2], frames: 3, ways: Sampling::WAYS };
    // What the loops below check, checked at once first, judged after in the loops' order. Each
    // job under the key of its group, which stays in one share: the jobs of one planted mode
    // (what its `differs` is judged on).
    type Group = (&'static str, &'static str, &'static str);
    let mut jobs: Vec<(Group, (&'static str, SetAs))> = vec![];
    for name in references(&lib) {
        let r = lib.component(name).unwrap();
        for case in r.cases.covers.iter().filter(|d| !d.case.made.is_empty()) {
            let knob = r.knobs.iter().find(|k| k.name == case.knob).expect("the case's knob");
            let modes: Vec<Mode> =
                knob.modes.iter().filter(|m| case.case.any.is_none_or(|a| a.name != m.name)).copied().collect();
            for planted in &modes {
                for stated in modes.iter().filter(|m| m.name != planted.name) {
                    jobs.push(((name, case.knob, planted.name), (name, Some((case.knob, *planted, stated.name)))));
                }
            }
        }
    }
    let jobs = mr_core::check::my_share("values_made_for_a_case_meet_it", &jobs, |_, j| j.0);
    let each = |&(_, (name, set_as)): &(Group, (&'static str, SetAs))| {
        let (knob, mode, said) = set_as.expect("a reference set");
        let mut with = lib.clone();
        with.components_mut().push(("set", mr_core::component_maker(move || set(name, knob, mode, said))));
        check(&with, "set", &sampling)
    };
    let checked = mr_core::check::in_spans(&jobs, |some| mr_core::check::each_at_once(some, each));
    // None: the job is another share's.
    let scores_of = |group, job| jobs.iter().position(|j| *j == (group, job)).map(|i| checked[i].clone());
    let (mut tried, mut met_only_there) = (0, 0);
    for name in references(&lib) {
        let r = lib.component(name).unwrap();
        for case in r.cases.covers.iter().filter(|d| !d.case.made.is_empty()) {
            let on_made =
                |s: &Score| case.case.made.iter().all(|m| s.regions.iter().any(|r| r.1 == m.name));
            let knob = r.knobs.iter().find(|k| k.name == case.knob).expect("the case's knob");
            let modes: Vec<Mode> =
                knob.modes.iter().filter(|m| case.case.any.is_none_or(|a| a.name != m.name)).copied().collect();
            let mut usual_alike = true;
            let mut case_held = false;
            for planted in &modes {
                let mut differs = false;
                let mut held = false;
                for stated in modes.iter().filter(|m| m.name != planted.name) {
                    let Some(scores) = scores_of((name, case.knob, planted.name), (name, Some((case.knob, *planted, stated.name)))) else {
                        continue;
                    };
                    held = true;
                    let both = scores.iter().any(on_made) && !scores.iter().all(on_made);
                    assert!(both, "{name}: {} not sampled both ways", case.knob);
                    for s in scores {
                        println!("{} {}, stated {}: {s}", case.knob, planted.name, stated.name);
                        assert_eq!(s.reference, name);
                        let ideal = s.outcome.as_ref().unwrap_or_else(|e| panic!("{s}: {e}"));
                        assert!(ideal.total > 0, "{s}");
                        let alike = ideal.equal == ideal.total;
                        if on_made(&s) {
                            differs |= !alike;
                        } else if s.regions.is_empty() {
                            usual_alike &= alike;
                        }
                    }
                }
                let (case, mode) = (case.knob, planted.name);
                // The jobs of one planted mode are one group, in one share: all here or none.
                case_held |= held;
                assert!(differs || !held, "{name}: the values made for {case} tell {mode} from no other mode");
            }
            met_only_there += usize::from(usual_alike);
            tried += usize::from(case_held);
        }
    }
    // Per share: each holds some group or none; tried counts the cases it held a group of.
    assert!(tried > 0 || jobs.is_empty(), "no case of the library has values made for it");
    // Across the library: no share holds every case, so the whole run asserts this at once and
    // CI's shares report it for `scripts/check.py counts` to sum.
    mr_core::check::whole_count("values_made: case met by values sampled as usual", met_only_there);
}

/// What [`on_edges`] plants in a frame: nothing, at a sample beside one meeting an edge exactly
/// what that one may see, or at one meeting an edge what is seen elsewhere.
#[derive(Clone, Copy, PartialEq)]
enum Wrong {
    Nowhere,
    Beside,
    Elsewhere,
}

/// The reference `face_rays` as a technique leaving the case `edge` free and giving of the answers
/// allowed the second, `wrong` planted in one sample a frame where there is a place for it;
/// `planted` holds the cell that stood there and the one planted, each pair once however often the check
/// runs it.
fn on_edges(wrong: Wrong, planted: Arc<Mutex<BTreeSet<Vec<u32>>>>) -> Component {
    let lib = mr_parts::library();
    let mut c = lib.component("face_rays").expect("listed");
    let any = c.cases.covers.iter().find(|d| d.knob == "edge").and_then(|d| d.case.any).expect("a case left free");
    let form = c.outputs[0].stored_form().expect("hits are stored");
    let cell = ["cx", "cy", "cz"].map(|n| form.fields.iter().find(|f| f.name == n).expect("a field of the cell").word);
    c.meta = compared(&lib, &c);
    c.cases = Cases { keeps: vec![Keeps { case: "edge", mode: any.name, apis: &[] }], ..Default::default() };
    c.knobs.iter_mut().for_each(|k| k.modes = &[]);
    let (new, hits) = (c.new.clone(), c.outputs[0].clone());
    c.new = mr_core::node_maker(move |k| {
        let held = hits.parts.as_ref().map_or(0, |p| p.bits(k.held_out.iter().filter(|h| h.0 == 0).map(|h| h.1)));
        let ranked = |rank: usize| {
            let mut k = k.clone();
            for (name, value) in &mut k.values {
                match *name {
                    "edge" => *value = any.value,
                    "rank" => *value = rank as f64,
                    _ => {}
                }
            }
            new(&k)
        };
        // Every side of an edge: more ranks than a ray meeting a corner has sides.
        let (mut others, planted) = ((1..8).map(ranked).collect::<Vec<_>>(), planted.clone());
        let call = move |first: &mut dyn DynNode, f: usize, io: &mut Io| {
            let mut words = |node: &mut dyn DynNode| {
                node.call(f, io);
                (form.upload)(&io.take_output(0).expect("its hits"))
            };
            let mut allowed = vec![words(first)];
            allowed.extend(others.iter_mut().map(|n| words(&mut **n)));
            let mut out = allowed[1].clone();
            // As many words a hit as the parts held take.
            let n = out.len() / io.count().max(1);
            let at = |i: usize| allowed.iter().map(move |w| &w[i * n..][..n]);
            // The cell met tells a wrong answer, whatever else moves with the ray.
            let same = |a: &[u32], b: &[u32]| cell.iter().all(|&w| a[w] == b[w]);
            let of = |i: usize, hit: &[u32]| at(i).any(|a| same(a, hit));
            let edge = |i: &usize| at(*i).any(|a| a != &allowed[0][i * n..][..n]);
            let all = 0..out.len() / n;
            let found = all.clone().filter(edge).find_map(|i| match wrong {
                Wrong::Nowhere => None,
                Wrong::Beside => all.clone().filter(|j| j.abs_diff(i) == 1 && !edge(j)).find_map(|j| Some((j, at(i).find(|a| !of(j, a))?.to_vec()))),
                Wrong::Elsewhere => all.clone().find_map(|j| Some((i, at(j).find(|a| !of(i, a) && a.iter().any(|&w| w != 0))?.to_vec()))),
            });
            if let Some((i, hit)) = found {
                out[i * n..][..n].copy_from_slice(&hit);
                planted.lock().unwrap().insert(cell.iter().flat_map(|&w| [allowed[0][i * n + w], hit[w]]).collect());
            }
            io.put_value(0, (form.download)(&out, None, held));
        };
        Box::new(Planted { inner: ranked(0), call: Box::new(call) })
    });
    c
}

/// A ray meeting an edge of faces exactly may see what lies on either side, and nothing else may
/// differ: a technique giving the other side's answer wherever there is one scores 100 % where it
/// leaves that free, below it where it says it does not; one more answer of the kind beside such a
/// ray, or of a face that is not at the edge, scores as different each.
#[test]
fn only_a_ray_meeting_an_edge_exactly_may_see_either_side() {
    let score = |&(wrong, free): &(Wrong, bool)| {
        let planted = Arc::new(Mutex::new(BTreeSet::new()));
        let mut c = on_edges(wrong, planted.clone());
        if !free {
            c.cases.keeps = vec![];
        }
        let mut lib = mr_parts::library();
        lib.components_mut().push(("planted", mr_core::component_maker(move || c.clone())));
        let scores = check(&lib, "planted", &Sampling { ways: 1, ..Sampling::default() });
        let mut off = 0;
        for s in &scores {
            println!("{s}");
            let o = s.outcome.as_ref().unwrap_or_else(|e| panic!("{s}: {e}"));
            assert!(o.total > 0, "{s}");
            off += o.total - o.equal;
        }
        let planted = planted.lock().unwrap().len();
        (off, planted)
    };
    let of = [(Wrong::Nowhere, true), (Wrong::Nowhere, false), (Wrong::Beside, true), (Wrong::Elsewhere, true)];
    let scored = mr_core::check::each_at_once(&of, score);
    assert_eq!(scored[0], (0, 0));
    assert!(scored[1].0 > 0, "no ray of the check meets an edge");
    // Nothing differs without them, and each of them does.
    for &(off, planted) in &scored[2..] {
        assert!(planted > 0 && off >= planted, "{off} differ, {planted} planted");
    }
}

/// One reference per meaning, its features inside it: the techniques of the type of `lit_shade`
/// are judged by one reference, whatever features each holds. A feature planted in that
/// reference and in `lit_shade` (read by their hits, of their direction) adds one set of modes the technique is
/// checked at (the feature left out), no reference: linear in the features, never a reference
/// per combination of them.
#[test]
fn one_feature_more_adds_one_check_and_no_reference() {
    const PLANTED: mr_core::Feature = mr_core::Feature { name: "planted_feature", doc: "", concerns: &[] };
    let lib = mr_parts::library();
    let lit = lib.component("lit_shade").unwrap();
    let references = mr_core::check::references_of(&lib, &lit);
    assert_eq!(references.len(), 1, "one reference of lit_shade's meaning: {references:?}");
    let made = lib.made();
    let alike: Vec<&str> = made
        .parts
        .iter()
        .filter(|p| p.meaning == Some(Meaning::Compared) && !p.component.inputs.is_empty())
        .filter(|p| mr_core::check::references_of(&lib, &p.component) == references)
        .map(|p| p.name)
        .collect();
    let features = |c: &Component| {
        let mut f: Vec<&str> = c.inputs.iter().flat_map(|p| p.features()).map(|f| f.name).collect();
        f.sort();
        f.dedup();
        f
    };
    for name in &alike {
        println!("{name}: features {:?}, {} sets of modes", features(&lib.component(name).unwrap()), mr_core::check::mode_sets(&lib.component(name).unwrap()).len());
    }
    let planting = |c: Component| {
        let mut c = c;
        c.inputs[0] = c.inputs[0].clone().reads_with("direction", PLANTED);
        mr_core::component_maker(move || c.clone())
    };
    let mut planted = lib.clone();
    for name in ["lit_shade", references[0]] {
        let c = lib.component(name).unwrap();
        let at = planted.components_mut().iter().position(|(n, _)| *n == name).expect("listed");
        planted.components_mut()[at].1 = planting(c);
    }
    let grown = planted.component("lit_shade").unwrap();
    assert_eq!(features(&grown).len(), features(&lit).len() + 1);
    assert_eq!(mr_core::check::mode_sets(&grown).len(), mr_core::check::mode_sets(&lit).len() + 1, "one set of modes more");
    assert_eq!(mr_core::check::references_of(&planted, &grown), references, "no reference more");
    for name in &alike {
        assert_eq!(mr_core::check::references_of(&planted, &planted.component(name).unwrap()), references, "{name}");
    }
}
