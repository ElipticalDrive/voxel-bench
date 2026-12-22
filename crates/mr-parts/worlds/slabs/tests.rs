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
fn each_layer_is_whole_or_empty_and_plates_are_gap_apart() {
    let s = Shape::of(&with(SETTINGS, &[]));
    let cells = set(&s.whole(0));
    let full: Vec<i32> = (0..s.size).filter(|&y| cells.contains_key(&[0, y, 0])).collect();
    for y in 0..s.size {
        let n = (0..s.size).flat_map(|x| (0..s.size).map(move |z| [x, y, z])).filter(|c| cells.contains_key(c)).count();
        assert_eq!(n, if full.contains(&y) { (s.size * s.size) as usize } else { 0 }, "layer {y}");
    }
    assert_eq!(full[..4], [0, 1, 10, 11]);
    assert_eq!(cells.len(), full.len() * (s.size * s.size) as usize);
}
