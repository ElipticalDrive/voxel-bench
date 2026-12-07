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
fn the_walls_are_where_the_two_nearest_distances_meet_by_hand() {
    // block 8, every point at its block's least corner: walls on the planes between them.
    let s = Shape::of(&with(&[("block", 8.0)]));
    let corner = |b: [i32; 3]| (b.map(|a| a * 8), 0);
    let near = |c| s.near(c, corner);
    assert_eq!(near([4, 0, 0]), Near { first: 4, second: 4, hash: 0 });
    assert_eq!(near([2, 1, 0]), Near { first: 3, second: 7, hash: 0 });
    assert_eq!(near([12, 3, 1]), Near { first: 8, second: 8, hash: 0 });
    assert_eq!(near([5, 2, 0]), Near { first: 5, second: 7, hash: 0 });
    let wall = |c| s.of_near(near(c)) != 0;
    let at = [[4, 0, 0], [3, 0, 0], [5, 0, 0], [12, 3, 1], [9, 9, 9]];
    assert_eq!(at.map(wall), [true, false, false, true, false]);
    let thick = Shape::of(&with(&[("block", 8.0), ("thickness", 3.0)]));
    assert!(thick.of_near(near([5, 0, 0])) != 0 && thick.of_near(near([6, 0, 0])) == 0);
}

#[test]
fn every_chamber_is_closed() {
    for (block, thickness, seed) in [(8.0, 1.0, 0), (5.0, 2.0, 3), (16.0, 1.0, 9)] {
        let s = Shape::of(&with(&[("block", block), ("thickness", thickness)]));
        let n = 24;
        let near = |c: [i32; 3]| s.near(c, |b| s.point(seed, b));
        for x in 0..n {
            for y in 0..n {
                for z in 0..n {
                    let a = near([x, y, z]);
                    if s.of_near(a) != 0 {
                        continue;
                    }
                    for d in [[1, 0, 0], [0, 1, 0], [0, 0, 1]] {
                        let b = near([x + d[0], y + d[1], z + d[2]]);
                        assert!(s.of_near(b) != 0 || b.hash == a.hash, "{x} {y} {z} {d:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn the_points_lie_in_their_blocks_and_move_with_the_seed() {
    let s = Shape::of(&with(&[("block", 10.0)]));
    for b in [[0, 0, 0], [3, -1, 7], [-5, 2, 2]] {
        let (p, _) = s.point(0, b);
        assert!((0..3).all(|a| (b[a] * 10..b[a] * 10 + 10).contains(&p[a])), "{b:?} {p:?}");
        assert_ne!(s.point(0, b), s.point(1, b));
    }
    let full = map(&s, 0);
    let share = full.len() as f64 / 64.0_f64.powi(3);
    assert!(share > 0.05 && share < 0.5, "{share}");
    let colours: std::collections::HashSet<u16> = full.values().copied().collect();
    assert_eq!(colours.len(), 3);
    assert_ne!(s.whole(0), s.whole(1));
}

#[test]
fn a_cell_asked_alone_is_the_whole() {
    for (knobs, seed) in [([20.0, 6.0, 1.0], 0), ([17.0, 4.0, 9.0], 7), ([13.0, 30.0, 4.0], 3)] {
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
    let at = |v: [f64; 3]| {
        let s = Shape::of(&[v[0], v[1], v[2], 0.0, 0.0]);
        (s.size, s.block, s.thickness)
    };
    assert_eq!(at([0.0, 0.0, 0.0]), (1, 4, 1));
    assert_eq!(at([9999.0, 999.0, 999.0]), (256, 64, 32));
    assert_eq!(at([f64::NAN; 3]), (1, 4, 1));
    assert_eq!(at([8.0, 9.0, 9.0]), (8, 9, 4));
}

#[test]
fn it_is_neither_empty_nor_full_at_the_ends_of_its_knobs() {
    let ends = [[16.0, 4.0, 1.0], [256.0, 64.0, 32.0], [64.0, 4.0, 2.0], [64.0, 64.0, 1.0]];
    for v in ends {
        let s = Shape::of(&[&v[..], &[0.0, 0.0]].concat());
        let n = s.whole(0).len();
        assert!(n > 0 && n < (s.size * s.size * s.size) as usize, "{v:?}: {n}");
    }
}
