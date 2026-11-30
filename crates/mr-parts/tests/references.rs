//! Every technique of the library against its type's reference (`mr_core::check`), at every
//! placement its code offers, on sampled inputs. Names no component: they are found by their
//! types and roles.
use std::sync::Mutex;

use mr_core::check::{Sampling, check, check_all, reference_of};
use mr_core::{Component, Domain, DynNode, Io, Knobs, Library, Role};

/// Every technique with a reference of its type is scored at one placement at least (others
/// refused only where a device cannot be opened); scores are printed, not graded.
#[test]
fn every_technique_scores_against_its_reference() {
    let (scores, uncovered) = check_all(&mr_parts::library(), &Sampling::default());
    for s in &scores {
        println!("{s}");
    }
    println!("no reference of their type yet: {uncovered:?}");
    assert!(!scores.is_empty());
    let mut names: Vec<&str> = scores.iter().map(|s| s.component.as_str()).collect();
    names.dedup();
    for name in names {
        assert!(
            scores.iter().any(|s| s.component == name && s.outcome.is_ok()),
            "{name} was not scored anywhere: {:?}",
            scores.iter().filter(|s| s.component == name).map(ToString::to_string).collect::<Vec<_>>()
        );
    }
}

/// The comparer itself: each reference against itself is 100 % wherever it runs.
#[test]
fn references_match_themselves() {
    let lib = mr_parts::library();
    let references: Vec<&str> =
        lib.components.iter().filter(|(_, c)| c().role == Role::Reference).map(|(n, _)| *n).collect();
    assert!(!references.is_empty());
    for name in references {
        for s in check(&lib, name, &Sampling::default()) {
            println!("{s}");
            let ideal = s.outcome.as_ref().unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(ideal.total > 0 && ideal.equal == ideal.total, "{s}");
        }
    }
}

/// The technique a bug is planted in: its name, its own `new`, and the function whose second
/// call the planted node drops.
static PLANTED: Mutex<Option<(&'static str, MakeNode, usize)>> = Mutex::new(None);

type MakeNode = fn(&Knobs) -> Box<dyn DynNode>;

fn planted_now() -> (&'static str, MakeNode, usize) {
    PLANTED.lock().unwrap().expect("a technique to plant a bug in")
}

/// A technique's node that drops one update of its state: the second call of one function
/// writing only state (a frame's changes lost), every other call passed through.
struct Planted {
    inner: Box<dyn DynNode>,
    function: usize,
    calls: usize,
}

impl DynNode for Planted {
    fn call(&mut self, function: usize, io: &mut Io) {
        if function == self.function {
            self.calls += 1;
            if self.calls == 2 {
                return;
            }
        }
        self.inner.call(function, io);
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
    fn takes_words(&self) -> bool {
        self.inner.takes_words()
    }
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        self.inner.take_words(words);
    }
}

/// The planted technique as a component: the original but for its nodes.
fn planted() -> Component {
    let (name, _, _) = planted_now();
    Component {
        new: |k| {
            let (_, new, function) = planted_now();
            Box::new(Planted { inner: new(k), function, calls: 0 })
        },
        ..mr_parts::library().component(name).unwrap()
    }
}

/// The techniques with a reference of their type and a once-a-frame function writing only
/// state with code in a native API, each with that function's index.
fn plantable(lib: &Library) -> Vec<(&'static str, usize)> {
    lib.components
        .iter()
        .filter_map(|(name, make)| {
            let c = make();
            if c.role != Role::Technique || reference_of(lib, &c).is_none() {
                return None;
            }
            let f = c.functions.iter().position(|f| {
                matches!(f.domain, Domain::Once)
                    && f.writes_state()
                    && f.writes.len() == 1
                    && f.apis.iter().any(|a| lib.apis.iter().any(|(n, d)| n == a && d.facts.native))
            })?;
            Some((*name, f))
        })
        .collect()
}

/// A planted bug is caught: each technique whose node drops one frame's state update scores
/// below the technique itself at some placement where both are checked (techniques checked
/// nowhere, for want of a device, are skipped; one at least is checked).
#[test]
fn a_planted_bug_is_caught() {
    let mut lib = mr_parts::library();
    let candidates = plantable(&lib);
    assert!(!candidates.is_empty(), "no technique with a state update to plant a bug in");
    lib.components.push(("planted", planted));
    let sampling = Sampling::default();
    let mut checked = 0;
    for (name, f) in candidates {
        *PLANTED.lock().unwrap() = Some((name, lib.component(name).unwrap().new, f));
        let (good, bad) = (check(&lib, name, &sampling), check(&lib, "planted", &sampling));
        for s in good.iter().chain(&bad) {
            println!("{s}");
        }
        let pairs: Vec<_> = good.iter().zip(&bad).filter(|(g, _)| g.outcome.is_ok()).collect();
        if pairs.is_empty() {
            continue;
        }
        checked += 1;
        let caught = pairs.iter().any(|(g, b)| match (&g.outcome, &b.outcome) {
            (Ok(g), Ok(b)) => b.fraction() < g.fraction(),
            _ => true,
        });
        assert!(caught, "the bug planted in {name} (function {f}'s second call dropped) was not caught");
    }
    assert!(checked > 0, "no planted technique could be checked");
}
