use super::*;
use geometry::shared_tests::{cells, with, the_whole_then_a_few_cells_alike_by_seed};

#[test]
fn its_cells_are_floors_pillars_and_air_by_the_rule() {
    let s = Shape::of(&with(SETTINGS, &[]));
    let [dx, dy, dz] = s.dims();
    assert_eq!(dy, 50);
    let whole: std::collections::HashMap<[i32; 3], u16> =
        s.whole().iter().map(|c| (c.cell, c.material)).collect();
    for x in 0..dx {
        for y in 0..dy {
            for z in 0..dz {
                let pillar = x % 16 < 2 && z % 16 < 2;
                let (floor, up) = (y / 10, y % 10);
                let hole = floor > 0 && hash3(0, x / 4, z / 4, floor) % 100 < 30;
                let want = if pillar { 2 } else { u16::from(up < 1 && !hole) };
                assert_eq!(whole.get(&[x, y, z]).copied().unwrap_or(0), want, "{x} {y} {z}");
            }
        }
    }
}

#[test]
fn a_column_has_many_spans_the_ground_has_no_hole_and_the_air_is_long() {
    let s = Shape::of(&with(SETTINGS, &[]));
    let [dx, dy, dz] = s.dims();
    // The ground floor is whole; some column has a floor in every storey (several spans).
    assert!((0..dx).all(|x| (0..dz).all(|z| s.material([x, 0, z]) != 0)));
    let spans = |x, z| (0..dy).filter(|&y| s.material([x, y, z]) != 0 && (y == 0 || s.material([x, y - 1, z]) == 0)).count();
    assert!((0..dx).any(|x| (0..dz).any(|z| spans(x, z) == 5)));
    assert!((0..dx).any(|x| (0..dz).any(|z| spans(x, z) < 5 && !(x % 16 < 2 && z % 16 < 2))));
    // A pillar is one run from the ground to the top; air runs the block long between floors.
    assert!((0..dy).all(|y| s.material([0, y, 0]) == 2));
    assert!((0..dx).all(|x| s.material([x, 5, 8]) == 0));
    assert!((0..dx).filter(|&x| s.material([x, 5, 8]) == 0).count() > dx as usize / 2);
}

#[test]
fn holes_follow_their_share_at_its_ends() {
    let count = |holes: f64| cells(&geometry::feed::<Shape>(&with(SETTINGS, &[("holes", holes)]))()).iter().filter(|c| c.material == 1).count();
    assert!(count(0.0) > count(30.0) && count(30.0) > count(100.0));
    // At 100 only the ground (64 by 64) is left, less the pillars' 4 by 4 columns' cells.
    assert_eq!(count(100.0), 64 * 64 - 16 * 4);
    // At 0 every floor is whole.
    assert_eq!(count(0.0), 5 * (64 * 64 - 16 * 4));
}

#[test]
fn its_changes_are_the_whole_then_a_few_cells_alike_by_seed() {
    let [first, other] = the_whole_then_a_few_cells_alike_by_seed::<Shape>(
        SETTINGS,
        &[],
        |v| Shape::of(v).whole(),
    );
    assert_ne!(first, other, "the holes are by the seed");
}

#[test]
fn its_knobs_are_held_to_their_ranges() {
    let at = |v: [f64; 6]| {
        let s = Shape::of(&[v[0], v[1], v[2], v[3], v[4], v[5], 0.0, 0.0]);
        (s.size, s.storeys, s.thick, s.height, s.pillars, s.holes)
    };
    assert_eq!(at([0.0, 0.0, 0.0, 0.0, 0.0, -5.0]), (8, 1, 1, 1, 4, 0));
    assert_eq!(at([999.0, 99.0, 99.0, 99.0, 999.0, 999.0]), (256, 16, 8, 32, 64, 100));
    assert_eq!(at([f64::NAN, f64::NAN, 2.5, f64::NAN, f64::NAN, 50.5]), (8, 1, 2, 1, 4, 50));
}
