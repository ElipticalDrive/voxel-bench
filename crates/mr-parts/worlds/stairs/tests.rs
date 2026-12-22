use super::*;
use geometry::shared_tests::{with, the_whole_then_a_few_cells_alike_by_seed};

#[test]
fn its_columns_rise_by_the_rule_and_wrap() {
    let values = [32.0, 4.0, 8.0, 5.0, 0.0, 0.0];
    let s = Shape::of(&values);
    let whole: std::collections::HashSet<[i32; 3]> = s.whole().iter().map(|c| c.cell).collect();
    for x in 0..32 {
        for z in 0..32 {
            let h = 1 + (x / 4 + z / 8) % 5;
            for y in 0..8 {
                assert_eq!(whole.contains(&[x, y, z]), y < h, "{x} {y} {z}");
            }
        }
    }
    assert!(whole.iter().all(|c| (0..32).contains(&c[0]) && (0..32).contains(&c[2]) && c[1] >= 0));
}

#[test]
fn slant_zero_is_a_staircase_along_x_alone_and_one_surface_a_column() {
    let s = Shape::of(&with(SETTINGS, &[]));
    // Along z every column is the same height; along x it steps one cell every 4, wrapping at 16.
    assert!((0..64).all(|x| (0..64).all(|z| s.height(x, z) == s.height(x, 0))));
    assert_eq!((0..64).map(|x| s.height(x, 0)).max(), Some(16));
    assert_eq!(s.height(3, 0), 1);
    assert_eq!(s.height(4, 0), 2);
    assert_eq!(s.height(64 - 1, 0), 16);
    // One surface a column: cells below the height all set, none above.
    let cells: Vec<Change> = s.whole();
    let column = |x: i32, z: i32| {
        let mut ys: Vec<i32> = cells.iter().filter(|c| c.cell[0] == x && c.cell[2] == z).map(|c| c.cell[1]).collect();
        ys.sort();
        ys
    };
    assert!((0..64).all(|x| column(x, 5) == (0..s.height(x, 5)).collect::<Vec<_>>()));
    // The slant makes the other axis step too.
    let t = Shape::of(&with(SETTINGS, &[("slant", 4.0)]));
    assert_ne!(t.height(0, 0), t.height(0, 4));
}

#[test]
fn its_changes_are_the_whole_then_a_few_cells_alike_by_seed() {
    the_whole_then_a_few_cells_alike_by_seed::<Shape>(SETTINGS, &[], |v| Shape::of(v).whole());
}

#[test]
fn its_knobs_are_held_to_their_ranges() {
    let at = |v: [f64; 4]| {
        let s = Shape::of(&[v[0], v[1], v[2], v[3], 0.0, 0.0]);
        (s.size, s.run, s.slant, s.rise)
    };
    assert_eq!(at([0.0, 0.0, -3.0, 0.0]), (1, 1, 0, 1));
    assert_eq!(at([9999.0, 999.0, 999.0, 9999.0]), (512, 64, 64, 256));
    assert_eq!(at([f64::NAN, f64::NAN, f64::NAN, f64::NAN]), (1, 1, 0, 1));
}
