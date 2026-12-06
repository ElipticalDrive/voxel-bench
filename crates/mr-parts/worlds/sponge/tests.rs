use std::collections::HashMap;

use super::*;

/// The settings' defaults.
fn defaults() -> Vec<f64> {
    SETTINGS.iter().map(|s| s.1).collect()
}

/// The defaults with setting `name` at `value`.
fn with(name: &str, value: f64) -> Vec<f64> {
    let mut values = defaults();
    values[SETTINGS.iter().position(|s| s.0 == name).unwrap()] = value;
    values
}

/// The cells of world changes in their stored form.
fn cells(words: &[u32]) -> Vec<Change> {
    words.chunks(4).map(|c| Change { cell: [c[0] as i32, c[1] as i32, c[2] as i32], material: c[3] as u16 }).collect()
}

/// The cells set in `whole`, each once, checking no cell is set twice.
fn set(whole: &[Change]) -> HashMap<[i32; 3], u16> {
    let out: HashMap<[i32; 3], u16> = whole.iter().map(|c| (c.cell, c.material)).filter(|c| c.1 != 0).collect();
    assert_eq!(out.len(), whole.len(), "a cell set twice or emptied");
    out
}

/// Whether cell `c` is solid, by walking the cuts from the top as the rule reads: at each level
/// the cut cell it lies in; on fewer than two rims it is a hole (solid if filled again, and
/// then to its end), else the next level. Stated apart from the generator.
fn solid(s: &Shape, c: [i32; 3], seed: u32) -> Option<u16> {
    let mut size = s.edge();
    let mut at = [0; 3];
    loop {
        let part = size / s.split;
        let d: [i32; 3] = std::array::from_fn(|a| (c[a] - at[a]) / part);
        let rims = d.iter().filter(|&&a| a == 0 || a == s.split - 1).count();
        let origin: [i32; 3] = std::array::from_fn(|a| at[a] + d[a] * part);
        if rims < 2 {
            let top_middle = size == s.edge() && d.iter().all(|&a| a == s.split / 2);
            let filled = !top_middle && share(hash_of(seed ^ 0x5f0a, origin, part)) < s.skip;
            return filled.then_some(MOSS);
        }
        if part == s.cell {
            return Some(if rims == 3 { BRICK } else { STONE });
        }
        at = origin;
        size = part;
    }
}

#[test]
fn its_changes_are_the_whole_then_a_few_cells_alike_by_seed() {
    let values = with("skip", 0.3);
    let mut a = changes(&values);
    let first = cells(&a());
    assert_eq!(first, Shape::of(&values).whole(0));
    assert!(!first.is_empty() && first.iter().all(|c| c.material != 0));
    let (lo, s) = Shape::of(&values).cube();
    assert!(first.iter().all(|c| c.cell.iter().all(|&a| (lo..lo + s).contains(&a))), "outside its cube");
    let later: Vec<Vec<Change>> = (0..6).map(|_| cells(&a())).collect();
    assert!(later.iter().all(|v| v.len() == 4 && v.iter().all(|c| c.cell.iter().all(|&a| (lo..lo + s).contains(&a)))));
    let mut b = changes(&values);
    assert_eq!(cells(&b()), first);
    assert_eq!((0..6).map(|_| cells(&b())).collect::<Vec<_>>(), later);
    let mut other = changes(&with("seed", 1.0).iter().enumerate().map(|(i, &v)| if i == 3 { 0.3 } else { v }).collect::<Vec<_>>());
    assert_ne!(cells(&other()), first);
    assert_ne!((0..6).map(|_| cells(&other())).collect::<Vec<_>>(), later);
}

#[test]
fn it_is_shown_by_the_spine_as_the_reference_shows_it() {
    for graph in ["spine.graph", "spine-all-gpu.graph"] {
        let knobs = [("levels", 3.0), ("skip", 0.2)];
        match mr_testing::as_the_reference(graph, "sponge", &knobs, [64, 40], 3) {
            None => println!("{graph}: its devices cannot be opened here"),
            Some(r) => r.unwrap_or_else(|e| panic!("{graph}: {e}")),
        }
    }
}

#[test]
fn its_cells_are_exactly_the_sponge_the_rule_reads() {
    for (levels, split, cell, skip) in [(1.0, 3.0, 1.0, 0.0), (3.0, 3.0, 1.0, 0.0), (2.0, 4.0, 2.0, 0.0), (2.0, 5.0, 1.0, 0.0), (3.0, 3.0, 2.0, 0.4)] {
        let s = Shape::of(&[levels, split, cell, skip, 0.0, 0.0]);
        for seed in 0..2 {
            let whole = set(&s.whole(seed));
            let e = s.edge();
            for c in (0..e).flat_map(|x| (0..e).flat_map(move |y| (0..e).map(move |z| [x, y, z]))) {
                assert_eq!(whole.get(&c).copied(), solid(&s, c, seed), "{s:?} seed {seed} at {c:?}");
            }
        }
    }
}

