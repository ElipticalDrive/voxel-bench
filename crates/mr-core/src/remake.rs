//! Remaking records when a comparison gains a kind of difference: a score the guard judges
//! worse ([`crate::guard::judge`]) only because it now counts, under one new kind, elements
//! the record counted equal. The guard is not changed by it; this is a rule beside it, asked by
//! name (`multirenderer scores remake NAME... --gained=KIND`).
//!
//! A key's score is remade when, for every output: the elements compared are the record's;
//! each kind recorded is in the new score with the same count, the same largest and the same
//! histogram; the new score's kinds are the record's and the kind gained alone; the equal
//! count has not risen and has fallen by no more than the gained kind's count; and what changed
//! from each input is the record's.

use std::collections::BTreeMap;

use crate::guard::{Judged, Kind, Output, Recorded, Verdict};

/// Why score `now` is no remake of `was` that gains kind `kind` alone, if it is none.
pub fn refusal(was: &Recorded, now: &Recorded, kind: &str) -> Option<String> {
    let names = |r: &Recorded| r.iter().map(|o| o.name.clone()).collect::<Vec<_>>();
    if names(was) != names(now) {
        return Some(format!("outputs {} now, recorded {}", names(now).join(","), names(was).join(",")));
    }
    was.iter().zip(now).find_map(|(w, n)| output_refusal(w, n, kind).map(|why| format!("{}: {why}", w.name)))
}

/// [`refusal`] of one output.
fn output_refusal(was: &Output, now: &Output, kind: &str) -> Option<String> {
    if now.total != was.total {
        return Some(format!("{} compared, was {}", now.total, was.total));
    }
    if now.changed != was.changed {
        return Some("what changed from an input differs from the record's".into());
    }
    if was.kinds.iter().any(|k| k.name == kind) {
        return Some(format!("`{kind}` was recorded already"));
    }
    for w in &was.kinds {
        match now.kinds.iter().find(|n| n.name == w.name) {
            None => return Some(format!("`{}` gone (was {})", w.name, shown(w))),
            Some(n) if n != w => return Some(format!("`{}` now {}, was {}", w.name, shown(n), shown(w))),
            _ => {}
        }
    }
    let new: Vec<&Kind> = now.kinds.iter().filter(|n| !was.kinds.iter().any(|w| w.name == n.name)).collect();
    let gained = match new.as_slice() {
        [g] if g.name == kind => g,
        [] => return Some(format!("`{kind}` absent")),
        _ => {
            let said: Vec<String> = new.iter().map(|k| format!("`{}`", k.name)).collect();
            return Some(format!("new kinds {}, only `{kind}` asked", said.join(", ")));
        }
    };
    if now.equal > was.equal {
        return Some(format!("{} equal, was {}: risen", now.equal, was.equal));
    }
    if was.equal - now.equal > gained.count {
        return Some(format!("{} equal, was {}: fell by more than `{kind}`'s {}", now.equal, was.equal, gained.count));
    }
    None
}

/// A kind as its record says it: `COUNT[ largest STEPS by N0,N1,...]`.
fn shown(k: &Kind) -> String {
    let mut s = format!("{}={}", k.name, k.count);
    if let Some((largest, by)) = &k.steps {
        let by: Vec<String> = by.iter().map(ToString::to_string).collect();
        s += &format!(" largest {largest} by {}", by.join(","));
    }
    s
}

/// What a remade key changed, said: per output, its equal count before and after, the kind
/// gained, and the kinds kept as recorded.
fn change(was: &Recorded, now: &Recorded, kind: &str) -> String {
    let said: Vec<String> = was
        .iter()
        .zip(now)
        .map(|(w, n)| {
            let mut s = format!("{} {} -> {} of {} equal", w.name, w.equal, n.equal, w.total);
            if let Some(g) = n.kinds.iter().find(|k| k.name == kind) {
                s += &format!("; {}", shown(g));
            }
            if !w.kinds.is_empty() {
                let kept: Vec<&str> = w.kinds.iter().map(|k| k.name.as_str()).collect();
                s += &format!("; {} as recorded", kept.join(", "));
            }
            s
        })
        .collect();
    said.join(" | ")
}

