//! A reference giving, beside its output, the truth that output approximates
//! (`Port::truth_of`): a technique compared with it is held to the contract as before, and its
//! score gains the kind `truth` (`mr_core::check::TRUTH`), the largest distance from it. Planted:
//! a reference whose truth is its own output with every word two up, and a copy of that reference
//! compared with it, exact on the contract and as far from the truth everywhere as the type's own
//! measure says those words are apart (two float steps are up to four of a colour's). A
//! reference giving no truth leaves the scores of its techniques without the kind. Names no
//! component: the technique is found by its meaning, its reference and its one stored output.

use std::sync::{Arc, atomic::{AtomicU64, Ordering}};

use mr_core::check::{Sampling, TRUTH, Score, check, references_of};
use mr_core::{Component, DynNode, Io, Library, Meaning, Out, Stored, Write};

/// A node whose output `truth` is its output 0 with every word `by` up, through its stored form;
/// `far` keeps the largest steps the type's measure finds between an element and the one so made.
struct Shifted {
    inner: Box<dyn DynNode>,
    stored: Stored,
    truth: usize,
    by: u32,
    far: Arc<AtomicU64>,
}

impl DynNode for Shifted {
    fn call(&mut self, function: usize, io: &mut Io) {
        self.inner.call(function, io);
        let Some(value) = io.output(0) else { return };
        let own = (self.stored.upload)(value);
        let words: Vec<u32> = own.iter().map(|w| w.wrapping_add(self.by)).collect();
        let (measure, n) = (self.stored.measure.expect("a type stating a measure"), self.stored.words);
        for (a, b) in own.chunks(n).zip(words.chunks(n)) {
            for d in measure(a, b, self.stored.held) {
                self.far.fetch_max(d.steps.expect("a measure in steps"), Ordering::Relaxed);
            }
        }
        io.put_value(self.truth, (self.stored.download)(&words, None, self.stored.held));
    }
}

/// A technique checked on the host with one reference, both with one stored output, the
/// reference's functions writing only that output.
fn chosen(lib: &Library) -> (&'static str, &'static str) {
    let native = |c: &Component| c.functions.iter().all(|f| f.apis.iter().any(|a| lib.apis().iter().any(|(n, d)| n == a && d.facts.native)));
    let one = |c: &Component| c.outputs.len() == 1 && c.outputs[0].stored.is_some();
    lib.components()
        .iter()
        .find_map(|(name, make)| {
            let c = make();
            if mr_core::meta::meaning(lib, &c) != Some(Meaning::Compared) || !native(&c) || !one(&c) {
                return None;
            }
            let [r] = references_of(lib, &c)[..] else { return None };
            let rc = lib.component(r)?;
            let writes = |f: &mr_core::FnDecl| f.writes.iter().all(|w| matches!(w, Write::Output { port: 0, how: Out::One }));
            (one(&rc) && native(&rc) && rc.functions.iter().all(writes)).then_some((*name, r))
        })
        .expect("a technique with one reference, both of one stored output")
}

/// The library with reference `r` giving a truth every word two above its output's, and a copy of
/// `r` (its own truth not stated) compared with it, named `copy`, stating technique `t`'s
/// metadata; and the largest distance of the truths given so far, in the type's own steps.
fn planted(t: &'static str, r: &'static str, copy: &'static str) -> (Library, Arc<AtomicU64>) {
    let far = Arc::<AtomicU64>::default();
    let mut lib = mr_parts::library();
    let meta = lib.component(t).unwrap().meta;
    let original = lib.components().iter().find(|(n, _)| *n == r).unwrap().1.clone();
    let plain = original.clone();
    lib.components_mut().push((copy, mr_core::component_maker(move || Component { meta, ..plain() })));
    for (_, make) in lib.components_mut().iter_mut().filter(|(n, _)| *n == r) {
        let (original, far) = (original.clone(), far.clone());
        *make = mr_core::component_maker(move || {
            let c = original();
            let out = c.outputs[0].clone();
            let stored = out.stored.unwrap();
            let truth = mr_core::Port { name: "truth", ..out.clone() }.truth_of(out.name);
            let functions = c.functions.iter().cloned().map(|mut f| {
                f.writes.push(Write::Output { port: 1, how: Out::One });
                f
            });
            let (new, far) = (c.new.clone(), far.clone());
            Component {
                outputs: vec![out, truth],
                functions: functions.collect(),
                new: mr_core::node_maker(move |k| Box::new(Shifted { inner: new(k), stored, truth: 1, by: 2, far: far.clone() })),
                ..c
            }
        });
    }
    (lib, far)
}

/// Per score, per output: (equal, total, the kinds but truth, truth as (count, largest)).
type Seen = Vec<(usize, usize, Vec<(String, usize, Option<u64>)>, Option<(usize, Option<u64>)>)>;

fn seen(scores: &[Score]) -> Seen {
    let ideals = scores.iter().map(|s| s.outcome.as_ref().unwrap_or_else(|e| panic!("{}: {e:?}", s.placement)));
    ideals
        .flat_map(|i| i.outputs.iter())
        .map(|o| {
            let kinds = o.kinds.iter().filter(|k| k.name != TRUTH).map(|k| (k.name.to_string(), k.count, k.largest)).collect();
            (o.equal, o.total, kinds, o.kind(TRUTH).map(|k| (k.count, k.largest)))
        })
        .collect()
}

#[test]
fn a_technique_is_held_to_the_contract_and_scored_against_the_truth() {
    let (t, r) = chosen(&mr_parts::library());
    let (lib, far) = planted(t, r, "a_planted_copy");
    let copy = seen(&check(&lib, "a_planted_copy", &Sampling::default()));
    assert!(!copy.is_empty(), "the copy gave no score");
    let far = far.load(Ordering::Relaxed);
    assert!(far > 0, "the measure tells the truth from the output");
    for (equal, total, kinds, truth) in &copy {
        assert!(*total > 0 && equal == total && kinds.is_empty(), "the copy is exact on the contract: {equal} of {total}, {kinds:?}");
        assert_eq!(truth.map(|t| t.0), Some(*total), "every element is off the truth");
    }
    let largest = copy.iter().map(|o| o.3.and_then(|t| t.1)).max().flatten();
    assert_eq!(largest, Some(far), "the largest distance is the one the type's measure finds");
    let before = seen(&check(&mr_parts::library(), t, &Sampling::default()));
    let after = seen(&check(&lib, t, &Sampling::default()));
    assert!(before.iter().all(|o| o.3.is_none()), "no truth stated, no kind truth: {before:?}");
    let contract = |s: &Seen| s.iter().map(|o| (o.0, o.1, o.2.clone())).collect::<Vec<_>>();
    assert_eq!(contract(&before), contract(&after), "the contract's score is as without the truth");
    assert!(after.iter().all(|o| o.3.is_some_and(|(n, _)| n > 0)), "the truth scored: {after:?}");
}
