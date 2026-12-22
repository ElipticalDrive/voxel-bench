//! The tests every world shares: its settings by name, its changes read from their stored form,
//! and its feed: the whole world first, then a few cells a value, by its seed.
use std::collections::HashMap;

use super::{Built, Change, feed};

/// A world's settings, as its part states them: name, default, what it is.
type Settings = [(&'static str, f64, &'static str)];

/// The defaults of `settings`, those of `knobs` at their values instead.
pub(crate) fn with(settings: &Settings, knobs: &[(&str, f64)]) -> Vec<f64> {
    let mut values: Vec<f64> = settings.iter().map(|s| s.1).collect();
    for (name, value) in knobs {
        values[settings.iter().position(|s| s.0 == *name).unwrap()] = *value;
    }
    values
}

/// The cells of world changes in their stored form.
pub(crate) fn cells(words: &[u32]) -> Vec<Change> {
    let change = |c: &[u32]| Change { cell: [c[0] as i32, c[1] as i32, c[2] as i32], material: c[3] as u16 };
    words.chunks(4).map(change).collect()
}

/// The cells set in `whole`, each once (a later change of a cell is the one kept).
pub(crate) fn set(whole: &[Change]) -> HashMap<[i32; 3], u16> {
    whole.iter().map(|c| (c.cell, c.material)).filter(|c| c.1 != 0).collect()
}

/// [`set`], checking no cell is set twice or emptied.
pub(crate) fn set_once(whole: &[Change]) -> HashMap<[i32; 3], u16> {
    let out = set(whole);
    assert_eq!(out.len(), whole.len(), "a cell set twice or emptied");
    out
}

/// The changes of world `B` with four edits a value, its other `settings` at their defaults but
/// `knobs`: first `whole` of those values, no cell empty, then four cells a value, all in its
/// cube; the same made again, other edits under another seed. Gives the first value under the
/// default seed and under seed 1.
pub(crate) fn the_whole_then_a_few_cells_alike_by_seed<B: Built>(
    settings: &Settings,
    knobs: &[(&str, f64)],
    whole: impl Fn(&[f64]) -> Vec<Change>,
) -> [Vec<Change>; 2] {
    let values = with(settings, &[knobs, &[("edits", 4.0)]].concat());
    let (lo, s) = B::of(&values).cube();
    let inside = |v: &[Change]| v.iter().all(|c| c.cell.iter().all(|a| (lo..lo + s).contains(a)));
    let fed = |values: &[f64]| {
        let mut next = feed::<B>(values);
        let first = cells(&next());
        (first, (0..6).map(|_| cells(&next())).collect::<Vec<_>>())
    };
    let (first, later) = fed(&values);
    assert_eq!(first, whole(&values));
    assert!(!first.is_empty() && first.iter().all(|c| c.material != 0));
    assert!(inside(&first), "outside its cube");
    assert!(later.iter().all(|v| v.len() == 4 && inside(v)));
    assert_eq!(fed(&values), (first.clone(), later.clone()));
    let (other, others) = fed(&with(settings, &[knobs, &[("edits", 4.0), ("seed", 1.0)]].concat()));
    assert!(others.iter().zip(&later).all(|(a, b)| a != b), "the edits are by the seed");
    [first, other]
}
