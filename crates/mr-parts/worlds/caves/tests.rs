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
fn rock_is_where_the_noise_is_at_least_open() {
    let s = Shape::of(&with(SETTINGS, &[]));
    let rock = set(&s.whole(0));
    let n = s.size.pow(3) as usize;
    for x in 0..s.size {
        for y in 0..s.size {
            for z in 0..s.size {
                let v = s.noise([x, y, z], 0);
                assert!((0.0..=1.0).contains(&v));
                assert_eq!(rock.contains_key(&[x, y, z]), v >= s.open);
            }
        }
    }
    assert!(rock.len() > n / 5 && rock.len() < n * 4 / 5, "{} of {n} cells of rock", rock.len());
    assert_eq!(Shape { open: 0.0, ..s }.whole(0).len(), n);
    assert!(Shape { open: 1.1, ..s }.whole(0).is_empty());
    assert_ne!(set(&s.whole(1)).len(), rock.len());
}

#[test]
fn the_noise_changes_little_from_a_cell_to_the_next() {
    let s = Shape::of(&with(SETTINGS, &[]));
    for c in [[0, 0, 0], [3, 9, 17], [7, 7, 7], [31, 2, 15]] {
        let step = (s.noise([c[0] + 1, c[1], c[2]], 0) - s.noise(c, 0)).abs();
        assert!(step <= 1.0 / f64::from(s.scale) + 1e-9, "{c:?}: {step}");
    }
}