#[test]
fn its_exact_figure_holds_the_menger_count_and_tunnels_of_every_width() {
    // Menger: 20 of 27 at each level.
    for levels in 1..=4 {
        let s = Shape::of(&[f64::from(levels), 3.0, 1.0, 0.0, 0.0, 0.0]);
        let whole = set(&s.whole(0));
        assert_eq!(whole.len(), 20usize.pow(levels as u32), "levels {levels}");
        assert_eq!(s.edge(), 3i32.pow(levels as u32));
    }
    // Split 4 keeps the cells on two rims or more: 8 corners and 12 edges of 2 each.
    let s = Shape::of(&[2.0, 4.0, 1.0, 0.0, 0.0, 0.0]);
    assert_eq!(set(&s.whole(0)).len(), 32 * 32);
    // Tunnels: through the middle of a level-4 block, along each axis, runs a line of empty
    // cells the whole way, and so does one through each of the holes of every smaller level
    // (the holes of level k are 3^(levels-k) wide).
    let s = Shape::of(&[4.0, 3.0, 1.0, 0.0, 0.0, 0.0]);
    let whole = set(&s.whole(0));
    let e = s.edge();
    let mid = e / 2;
    assert!((0..e).all(|t| !whole.contains_key(&[t, mid, mid]) && !whole.contains_key(&[mid, t, mid]) && !whole.contains_key(&[mid, mid, t])));
    // The hole of level 2 in a corner block's face, 3 wide, a straight line too.
    let width = |w: i32| (0..e).any(|a| (0..e).any(|b| (0..e).all(|t| (0..w).all(|u| (0..w).all(|v| !whole.contains_key(&[t, a + u, b + v]) || a + w > e || b + w > e)))));
    assert!(width(9) && width(3) && width(1));
    // Much surface: the share of solid cells with an empty face neighbour is high.
    let open = whole
        .keys()
        .filter(|c| (0..6).any(|k| {
            let mut n = **c;
            n[k / 2] += if k % 2 == 0 { 1 } else { -1 };
            !whole.contains_key(&n)
        }))
        .count();
    assert!(open as f64 > 0.6 * whole.len() as f64, "{open} of {}", whole.len());
}

#[test]
fn its_skip_fills_the_share_of_holes_asked_and_never_the_middle() {
    let count = |skip: f64, seed: u32| set(&Shape::of(&[3.0, 3.0, 1.0, skip, 0.0, 0.0]).whole(seed)).len();
    let (none, some, most, all) = (count(0.0, 0), count(0.3, 0), count(0.8, 0), count(1.0, 0));
    assert!(none < some && some < most && most < all, "{none} {some} {most} {all}");
    assert_eq!(all, 27 * 27 * 27 - 9 * 9 * 9, "everything but the middle hole");
    assert_eq!(count(0.3, 0), count(0.3, 0));
    assert_ne!(count(0.3, 0), count(0.3, 1));
    let s = Shape::of(&[3.0, 3.0, 1.0, 1.0, 0.0, 0.0]);
    let whole = set(&s.whole(0));
    assert!(!whole.contains_key(&[13, 13, 13]) && whole.values().filter(|&&m| m == MOSS).count() > 0);
    assert!(set(&s.whole(0)).values().all(|&m| (1..=3).contains(&m)));
}

#[test]
fn its_knobs_are_held_to_their_ranges() {
    let at = |values: [f64; 4]| {
        let s = Shape::of(&[values[0], values[1], values[2], values[3], 0.0, 0.0]);
        (s.levels, s.split, s.cell, s.skip)
    };
    assert_eq!(at([0.0, 0.0, 0.0, -1.0]), (1, 3, 1, 0.0));
    assert_eq!(at([f64::NAN, f64::NAN, f64::NAN, f64::NAN]), (1, 3, 1, 0.0));
    assert_eq!(at([99.0, 3.0, 1.0, 9.0]), (5, 3, 1, 1.0));
    assert_eq!(at([99.0, 4.0, 1.0, 0.5]), (4, 4, 1, 0.5));
    assert_eq!(at([99.0, 9.0, 8.0, 0.5]), (2, 5, 8, 0.5));
    assert_eq!(at([2.0, 3.0, 99.0, 0.5]), (2, 3, 8, 0.5));
    for (levels, split, cell) in [(99.0, 3.0, 1.0), (99.0, 5.0, 8.0), (99.0, 4.0, 3.0)] {
        assert!(Shape::of(&[levels, split, cell, 0.0, 0.0, 0.0]).edge() <= EDGE);
    }
}

#[test]
fn it_is_neither_empty_nor_full_at_any_end_of_its_knobs() {
    // Each knob at each end of its range, the others small (the deepest cubes are only given
    // their edge, in the knobs' test).
    let ends = [(0.0, 3.0, 1.0, 0.0), (1.0, 3.0, 1.0, 1.0), (2.0, 5.0, 1.0, 1.0), (2.0, 99.0, 1.0, 0.0), (1.0, 5.0, 8.0, 1.0), (1.0, 0.0, 99.0, 0.0), (2.0, 3.0, 2.0, 1.0), (3.0, 3.0, 1.0, 1.0)];
    for (levels, split, cell, skip) in ends {
        let values = [levels, split, cell, skip, 4.0, 0.0];
        let s = Shape::of(&values);
        let whole = set(&cells(&changes(&values)()));
        assert!(!whole.is_empty(), "{s:?}: empty");
        assert!(whole.len() < s.edge().pow(3) as usize, "{s:?}: full");
    }
}
