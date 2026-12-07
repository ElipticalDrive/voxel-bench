use std::collections::HashMap;

use super::*;

/// The settings' defaults.
fn defaults() -> Vec<f64> {
    SETTINGS.iter().map(|s| s.1).collect()
}

/// The defaults with settings `knobs` at their values.
fn with(knobs: &[(&str, f64)]) -> Vec<f64> {
    let mut values = defaults();
    for (name, value) in knobs {
        values[SETTINGS.iter().position(|s| s.0 == *name).unwrap()] = *value;
    }
    values
}

/// The cells of world changes in their stored form.
fn cells(words: &[u32]) -> Vec<Change> {
    words
        .chunks(4)
        .map(|c| Change { cell: [c[0] as i32, c[1] as i32, c[2] as i32], material: c[3] as u16 })
        .collect()
}

/// The full cells of `s` by cell.
fn map(s: &Shape) -> HashMap<[i32; 3], u16> {
    s.whole().iter().map(|c| (c.cell, c.material)).collect()
}

#[test]
fn without_holes_the_walls_stand_at_every_gap_plus_one_in_two_materials() {
    // gap 3: walls at x = 0, 4, 8, ...; material 1, 2, 1, ...; 5 high, 10 long.
    let s = Shape::of(&with(&[("size", 10.0), ("height", 5.0), ("holes", 0.0)]));
    let full = map(&s);
    assert_eq!(full.len(), 3 * 5 * 10);
    for x in 0..10 {
        for y in 0..7 {
            for z in 0..10 {
                let want = match (x, y < 5) {
                    (0 | 8, true) => Some(1),
                    (4, true) => Some(2),
                    _ => None,
                };
                assert_eq!(full.get(&[x, y, z]).copied(), want, "{x} {y} {z}");
            }
        }
    }
}

#[test]
fn at_gap_one_and_all_holes_open_nothing_stands() {
    // gap 1: walls at even x; holes 1 opens every cell.
    let s = Shape::of(&with(&[("size", 6.0), ("gap", 1.0), ("height", 2.0), ("holes", 1.0)]));
    assert!(s.whole().is_empty());
    let s = Shape::of(&with(&[("size", 6.0), ("gap", 1.0), ("height", 2.0), ("holes", 0.0)]));
    let xs: std::collections::BTreeSet<i32> = s.whole().iter().map(|c| c.cell[0]).collect();
    assert_eq!(xs.into_iter().collect::<Vec<_>>(), [0, 2, 4]);
    assert_eq!(s.whole().len(), 3 * 2 * 6);
}

#[test]
fn the_cells_are_the_rule_by_brute_force() {
    for (gap, holes, seed) in [(3.0, 0.25, 0.0), (5.0, 0.5, 3.0), (1.0, 0.9, 7.0)] {
        let knobs = [("size", 24.0), ("gap", gap), ("height", 9.0), ("holes", holes)];
        let s = Shape::of(&with(&[knobs.as_slice(), &[("seed", seed)]].concat()));
        let full = map(&s);
        let q = (holes * 65536.0 + 0.5).floor() as u32;
        for x in 0..24 {
            for y in 0..12 {
                for z in 0..24 {
                    let k = x / (gap as i32 + 1);
                    let wall = x == k * (gap as i32 + 1) && y < 9;
                    let open = hash3(seed as u32, x, y, z) % 65536 < q;
                    let want = (wall && !open).then_some(1 + (k % 2) as u16);
                    assert_eq!(full.get(&[x, y, z]).copied(), want, "{x} {y} {z}");
                }
            }
        }
    }
}

#[test]
fn at_the_defaults_it_holds_its_count_and_the_seed_decides_the_holes() {
    let s = Shape::of(&defaults());
    // 16 walls of 32 by 64 cells, about a quarter open.
    assert_eq!(s.whole().len(), 24581);
    assert_eq!(Shape::of(&defaults()).whole(), s.whole());
    assert_ne!(Shape::of(&with(&[("seed", 1.0)])).whole(), s.whole());
}

#[test]
fn its_changes_are_the_whole_then_a_few_cells_alike_by_seed() {
    let mut values = defaults();
    let edits = SETTINGS.iter().position(|s| s.0 == "edits").unwrap();
    values[edits] = 4.0;
    let mut a = world_changes::feed::<Shape>(&values);
    let first = cells(&a());
    assert_eq!(first, Shape::of(&values).whole());
    let later: Vec<Vec<Change>> = (0..6).map(|_| cells(&a())).collect();
    assert!(later.iter().all(|v| v.len() == 4));
    assert!(later.iter().flatten().all(|c| c.cell.iter().all(|&a| (0..64).contains(&a))));
    let mut b = world_changes::feed::<Shape>(&values);
    assert_eq!(cells(&b()), first);
    assert_eq!((0..6).map(|_| cells(&b())).collect::<Vec<_>>(), later);
}

#[test]
fn its_knobs_are_held_to_their_ranges() {
    let at = |v: [f64; 4]| {
        let s = Shape::of(&[v[0], v[1], v[2], v[3], 0.0, 0.0]);
        (s.size, s.gap, s.height, s.open)
    };
    assert_eq!(at([0.0, 0.0, 0.0, -1.0]), (1, 1, 1, 0));
    assert_eq!(at([9999.0, 999.0, 999.0, 9.0]), (256, 64, 256, 65536));
    assert_eq!(at([f64::NAN; 4]), (1, 1, 1, 0));
    assert_eq!(at([8.0, 2.0, 3.0, 0.5]).3, 32768);
}
