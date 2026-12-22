use super::*;
use geometry::shared_tests::{with, the_whole_then_a_few_cells_alike_by_seed};

#[test]
fn the_columns_are_the_rule_by_brute_force() {
    let mut values = with(SETTINGS, &[("rarity", 7.0)]);
    values[4] = 5.0;
    let s = Shape::of(&values);
    for (x, z) in (0..96).flat_map(|x| (0..96).map(move |z| (x, z))) {
        let post = hash3(0, x, z, 0).is_multiple_of(7);
        let up = hash3(0, x, z, 1).is_multiple_of(5);
        assert_eq!(s.column(x, z), if post { 26 } else { 6 + up as i32 }, "({x}, {z})");
    }
    // Every column's cells are full from the ground to its height and no more.
    let whole = s.whole();
    let total: i32 = (0..96).flat_map(|x| (0..96).map(move |z| (x, z))).map(|(x, z)| s.column(x, z)).sum();
    assert_eq!(whole.len() as i32, total);
    assert!(whole.iter().all(|c| c.cell[1] < s.column(c.cell[0], c.cell[2])));
}

#[test]
fn with_no_posts_and_no_ripple_it_is_one_flat_floor() {
    let s = Shape::of(&with(SETTINGS, &[("rarity", 65536.0)]));
    assert!((0..96).all(|x| (0..96).all(|z| s.column(x, z) == 6)));
    assert_eq!(s.whole().len(), 96 * 96 * 6);
    // A larger rarity than the end is held to it: still none.
    assert_eq!(Shape::of(&with(SETTINGS, &[("rarity", 1e9)])).rarity, 65536);
}

#[test]
fn posts_are_rare_and_stand_above_a_rippled_floor() {
    let s = Shape::of(&with(SETTINGS, &[]));
    let posts = (0..96).flat_map(|x| (0..96).map(move |z| (x, z))).filter(|&(x, z)| s.post(x, z)).count();
    assert!((1..=60).contains(&posts), "{posts} posts in 9216 columns at one in 512");
    let mut rippled = with(SETTINGS, &[]);
    rippled[4] = 2.0;
    let r = Shape::of(&rippled);
    let all: Vec<i32> = (0..96).flat_map(|x| (0..96).map(move |z| (x, z))).map(|(x, z)| r.column(x, z)).collect();
    // The height range of the floor stays 1; posts alone rise above it.
    assert!(all.iter().all(|&h| h == 6 || h == 7 || h == 26));
    assert!(all.contains(&6) && all.contains(&7));
    // Ripple 1 is held to 2 (not every column lifted), 0 is off.
    assert_eq!(Shape::of(&with(SETTINGS, &[("ripple", 1.0)])).ripple, 2);
    assert_eq!(Shape::of(&with(SETTINGS, &[("ripple", 0.0)])).ripple, 0);
    // Rarity 1: every column a post.
    let all_posts = Shape::of(&with(SETTINGS, &[("rarity", 1.0)]));
    assert!((0..20).all(|x| all_posts.column(x, 3) == 26));
}

#[test]
fn its_changes_are_the_whole_then_a_few_cells_alike_by_seed() {
    the_whole_then_a_few_cells_alike_by_seed::<Shape>(SETTINGS, &[], |v| Shape::of(v).whole());
}

#[test]
fn its_knobs_are_held_to_their_ranges() {
    let at = |v: [f64; 5]| {
        let s = Shape::of(&[v[0], v[1], v[2], v[3], v[4], 0.0, 0.0]);
        (s.size, s.floor, s.tall, s.rarity, s.ripple)
    };
    assert_eq!(at([0.0, 0.0, 0.0, 0.0, -3.0]), (1, 1, 2, 1, 0));
    assert_eq!(at([9999.0, 999.0, 999.0, 1e9, 999.0]), (512, 128, 128, 65536, 64));
    assert_eq!(at([f64::NAN; 5]), (1, 1, 2, 1, 0));
}
