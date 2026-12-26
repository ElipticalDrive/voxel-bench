//! A reference giving, beside its output, the truth that output approximates
//! (`Port::truth_of`): a technique compared with it is held to the contract as before, and its
//! score gains the kind `truth` (`mr_core::check::TRUTH`), the largest distance from it. Planted:
//! a reference whose truth is its own output with every word two up, and a copy of that reference
//! compared with it, exact on the contract and as far from the truth everywhere as the type's own
//! measure says those words are apart (two float steps are up to four of a colour's). A
//! reference giving no truth leaves the scores of its techniques without the kind. The technique
//! and its reference are planted ones ([`mr_parts::planted::changing`]).
//!
//! The library's own references giving a truth work it out in a function of its own, so a
//! structure reading only the contract never runs it.
//!
//! A generator may give the truth of what it gives too, and an output be made to come nearer to an
//! input's truth than that input is (`Port::towards`): each such effect is measured against it,
//! with the distance of what it was fed.

use std::sync::{Arc, atomic::{AtomicU64, Ordering}};

use mr_core::check::{Sampling, TRUTH, Score, check};
use mr_core::{BuiltStructure, Component, Domain, DynNode, Element, Io, Library, Meaning, Options, Out, Stored, Write};
use mr_parts::image::Rgb;
use mr_parts::planted::Words;
use mr_parts::planted::changing::{self, KEPT, WHOLE};
use mr_testing::{behind_the_output, end, made, structure};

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

/// The library with reference `r` giving a truth every word two above its output's, and a copy of
/// `r` (its own truth not stated) compared with it, named `copy`, stating technique `t`'s
/// metadata; and the largest distance of the truths given so far, in the type's own steps.
fn planted(t: &'static str, r: &'static str, copy: &'static str) -> (Library, Arc<AtomicU64>) {
    let far = Arc::<AtomicU64>::default();
    let mut lib = changing::library();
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
    let (t, r) = (KEPT, WHOLE);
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
    let before = seen(&check(&changing::library(), t, &Sampling::default()));
    let after = seen(&check(&lib, t, &Sampling::default()));
    assert!(before.iter().all(|o| o.3.is_none()), "no truth stated, no kind truth: {before:?}");
    let contract = |s: &Seen| s.iter().map(|o| (o.0, o.1, o.2.clone())).collect::<Vec<_>>();
    assert_eq!(contract(&before), contract(&after), "the contract's score is as without the truth");
    assert!(after.iter().all(|o| o.3.is_some_and(|(n, _)| n > 0)), "the truth scored: {after:?}");
}

/// Every component of the library giving a truth, with its name, each such output's index and
/// that of the function writing it.
fn truths(lib: &Library) -> Vec<(&'static str, Component, usize, usize)> {
    let mut found = vec![];
    for (name, _) in lib.components() {
        let c = lib.component(name).unwrap();
        for truth in (0..c.outputs.len()).filter(|&o| c.outputs[o].truth_of.is_some()) {
            let writes = |w: &Write| matches!(w, Write::Output { port, .. } if *port == truth);
            let f = c.functions.iter().position(|f| f.writes.iter().any(writes)).expect("a function writing the truth");
            found.push((*name, c.clone(), truth, f));
        }
    }
    assert!(!found.is_empty(), "no component of the library gives a truth");
    found
}

#[test]
fn a_truth_is_written_by_a_function_of_its_own() {
    let shared = truths(&mr_parts::library()).into_iter().filter(|(_, c, _, f)| c.functions[*f].writes.len() > 1);
    let shared: Vec<_> = shared.map(|(name, c, _, f)| format!("{name}.{}", c.functions[f].name)).collect();
    assert!(shared.is_empty(), "functions writing a truth and more: {shared:?}");
}

/// Each that maps a colour, behind a structure's (`tests/light_share.rs` shows it of an open one): its contract alone read, the truth's function is not run;
/// the truth alone read, it is.
#[test]
fn a_truth_nothing_reads_is_not_worked_out() {
    let (lib, spine) = (mr_parts::library(), structure("spine"));
    let mut ran = vec![];
    let follows = |c: &Component| mr_core::meta::meaning(&lib, c) != Some(Meaning::Generator);
    for (name, c, truth, f) in truths(&lib).into_iter().filter(|(_, c, _, f)| follows(c) && c.functions[*f].domain != Domain::Open) {
        let mut g = behind_the_output(&lib, &spine, name);
        let call = format!("post.{}", c.functions[f].name);
        let calls = |g: &BuiltStructure| made(g, &lib, Options::default()).expect("the CPU").calls();
        let contract = calls(&g);
        assert!(contract.iter().any(|c| c.starts_with("post.")), "{name}: the contract is worked out: {contract:?}");
        if contract.contains(&call) {
            ran.push(format!("{name}: {contract:?}"));
        }
        g.outputs[0].1 = end(&format!("post.{}", c.outputs[truth].name));
        let read = calls(&g);
        assert!(read.contains(&call), "{name}: the truth read is worked out: {read:?}");
    }
    assert!(ran.is_empty(), "a truth nothing reads is worked out:\n{}", ran.join("\n"));
}

/// A field worked out from one of a frame `size` large.
type Worked = fn(&[Rgb], [u32; 2]) -> Vec<Rgb>;

/// The value of a port whose stored form is `words` holding `colours`.
fn value(words: Words, colours: &[Rgb]) -> mr_core::Value {
    let mut out = vec![];
    colours.iter().for_each(|c| c.write(&mut out));
    (words.download)(&out, None, 0)
}

/// An effect giving what its function makes of the field it is fed.
struct Works(Worked, Words);

