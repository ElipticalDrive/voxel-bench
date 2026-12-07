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
fn the_rings_are_walked_once_round_from_past_their_corner() {
    let ring1 = [[1, 0], [1, 1], [0, 1], [-1, 1], [-1, 0], [-1, -1], [0, -1], [1, -1]];
    assert_eq!(ring1.map(round), [0, 1, 2, 3, 4, 5, 6, 7]);
    let mut ring2: Vec<i32> = (-2..=2)
        .flat_map(|dx| (-2..=2).map(move |dz| [dx, dz]))
        .filter(|d: &[i32; 2]| d[0].abs().max(d[1].abs()) == 2)
        .map(round)
        .collect();
    ring2.sort();
    assert_eq!(ring2, (0..16).collect::<Vec<_>>());
    assert_eq!([[2, -1], [2, 2], [-2, 2], [-2, -2], [2, -2]].map(round), [0, 3, 7, 11, 15]);
}

#[test]
fn the_steps_climb_one_cell_a_sector_by_hand() {
    // storey 8: on ring 1 each cell is a sector of its own, on ring 2 each two cells.
    let s = Shape::of(&with(&[("storey", 8.0)]));
    let up = Turn { phase: 0, reversed: false };
    let steps = |turn: Turn, r: i32, y: i32| -> Vec<[i32; 2]> {
        let mut v: Vec<[i32; 2]> = (-r..=r)
            .flat_map(|dx| (-r..=r).map(move |dz| [dx, dz]))
            .filter(|d| d[0].abs().max(d[1].abs()) == r && s.step(turn, *d, y))
            .collect();
        v.sort();
        v
    };
    assert_eq!(steps(up, 1, 0), [[1, 0]]);
    assert_eq!(steps(up, 1, 2), [[0, 1]]);
    assert_eq!(steps(up, 1, 9), [[1, 1]]);
    assert_eq!(steps(up, 2, 0), [[2, -1], [2, 0]]);
    assert_eq!(steps(Turn { phase: 3, reversed: false }, 1, 0), [[-1, 1]]);
    assert_eq!(steps(Turn { phase: 0, reversed: true }, 1, 0), [[1, -1]]);
    assert!(!s.step(up, [0, 0], 0) && !s.step(up, [5, 0], 0), "pillar and outside");
}

#[test]
fn every_stair_column_holds_one_step_a_storey_and_the_pillars_stand_whole() {
    let s = Shape::of(&with(&[("size", 40.0), ("spacing", 10.0), ("width", 3.0), ("storey", 7.0)]));
    let full = map(&s, 2);
    for (i, j) in [(0, 0), (1, 3), (3, 2)] {
        let (cx, cz) = (i * 10 + 5, j * 10 + 5);
        assert!((0..40).all(|y| full.get(&[cx, y, cz]) == Some(&1)), "pillar {i} {j}");
        for dx in -4..=4 {
            for dz in -4..=4 {
                let ys: Vec<i32> =
                    (0..40).filter(|&y| full.contains_key(&[cx + dx, y, cz + dz])).collect();
                let r = i32::max(dx.abs(), dz.abs());
                match r {
                    0 => assert_eq!(ys.len(), 40),
                    1..=3 => {
                        assert!(ys.windows(2).all(|w| w[1] - w[0] == 7), "{dx} {dz}: {ys:?}");
                        assert!(ys[0] < 7 && ys[ys.len() - 1] >= 33, "{dx} {dz}: {ys:?}");
                    }
                    _ => assert!(ys.is_empty(), "{dx} {dz}: {ys:?}"),
                }
            }
        }
    }
}

#[test]
fn a_cell_asked_alone_is_the_whole() {
    for (knobs, seed) in [
        ([30.0, 8.0, 3.0, 6.0], 0),
        ([21.0, 5.0, 9.0, 2.0], 7),
        ([17.0, 13.0, 4.0, 30.0], 3),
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
fn the_seed_decides_each_stairs_start_and_turning() {
    let s = Shape::of(&defaults());
    let turns: Vec<Turn> = (0..4).flat_map(|i| (0..4).map(move |j| s.turn(0, i, j))).collect();
    assert!(turns.iter().all(|t| (0..12).contains(&t.phase)));
    assert!(turns.iter().any(|t| t.reversed) && turns.iter().any(|t| !t.reversed));
    assert!(turns.iter().any(|t| t.phase != turns[0].phase));
    assert_ne!(s.whole(0), s.whole(1));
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
    let at = |v: [f64; 4]| {
        let s = Shape::of(&[v[0], v[1], v[2], v[3], 0.0, 0.0]);
        (s.size, s.spacing, s.width, s.storey)
    };
    assert_eq!(at([0.0, 0.0, 0.0, 0.0]), (1, 4, 1, 2));
    assert_eq!(at([9999.0, 999.0, 999.0, 999.0]), (256, 64, 31, 64));
    assert_eq!(at([f64::NAN; 4]), (1, 4, 1, 2));
    assert_eq!(at([8.0, 9.0, 9.0, 5.0]).2, 3);
}

#[test]
fn it_is_neither_empty_nor_full_at_the_ends_of_its_knobs() {
    let ends = [[3.0, 4.0, 1.0, 2.0], [256.0, 64.0, 31.0, 64.0], [64.0, 4.0, 1.0, 64.0]];
    for v in ends {
        let s = Shape::of(&[&v[..], &[0.0, 0.0]].concat());
        let n = s.whole(0).len();
        assert!(n > 0 && n < (s.size * s.size * s.size) as usize, "{v:?}: {n}");
    }
}
