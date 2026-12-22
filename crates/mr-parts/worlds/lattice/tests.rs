use super::*;
use geometry::shared_tests::{cells, set, with, the_whole_then_a_few_cells_alike_by_seed};

#[test]
fn its_changes_are_the_whole_then_a_few_cells_alike_by_seed() {
    the_whole_then_a_few_cells_alike_by_seed::<Edited<Shape>>(
        SETTINGS,
        &[],
        |v| Shape::of(v).whole(v[v.len() - 1] as u32),
    );
}

#[test]
fn the_lattice_is_its_bars_and_nothing_else() {
    for (period, thickness) in [(4, 1), (5, 2), (2, 1)] {
        let s = Shape { size: 20, period, thickness };
        let whole = set(&s.whole(0));
        // Per period cube: three bars of thickness² cells per period, less the cells counted
        // twice or three times where they cross: 3 t² p - 2 t³.
        let (p, t, n) = (period, thickness, 20 / period);
        if 20 % period == 0 {
            assert_eq!(whole.len() as i32, n * n * n * (3 * t * t * p - 2 * t * t * t), "{s:?}");
        }
        for x in 0..20 {
            for y in 0..20 {
                for z in 0..20 {
                    let on = [x, y, z].iter().filter(|&&a| a % period < thickness).count();
                    assert_eq!(whole.contains_key(&[x, y, z]), on >= 2, "{s:?} at {x} {y} {z}");
                }
            }
        }
    }
}

#[test]
fn a_row_off_its_planes_is_empty_its_whole_length() {
    let s = Shape::of(&with(SETTINGS, &[]));
    assert!((0..s.size).all(|x| s.on([x, 2, 2]).len() < 2));
    assert!((0..s.size).all(|x| s.on([x, 0, 0]).len() >= 2));
}

#[test]
fn its_knobs_are_held_to_their_ranges() {
    // Below or past their ranges, the settings are taken at the nearest end.
    let at = |size: f64, period: f64, thickness: f64| {
        let s = Shape::of(&[size, period, thickness, 0.0, 0.0]);
        (s.size, s.period, s.thickness)
    };
    assert_eq!(at(0.0, 0.0, 0.0), (4, 2, 1));
    assert_eq!(at(-8.0, -3.0, -1.0), (4, 2, 1));
    assert_eq!(at(16.0, 5.0, 9.0), (16, 5, 4));
    assert_eq!(at(16.0, 5.0, 2.0), (16, 5, 2));
}

#[test]
fn it_is_neither_empty_nor_full_at_any_end_of_its_knobs() {
    let ends = [(4.0, 2.0, 1.0), (4.0, 0.0, 9.0), (12.0, 3.0, 2.0), (12.0, 12.0, 11.0), (12.0, 99.0, 1.0)];
    for (size, period, thickness) in ends {
        let values = [size, period, thickness, 4.0, 0.0];
        let s = Shape::of(&values);
        let whole = set(&cells(&geometry::feed::<Edited<Shape>>(&values)()));
        assert!(!whole.is_empty(), "{s:?}: empty");
        assert!((whole.len() as i32) < s.size * s.size * s.size, "{s:?}: full");
    }
}