/// What remaking did with the judged keys of one run.
#[derive(Debug, Default)]
pub struct Remade {
    /// Per component, per change said ([`change`]), the keys remade so.
    pub remade: BTreeMap<String, BTreeMap<String, usize>>,
    /// Each worse key not remade, why said.
    pub refused: Vec<String>,
    /// The keys neither worse nor remade (equal, new, better, gone, aside, failed, unchecked).
    pub untouched: usize,
}

/// Remakes in `records` each worse key of `judged` whose score gains kind `kind` alone
/// ([`refusal`]); every other key is left as recorded.
pub fn remake(records: &mut crate::guard::Records, judged: &[Judged], kind: &str) -> Remade {
    let mut done = Remade::default();
    for j in judged {
        let (Verdict::Worse(_), Some(was), Some(now)) = (&j.verdict, &j.was, &j.now) else {
            done.untouched += 1;
            continue;
        };
        match refusal(was, now, kind) {
            Some(why) => done.refused.push(format!("{}: {why}", j.key)),
            None => {
                let by = done.remade.entry(crate::guard::component_of(&j.key).to_string()).or_default();
                *by.entry(change(was, now, kind)).or_default() += 1;
                records.scores.insert(j.key.clone(), now.clone());
            }
        }
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(name: &str, count: usize, steps: Option<(u64, Vec<usize>)>) -> Kind {
        Kind { name: name.into(), count, steps }
    }

    fn output(equal: usize, kinds: Vec<Kind>) -> Recorded {
        vec![Output { name: "out".into(), equal, total: 100, kinds, changed: vec![] }]
    }

    fn was() -> Recorded {
        output(90, vec![kind("a", 6, Some((3, vec![0, 2, 4]))), kind("b", 4, None)])
    }

    fn gained(equal: usize, count: usize) -> Recorded {
        let mut now = was();
        now[0].equal = equal;
        now[0].kinds.push(kind("g", count, Some((2, vec![0, count - 1, 1]))));
        now
    }

    #[test]
    fn a_score_gaining_the_kind_alone_qualifies() {
        assert_eq!(refusal(&was(), &gained(85, 5), "g"), None);
        assert_eq!(refusal(&was(), &gained(87, 5), "g"), None);
    }

    #[test]
    fn an_earlier_kinds_count_differing_is_refused() {
        let mut now = gained(85, 5);
        now[0].kinds[1].count = 3;
        assert!(refusal(&was(), &now, "g").is_some_and(|w| w.contains("`b`")));
    }

    #[test]
    fn an_earlier_kinds_largest_differing_is_refused() {
        let mut now = gained(85, 5);
        now[0].kinds[0].steps = Some((4, vec![0, 2, 4]));
        assert!(refusal(&was(), &now, "g").is_some_and(|w| w.contains("`a`")));
    }

    #[test]
    fn an_earlier_kinds_histogram_differing_is_refused() {
        let mut now = gained(85, 5);
        now[0].kinds[0].steps = Some((3, vec![1, 1, 4]));
        assert!(refusal(&was(), &now, "g").is_some_and(|w| w.contains("`a`")));
    }

    #[test]
    fn a_second_new_kind_is_refused() {
        let mut now = gained(85, 5);
        now[0].kinds.push(kind("h", 1, None));
        assert!(refusal(&was(), &now, "g").is_some_and(|w| w.contains("`h`")));
    }

    #[test]
    fn a_total_differing_is_refused() {
        let mut now = gained(85, 5);
        now[0].total = 101;
        assert!(refusal(&was(), &now, "g").is_some_and(|w| w.contains("101 compared")));
    }

    #[test]
    fn the_equal_count_falling_by_more_than_the_kind_is_refused() {
        assert!(refusal(&was(), &gained(84, 5), "g").is_some_and(|w| w.contains("fell by more")));
        assert!(refusal(&was(), &gained(91, 5), "g").is_some_and(|w| w.contains("risen")));
    }

    #[test]
    fn the_kind_absent_is_refused() {
        assert!(refusal(&was(), &was(), "g").is_some_and(|w| w.contains("`g` absent")));
        assert!(refusal(&was(), &gained(85, 5), "h").is_some_and(|w| w.contains("only `h` asked")));
    }

    #[test]
    fn a_change_from_an_input_differing_is_refused() {
        let mut now = gained(85, 5);
        now[0].changed.push(("in".into(), 3, 100));
        assert!(refusal(&was(), &now, "g").is_some_and(|w| w.contains("changed")));
    }
}
