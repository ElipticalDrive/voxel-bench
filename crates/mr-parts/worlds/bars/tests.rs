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
    words
        .chunks(4)
        .map(|c| Change { cell: [c[0] as i32, c[1] as i32, c[2] as i32], material: c[3] as u16 })
        .collect()
}

/// The rule, cell by cell: the material of (`x`, `y`, `z`) under `s`, 0 = empty, counted out
/// bar by bar rather than by remainders.
fn material(s: &Shape, x: i32, y: i32, z: i32) -> u16 {
    if y == 0 {
        return 1;
    }
    if y > s.tall {
        return 0;
    }
    let shift = if s.turn == 0 { 0 } else { z / s.turn };
    for k in -300..300 {
        let left = k * s.pitch + shift;
        if (left..left + s.width).contains(&x) {
            return if s.alternate && k % 2 != 0 { 3 } else { 2 };
        }
    }
    0
}

/// The cells of `s` as (cell, material) for comparing.
fn of(s: &Shape) -> Vec<([i32; 3], u16)> {
    s.whole().iter().map(|c| (c.cell, c.material)).collect()
}

#[test]
fn the_cells_are_the_rule_by_brute_force() {
    let cases = [(1, 4, 16, 0), (3, 7, 5, 1), (2, 3, 0, 1), (1, 2, 1, 0)];
    for (width, pitch, turn, alternate) in cases {
        let mut values = defaults();
        let knobs = [40, width, pitch, turn, 3, alternate].map(f64::from);
        values[..6].copy_from_slice(&knobs);
        let s = Shape::of(&values);
        let mut want = vec![];
        for x in 0..40 {
            for z in 0..40 {
                for y in 0..4 {
                    let m = material(&s, x, y, z);
                    if m != 0 {
                        want.push(([x, y, z], m));
                    }
                }
            }
        }
        want.sort();
        let mut got = of(&s);
        got.sort();
        assert_eq!(got, want, "width {width} pitch {pitch} turn {turn} alternate {alternate}");
    }
}

#[test]
fn turn_zero_is_aligned_and_a_turn_moves_the_bars_one_cell_per_turn() {
    let aligned = Shape::of(&with("turn", 0.0));
    assert!((0..128).all(|x| (0..128).all(|z| aligned.bar(x, z) == aligned.bar(x, 0))));
    // Default: one cell wide every 4, one cell along x per 16 along z.
    let s = Shape::of(&defaults());
    for z in 0..128 {
        let bars: Vec<i32> = (0..128).filter(|&x| s.bar(x, z) != 0).collect();
        let want: Vec<i32> = (0..32).map(|k| 4 * k + (z / 16) % 4).collect();
        assert_eq!(bars, want, "z {z}");
    }
}

#[test]
fn alternate_bars_are_stripes_of_two_materials() {
    let plain = Shape::of(&defaults());
    assert!((0..128).all(|x| [0, 2].contains(&plain.bar(x, 0))));
    let striped = Shape::of(&with("alternate", 1.0));
    let row: Vec<u16> = (0..128).map(|x| striped.bar(x, 0)).filter(|&m| m != 0).collect();
    assert_eq!(row, (0..32).map(|k| 2 + k % 2).collect::<Vec<u16>>());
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
    let (lo, e) = Shape::of(&values).cube();
    assert!(later.iter().flatten().all(|c| c.cell.iter().all(|&a| (lo..lo + e).contains(&a))));
    let mut b = world_changes::feed::<Shape>(&values);
    assert_eq!(cells(&b()), first);
    assert_eq!((0..6).map(|_| cells(&b())).collect::<Vec<_>>(), later);
    let mut seeded = values.clone();
    seeded[SETTINGS.iter().position(|s| s.0 == "seed").unwrap()] = 1.0;
    let mut other = world_changes::feed::<Shape>(&seeded);
    other();
    let mut same = world_changes::feed::<Shape>(&values);
    same();
    assert_ne!(cells(&other()), cells(&same()), "the edits are by the seed");
}

#[test]
fn its_knobs_are_held_to_their_ranges() {
    let at = |v: [f64; 6]| {
        let s = Shape::of(&[v[0], v[1], v[2], v[3], v[4], v[5], 0.0, 0.0]);
        (s.size, s.width, s.pitch, s.turn, s.tall, s.alternate)
    };
    assert_eq!(at([0.0, 0.0, 0.0, -1.0, 0.0, -1.0]), (1, 1, 2, 0, 1, false));
    assert_eq!(at([9999.0, 999.0, 999.0, 9999.0, 999.0, 9.0]), (512, 64, 256, 512, 64, true));
    assert_eq!(at([f64::NAN; 6]), (1, 1, 2, 0, 1, false));
    // The pitch leaves a gap of at least one cell.
    assert_eq!(at([8.0, 5.0, 3.0, 0.0, 1.0, 0.0]).2, 6);
}
