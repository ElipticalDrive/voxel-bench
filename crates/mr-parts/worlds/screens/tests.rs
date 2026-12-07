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

/// The full cells of `s` under `seed` by cell.
fn map(s: &Shape, seed: u32) -> HashMap<[i32; 3], u16> {
    s.whole(seed).iter().map(|c| (c.cell, c.material)).collect()
}

#[test]
fn without_shift_the_bars_stand_where_the_rule_puts_them() {
    // spacing 4: walls at x = 0, 4, 8 of materials 1, 2, 1; window 2, bar 1: a bar where y or
    // z is a multiple of 3; 6 of 10 rows are window rows, so 100 - 36 bar cells a wall.
    let knobs = [("size", 10.0), ("spacing", 4.0), ("window", 2.0), ("bar", 1.0), ("shift", 0.0)];
    let s = Shape::of(&with(&knobs));
    let full = map(&s, 0);
    assert_eq!(full.len(), 3 * 64);
    for (cell, want) in [
        ([0, 0, 5], Some(1)),
        ([0, 5, 6], Some(1)),
        ([0, 4, 5], None),
        ([4, 3, 1], Some(2)),
        ([4, 1, 1], None),
        ([8, 2, 9], Some(1)),
        ([8, 1, 2], None),
        ([1, 0, 0], None),
        ([9, 3, 3], None),
    ] {
        assert_eq!(full.get(&cell).copied(), want, "{cell:?}");
    }
}

#[test]
fn without_shift_the_windows_line_up_and_with_it_they_do_not() {
    let s = Shape::of(&with(&[("shift", 0.0)]));
    let full = map(&s, 0);
    // Along x through a window of the first wall nothing is met.
    for x in 0..s.size {
        assert_eq!(full.get(&[x, 2, 2]), None);
    }
    let s = Shape::of(&defaults());
    let walls: Vec<[i32; 2]> = (0..16).map(|k| s.offsets(0, k)).collect();
    assert!(walls.iter().flatten().all(|&o| (0..=3).contains(&o)));
    assert!(walls.iter().any(|&o| o != walls[0]), "{walls:?}");
    // The seed decides the shifts.
    assert_ne!(s.whole(0), s.whole(1));
}

#[test]
fn a_cell_asked_alone_is_the_whole() {
    for (knobs, seed) in [
        ([24.0, 3.0, 2.0, 1.0, 2.0], 0),
        ([17.0, 5.0, 3.0, 2.0, 4.0], 7),
        ([9.0, 2.0, 1.0, 1.0, 1.0], 3),
    ] {
        let s = Shape::of(&[&knobs[..], &[0.0, seed as f64]].concat());
        let full = map(&s, seed);
        assert_eq!(full.len(), s.whole(seed).len(), "each cell once");
        for x in -1..=s.size {
            for y in -1..=s.size {
                for z in -1..=s.size {
                    let alone = Some(s.material(seed, [x, y, z])).filter(|&m| m != 0);
                    assert_eq!(full.get(&[x, y, z]).copied(), alone, "{x} {y} {z}");
                }
            }
        }
    }
}

#[test]
fn the_cells_are_the_rule_by_brute_force() {
    let s = Shape::of(&with(&[("size", 20.0), ("spacing", 3.0), ("window", 3.0), ("bar", 2.0)]));
    for seed in [0, 5] {
        let full = map(&s, seed);
        for x in 0..20 {
            for y in 0..20 {
                for z in 0..20 {
                    let k = x / 3;
                    let [oy, oz] = [0, 1].map(|a| (hash3(seed, k, a, TAG) % 4) as i32);
                    let bar = (y + oy) % 5 < 2 || (z + oz) % 5 < 2;
                    let want = (x % 3 == 0 && bar).then_some(1 + (k % 2) as u16);
                    assert_eq!(full.get(&[x, y, z]).copied(), want, "{x} {y} {z}");
                }
            }
        }
    }
}

#[test]
fn its_changes_are_the_whole_then_a_few_cells_alike_by_seed() {
    let mut values = defaults();
    let edits = SETTINGS.iter().position(|s| s.0 == "edits").unwrap();
    values[edits] = 4.0;
    let mut a = world_changes::feed::<Edited<Shape>>(&values);
    let first = cells(&a());
    assert_eq!(first, Shape::of(&values).whole(0));
    let later: Vec<Vec<Change>> = (0..6).map(|_| cells(&a())).collect();
    assert!(later.iter().all(|v| v.len() == 4));
    assert!(later.iter().flatten().all(|c| c.cell.iter().all(|&a| (0..64).contains(&a))));
    let mut b = world_changes::feed::<Edited<Shape>>(&values);
    assert_eq!(cells(&b()), first);
    assert_eq!((0..6).map(|_| cells(&b())).collect::<Vec<_>>(), later);
    let mut other = world_changes::feed::<Edited<Shape>>(&with(&[("seed", 1.0)]));
    assert_ne!(cells(&other()), first);
    assert_ne!((0..6).map(|_| cells(&other())).collect::<Vec<_>>(), later);
}

#[test]
fn its_knobs_are_held_to_their_ranges() {
    let at = |v: [f64; 5]| {
        let s = Shape::of(&[v[0], v[1], v[2], v[3], v[4], 0.0, 0.0]);
        (s.size, s.spacing, s.window, s.bar, s.shift)
    };
    assert_eq!(at([0.0, 0.0, 0.0, 0.0, -1.0]), (1, 2, 1, 1, 0));
    assert_eq!(at([9999.0, 999.0, 999.0, 999.0, 999.0]), (256, 64, 64, 64, 127));
    assert_eq!(at([f64::NAN; 5]), (1, 2, 1, 1, 0));
    assert_eq!(at([8.0, 3.0, 2.0, 1.0, 9.0]).4, 2);
}

#[test]
fn it_is_neither_empty_nor_full_at_the_ends_of_its_knobs() {
    let ends = [
        [2.0, 2.0, 1.0, 1.0, 0.0],
        [256.0, 64.0, 64.0, 64.0, 127.0],
        [64.0, 2.0, 64.0, 1.0, 64.0],
    ];
    for v in ends {
        let s = Shape::of(&[&v[..], &[0.0, 0.0]].concat());
        let n = s.whole(0).len();
        assert!(n > 0 && n < (s.size * s.size * s.size) as usize, "{v:?}: {n}");
    }
}