impl DynNode for Works {
    fn call(&mut self, _: usize, io: &mut Io) {
        let words = (self.1.upload)(io.value(0).expect("fed"));
        let given: Vec<Rgb> = words.chunks(Rgb::WORDS).map(Rgb::read).collect();
        io.put_value(0, value(self.1, &(self.0)(&given, io.extent)));
    }
}

/// A generator of flat stripes, and as their truth what its function makes of them.
struct Stripes(Worked, Words);

impl DynNode for Stripes {
    fn call(&mut self, function: usize, io: &mut Io) {
        let [w, h] = io.extent;
        let given: Vec<Rgb> = (0..w * h).map(|i| Rgb([(i % w / 3 % 2) as f32, 0.5, 0.25])).collect();
        let values = if function == 0 { given } else { (self.0)(&given, [w, h]) };
        io.put_value(function, value(self.1, &values));
    }
}

/// `lib` with component `name` run by the node `new` makes, in the host's API alone.
fn run_by(lib: &mut Library, name: &str, new: fn(Words) -> Box<dyn DynNode>) {
    let c = lib.component(name).expect("listed");
    let stored = c.outputs[0].stored.expect("stored");
    let words = Words { upload: stored.upload, download: stored.download };
    let functions: Vec<_> = c.functions.iter().map(|f| mr_core::FnDecl { apis: vec!["scalar"], ..f.clone() }).collect();
    for (_, make) in lib.components_mut().iter_mut().filter(|(n, _)| *n == name) {
        let (c, functions) = (c.clone(), functions.clone());
        *make = mr_core::component_maker(move || {
            Component { functions: functions.clone(), code: vec![], new: mr_core::node_maker(move |_| new(words)), ..c.clone() }
        });
    }
}

/// The mean distances of component `name` of `lib` from the truth of what it is fed and those of
/// what it is fed, (output, before), at its first setting; none measured: none.
fn towards(lib: &Library, name: &str) -> Option<(u64, u64)> {
    let score = check(lib, name, &Sampling::default()).remove(0);
    let ideal = score.outcome.unwrap_or_else(|e| panic!("{name}: {e}"));
    ideal.outputs.iter().flat_map(|o| &o.towards).map(|t| t.means()).next()
}

/// The mean of the 5 by 5 pixels about each, those there.
fn blurred(c: &[Rgb], [w, h]: [u32; 2]) -> Vec<Rgb> {
    let near = |v: u32, n: u32| v.saturating_sub(2)..(v + 3).min(n);
    let mean = |i: u32| {
        let window: Vec<Rgb> = near(i / w, h).flat_map(|y| near(i % w, w).map(move |x| c[(y * w + x) as usize])).collect();
        Rgb([0, 1, 2].map(|k| window.iter().map(|c| c[k]).sum::<f32>() / window.len() as f32))
    };
    (0..w * h).map(mean).collect()
}

/// Halfway to grey, a truth any effect can work out from what it is fed.
fn greyer(c: &[Rgb], _: [u32; 2]) -> Vec<Rgb> {
    c.iter().map(|c| Rgb([0, 1, 2].map(|k| 0.5 * c[k] + 0.25))).collect()
}

/// Every technique stating so is measured against the truth of what it is fed, and what it is fed
/// too, whatever its reference: in the place of one, an effect giving the truth is 0 from it, one
/// giving back what it is fed as far as that, and one blurring everything farther than what it is
/// fed is, of the scenes the library's own generator gives. One not stating so is not measured.
#[test]
fn an_effect_is_measured_against_the_truth_of_what_it_is_fed() {
    let lib = mr_parts::library();
    let listed = |what: Meaning, has: fn(&Component) -> bool| -> Vec<&'static str> {
        let made = lib.made();
        made.parts.iter().filter(|p| p.meaning == Some(what) && has(&p.component)).map(|p| p.name).collect()
    };
    let effects = listed(Meaning::Compared, |c| c.outputs.iter().any(|o| o.towards.is_some()));
    let giving = listed(Meaning::Generator, |c| c.outputs.iter().any(|o| o.truth_of.is_some()));
    let (&effect, &[scenes]) = (effects.first().expect("an effect stating so"), &giving[..]) else { panic!("{giving:?}") };
    for name in &effects {
        let (output, before) = towards(&lib, name).unwrap_or_else(|| panic!("{name} is not measured"));
        println!("{name}: {output} steps from the truth, what it is fed {before}");
        assert!(before > 0, "{name}: what it is fed is no truth");
    }
    let planted = |effect_by: fn(Words) -> Box<dyn DynNode>| {
        let mut lib = lib.clone();
        run_by(&mut lib, effect, effect_by);
        lib
    };
    let (output, before) = towards(&planted(|w| Box::new(Works(blurred, w))), effect).expect("measured");
    assert!(output > before, "blurring everything comes nearer: {output}, what it is fed {before}");
    let (output, before) = towards(&planted(|w| Box::new(Works(|c, _| c.to_vec(), w))), effect).expect("measured");
    assert!(output == before && before > 0, "giving back what it is fed: {output}, {before}");
    let mut known = planted(|w| Box::new(Works(greyer, w)));
    run_by(&mut known, scenes, |w| Box::new(Stripes(greyer, w)));
    let (output, before) = towards(&known, effect).expect("measured");
    assert!(output == 0 && before > 0, "giving the truth: {output}, {before}");
    let mut silent = lib.clone();
    let c = lib.component(effect).expect("listed");
    for (_, make) in silent.components_mut().iter_mut().filter(|(n, _)| *n == effect) {
        let c = c.clone();
        *make = mr_core::component_maker(move || {
            let mut c = c.clone();
            c.outputs.iter_mut().for_each(|o| o.towards = None);
            c
        });
    }
    assert_eq!(towards(&silent, effect), None);
}
