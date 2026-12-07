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
fn the_plan_is_walls_and_rooms_by_hand() {
    // hex 8: row height round(8 sqrt(3) / 2) = 7; centres (0, 0), (8, 0), (4, 7), (-4, 7).
    let s = Shape::of(&with(&[("hex", 8.0)]));
    assert_eq!(s.row(), 7);
    // (3, 0): doubled (7, 1), squared distances 36 to (1, 1) and 100 to (17, 1): 64 >= 32.
    let at = |x, z| s.plan(x, z);
    let rooms = [at(0, 0), at(3, 0), at(2, 2), at(2, 5)];
    assert_eq!(rooms, [Some([0, 0]), Some([0, 0]), Some([0, 0]), Some([0, 1])]);
    // (4, 0) on the bisector of (0, 0) and (8, 0); (2, 3) and (2, 4): 52 and 80, 80 and 52.
    assert_eq!([at(4, 0), at(2, 3), at(2, 4)], [None; 3]);
    let thick = Shape::of(&with(&[("hex", 8.0), ("thickness", 3.0)]));
    assert_eq!([thick.plan(3, 0), thick.plan(2, 0)], [None, Some([0, 0])]);
}

#[test]
fn every_room_is_closed_and_a_wall_is_near_in_every_direction() {
    for (hex, thickness) in [(8.0, 1.0), (12.0, 1.0), (6.0, 2.0), (20.0, 5.0), (4.0, 2.0)] {
        let s = Shape::of(&with(&[("hex", hex), ("thickness", thickness)]));
        let n = 80;
        for x in 0..n {
            for z in 0..n {
                let Some(room) = s.plan(x, z) else { continue };
                for (dx, dz) in [(1, 0), (0, 1)] {
                    let next = s.plan(x + dx, z + dz);
                    assert!(next.is_none() || next == Some(room), "{hex} {thickness}: {x} {z}");
                }
                for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    // a hexagon is hex across along x and 2 hex / sqrt(3) along z
                    let far = s.hex + s.hex / 6 + 1;
                    let near = (1..=far).any(|k| s.plan(x + k * dx, z + k * dz).is_none());
                    assert!(near, "{hex} {thickness}: {x} {z} towards {dx} {dz}");
                }
            }
        }
    }
}

#[test]
fn the_walls_are_thin_and_run_the_whole_height() {
    let s = Shape::of(&with(&[("size", 48.0), ("hex", 12.0), ("storey", 8.0)]));
    let full = map(&s, 3);
    let walls = (0..48).flat_map(|x| (0..48).map(move |z| (x, z)));
    let walls: Vec<(i32, i32)> = walls.filter(|&(x, z)| s.plan(x, z).is_none()).collect();
    assert!(walls.len() * 4 < 48 * 48, "a small share: {}", walls.len());
    for &(x, z) in &walls {
        assert!((0..48).all(|y| full.get(&[x, y, z]) == Some(&1)), "{x} {z}");
    }
}

#[test]
fn floors_close_all_rooms_but_one_in_four_every_storey() {
    let s = Shape::of(&with(&[("size", 64.0), ("hex", 8.0), ("storey", 5.0)]));
    let full = map(&s, 1);
    let (mut open, mut closed) = (0, 0);
    for x in 0..64 {
        for z in 0..64 {
            let Some(room) = s.plan(x, z) else { continue };
            for y in 0..64 {
                let m = full.get(&[x, y, z]).copied();
                match y % 5 {
                    0 => assert_eq!(m, s.floored(1, room, y).then_some(2), "{x} {y} {z}"),
                    _ => assert_eq!(m, None, "{x} {y} {z}"),
                }
            }
        }
    }
    for i in -1..10 {
        for j in -1..10 {
            for y in (0..64).step_by(5) {
                match s.floored(1, [i, j], y) {
                    true => closed += 1,
                    false => open += 1,
                }
            }
        }
    }
    assert!(open * 6 > open + closed && open * 3 < open + closed, "{open} of {}", open + closed);
    assert_ne!(s.whole(1), s.whole(2));
}

#[test]
fn a_cell_asked_alone_is_the_whole() {
    for (knobs, seed) in [
        ([30.0, 8.0, 1.0, 6.0], 0),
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
        (s.size, s.hex, s.thickness, s.storey)
    };
    assert_eq!(at([0.0, 0.0, 0.0, 0.0]), (1, 4, 1, 2));
    assert_eq!(at([9999.0, 999.0, 999.0, 999.0]), (256, 64, 32, 64));
    assert_eq!(at([f64::NAN; 4]), (1, 4, 1, 2));
    assert_eq!(at([8.0, 9.0, 9.0, 5.0]), (8, 8, 4, 5));
}

#[test]
fn it_is_neither_empty_nor_full_at_the_ends_of_its_knobs() {
    let ends = [[3.0, 4.0, 1.0, 2.0], [256.0, 64.0, 32.0, 64.0], [64.0, 4.0, 2.0, 64.0]];
    for v in ends {
        let s = Shape::of(&[&v[..], &[0.0, 0.0]].concat());
        let n = s.whole(0).len();
        assert!(n > 0 && n < (s.size * s.size * s.size) as usize, "{v:?}: {n}");
    }
}
