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
fn every_face_of_a_cell_meets_an_empty_one() {
    let s = Shape::of(&with(SETTINGS, &[]));
    let cells = set(&s.whole(0));
    assert_eq!(cells.len() as i32, (s.size.pow(3) + 1) / 2);
    for c in cells.keys() {
        for a in 0..3 {
            for d in [-1, 1] {
                let mut n = *c;
                n[a] += d;
                assert!(!cells.contains_key(&n), "{c:?} and {n:?} share a face");
            }
        }
    }
}
