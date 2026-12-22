use super::*;
use geometry::shared_tests::{set, with, the_whole_then_a_few_cells_alike_by_seed};

#[test]
fn its_changes_are_the_whole_then_a_few_cells_alike_by_seed() {
    the_whole_then_a_few_cells_alike_by_seed::<Edited<Shape>>(
        SETTINGS,
        &[],
        |v| Shape::of(v).whole(v[v.len() - 1] as u32),
    );
}

#[test]
fn towers_stand_on_the_floor_one_cell_across_with_no_overhang() {
    let s = Shape::of(&with(SETTINGS, &[]));
    let cells = set(&s.whole(0));
    assert!((0..s.size).all(|x| (0..s.size).all(|z| cells.contains_key(&[x, 0, z]))), "the floor is whole");
    let mut towers = 0;
    for (c, _) in cells.iter().filter(|c| c.0[1] > 0) {
        assert!(cells.contains_key(&[c[0], c[1] - 1, c[2]]), "{c:?} hangs over nothing");
        for n in [[c[0] + 1, c[1], c[2]], [c[0] - 1, c[1], c[2]], [c[0], c[1], c[2] + 1], [c[0], c[1], c[2] - 1]] {
            assert!(!cells.contains_key(&n), "{c:?} is more than one cell across");
        }
        towers += (c[1] == 1) as i32;
    }
    assert_eq!(towers, (s.size / s.spacing).pow(2));
    let heights: Vec<i32> = (0..s.size).flat_map(|x| (0..s.size).filter_map(move |z| s.tower(x, z, 0))).collect();
    assert!(heights.iter().all(|h| (s.height / 2..=s.height).contains(h)));
    assert!(heights.iter().any(|&h| h != heights[0]), "the heights vary");
}
