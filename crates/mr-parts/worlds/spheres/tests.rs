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

/// The material of cell `c` under `s`, 0 = empty: inside its own grid cell's ball or not.
fn material(s: &Shape, c: [i32; 3]) -> u16 {
    let b = s.ball(c.map(|a| a.div_euclid(s.spacing)));
    if b.holds(c) { b.material } else { 0 }
}

#[test]
fn at_spacing_three_radius_one_every_ball_is_a_cross_at_three_g_plus_one() {
    // r = 1, room 1, so o = 1 on every axis: the centre and its six neighbours.
    let s = Shape::of(&with(&[("size", 12.0), ("spacing", 3.0), ("radius", 1.0)]));
    let full = map(&s);
    assert_eq!(full.len(), 4 * 4 * 4 * 7);
    for x in 0..12 {
        for y in 0..12 {
            for z in 0..12 {
                let off = [x, y, z].map(|a| (a % 3 - 1i32).abs());
                let want = off.iter().sum::<i32>() <= 1;
                assert_eq!(full.contains_key(&[x, y, z]), want, "{x} {y} {z}");
            }
        }
    }
    assert!(full.values().all(|m| (1..=4).contains(m)));
}

#[test]
fn at_spacing_five_radius_two_balls_are_seven_or_thirty_three_cells_and_corners_empty() {
    // r = 2: centre 5 g + 2, 33 cells; r = 1: centre 5 g + 1 to 5 g + 3, 7 cells. A corner
    // of a grid cell lies at least 12 (r = 2) or 3 (r = 1) away in squares: never inside.
    let s = Shape::of(&with(&[("size", 20.0), ("spacing", 5.0), ("radius", 2.0)]));
    let full = map(&s);
    let mut sizes = HashMap::new();
    for c in full.keys() {
        *sizes.entry(c.map(|a| a / 5)).or_insert(0) += 1;
    }
    assert_eq!(sizes.len(), 64);
    assert!(sizes.values().all(|&n| n == 7 || n == 33), "{sizes:?}");
    assert!(sizes.values().any(|&n| n == 7) && sizes.values().any(|&n| n == 33));
    for g in sizes.keys() {
        for k in 0..8 {
            let c = [0, 1, 2].map(|a| g[a] * 5 + 4 * (k >> a & 1));
            assert!(!full.contains_key(&c), "corner {c:?}");
        }
    }
}

#[test]
fn the_cells_are_the_rule_by_brute_force() {
    for (spacing, radius, seed) in [(16.0, 7.0, 0.0), (7.0, 3.0, 5.0), (4.0, 1.0, 9.0)] {
        let knobs = [("size", 30.0), ("spacing", spacing), ("radius", radius), ("seed", seed)];
        let s = Shape::of(&with(&knobs));
        let full = map(&s);
        // Every ball within a grid cell of the cell's own, not assuming each stays in its own.
        let near = |c: [i32; 3]| {
            let mut m = 0;
            for i in 0..27 {
                let g = [i / 9, i / 3 % 3, i % 3].map(|d| d - 1);
                let b = s.ball([0, 1, 2].map(|a| c[a].div_euclid(s.spacing) + g[a]));
                if b.holds(c) {
                    assert_eq!(m, 0, "two balls hold {c:?}");
                    m = b.material;
                }
            }
            m
        };
        for i in 0..30 * 30 * 30 {
            let c = [i / 900, i / 30 % 30, i % 30];
            assert_eq!(full.get(&c).copied().unwrap_or(0), near(c), "{c:?}");
            assert_eq!(material(&s, c), near(c));
        }
        assert_eq!(full.len(), s.whole().len(), "each cell once");
    }
}

#[test]
fn at_the_defaults_it_holds_its_count_and_the_seed_decides_the_balls() {
    let s = Shape::of(&defaults());
    assert_eq!(s.whole().len(), 24080);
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
    let at = |v: [f64; 3]| {
        let s = Shape::of(&[v[0], v[1], v[2], 0.0, 0.0]);
        (s.size, s.spacing, s.radius)
    };
    assert_eq!(at([0.0, 0.0, 0.0]), (1, 3, 1));
    assert_eq!(at([9999.0, 999.0, 999.0]), (256, 64, 31));
    assert_eq!(at([f64::NAN; 3]), (1, 3, 1));
    assert_eq!(at([8.0, 10.0, 9.0]).2, 4);
}
