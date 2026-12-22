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
fn no_grain_touches_another_and_their_share_is_the_density() {
    let s = Shape::of(&with(SETTINGS, &[]));
    let grains = set(&s.whole(0));
    for c in grains.keys() {
        for d in [-1, 0, 1].iter().flat_map(|&x| [-1, 0, 1].iter().flat_map(move |&y| [-1, 0, 1].map(|z| [x, y, z]))) {
            let n = [c[0] + d[0], c[1] + d[1], c[2] + d[2]];
            assert!(n == *c || !grains.contains_key(&n), "grains at {c:?} and {n:?} touch");
        }
    }
    let candidates = (s.size / 2).pow(3) as f64;
    let share = grains.len() as f64 / candidates;
    assert!((share - s.density).abs() < 0.02, "{share} of the cells for a density of {}", s.density);
    assert_ne!(set(&s.whole(1)).keys().collect::<std::collections::BTreeSet<_>>(), grains.keys().collect());
    assert!(Shape { density: 0.0, ..s }.whole(0).is_empty());
    assert_eq!(Shape { density: 1.0, ..s }.whole(0).len() as f64, candidates);
}
