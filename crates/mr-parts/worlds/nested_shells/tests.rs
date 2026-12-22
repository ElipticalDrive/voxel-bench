use std::collections::HashSet;

use super::*;
use geometry::shared_tests::{cells, set_once, with, the_whole_then_a_few_cells_alike_by_seed};

/// The cell at distance `t` from the centre along `u`.
fn at(u: [f64; 3], t: f64) -> [i32; 3] {
    u.map(|a| CENTRE + (a * t).round() as i32)
}

#[test]
fn its_changes_are_the_whole_then_a_few_cells_alike_by_seed() {
    let [first, other] = the_whole_then_a_few_cells_alike_by_seed::<Edited<Shape>>(
        SETTINGS,
        &[],
        |v| Shape::of(v).whole(v[v.len() - 1] as u32),
    );
    assert_ne!(first, other);
}

/// The cells of the shell world's spheres the shape's shells are, with no window cut.
fn spheres(s: &Shape) -> HashSet<[i32; 3]> {
    (0..s.shells).flat_map(|k| s.shell(k).cells()).map(|c| c.0).collect()
}

#[test]
fn without_windows_it_is_the_shell_worlds_spheres_and_with_them_fewer_of_their_cells() {
    for values in [with(SETTINGS, &[("windows", 0.0)]), with(SETTINGS, &[("window", 0.0)])] {
        let s = Shape::of(&values);
        let whole = set_once(&s.whole(3));
        assert_eq!(whole.keys().copied().collect::<HashSet<_>>(), spheres(&s));
    }
    let s = Shape::of(&with(SETTINGS, &[]));
    let whole = set_once(&s.whole(3));
    let all = spheres(&s);
    assert!(whole.keys().all(|c| all.contains(c)) && whole.len() < all.len());
    // Each cell is of its shell's material, inside out; between two shells an empty cell.
    for (c, &m) in &whole {
        let k = (0..s.shells).find(|&k| s.shell(k).holds(*c)).unwrap();
        assert_eq!(m, Shape::material(k), "{c:?}");
    }
    assert!(s.spacing > s.thickness);
}

#[test]
fn a_line_of_sight_passes_each_window_and_lined_up_windows_of_several_shells() {
    for seed in 0..3 {
        let s = Shape::of(&with(SETTINGS, &[]));
        let whole = set_once(&s.whole(seed));
        let pool = s.pool(seed);
        let mut shells_of = vec![0; pool.len()];
        for k in 0..s.shells {
            let r = s.spacing * (k + 1);
            for j in s.windows_of(k, seed) {
                shells_of[j] += 1;
                // Through shell k along its window's direction, no cell of shell k.
                for i in 0..=40 * s.thickness {
                    let c = at(pool[j], f64::from(r - s.thickness) + f64::from(i) / 40.0);
                    assert!(!(whole.contains_key(&c) && s.shell(k).holds(c)), "seed {seed}: shell {k}, window {j} at {c:?}");
                }
            }
        }
        assert!(shells_of.iter().filter(|&&n| n >= 2).count() >= 2, "seed {seed}: no windows lined up: {shells_of:?}");
    }
}

#[test]
fn a_ray_past_every_window_crosses_every_shell_wall_thin() {
    let s = Shape::of(&with(SETTINGS, &[]));
    let whole = set_once(&s.whole(0));
    let pool = s.pool(0);
    let (mut rays, mut crossing_all) = (0, 0);
    for i in 0..200u32 {
        let z = 2.0 * share(hash2(77, i, 1)) - 1.0;
        let phi = share(hash2(77, i, 2)) * std::f64::consts::TAU;
        let u = [(1.0 - z * z).sqrt() * phi.cos(), (1.0 - z * z).sqrt() * phi.sin(), z];
        let ts: Vec<f64> = (0..=s.spacing * s.shells * 20).map(|n| f64::from(n) / 20.0).collect();
        let on_a_shell = |c: [i32; 3]| (0..s.shells).any(|k| s.shell(k).holds(c));
        if ts.iter().any(|&t| on_a_shell(at(u, t)) && pool.iter().any(|&p| s.in_window(at(u, t), p))) {
            continue;
        }
        rays += 1;
        // The runs of filled cells along the ray, each as long as it is (in cells along it).
        let mut runs = vec![];
        let mut run = 0.0;
        for &t in &ts {
            if whole.contains_key(&at(u, t)) {
                run += 0.05;
            } else if run > 0.0 {
                runs.push(run);
                run = 0.0;
            }
        }
        if run > 0.0 {
            runs.push(run);
        }
        assert!(runs.iter().all(|&r| r <= f64::from(s.thickness) * 2.0 + 0.5), "{u:?}: {runs:?}");
        if runs.len() == s.shells as usize {
            crossing_all += 1;
        }
    }
    assert!(rays >= 50, "{rays} rays past every window");
    assert!(crossing_all * 10 >= rays * 9, "{crossing_all} of {rays} cross all {} walls", s.shells);
}

#[test]
fn its_knobs_are_held_to_their_ranges() {
    // Below or past their ranges, the settings are taken at the nearest end.
    let at = |values: [f64; 5]| {
        let s = Shape::of(&[values[0], values[1], values[2], values[3], values[4], 0.0, 0.0]);
        (s.spacing, s.shells, s.thickness, s.windows, s.window)
    };
    assert_eq!(at([0.0, 0.0, 0.0, 0.0, 0.0]), (4, 1, 1, 0, 0.0));
    assert_eq!(at([-8.0, -3.0, -5.0, -2.0, f64::NAN]), (4, 1, 1, 0, 0.0));
    assert_eq!(at([4.0, 99.0, 99.0, 99.0, 99.0]), (4, 1, 2, 32, 4.0));
    assert_eq!(at([40.0, 99.0, 1.0, 12.0, 6.0]), (2, 20, 1, 12, 2.0));
    assert_eq!(at([40.0, 99.0, 3.0, 12.0, 6.0]), (4, 10, 3, 12, 4.0));
    assert_eq!(at([40.0, 5.0, 99.0, 12.0, 6.0]), (40, 1, 20, 12, 6.0));
    assert_eq!(at([40.0, 5.0, 1.0, 12.0, 6.5]), (8, 5, 1, 12, 6.5));
}

#[test]
fn it_is_neither_empty_nor_full_at_any_end_of_its_knobs() {
    let ends = [4.0, 5.0, 24.0].into_iter().flat_map(|radius| {
        [0.0, 3.0, 99.0].into_iter().flat_map(move |shells| {
            [1.0, 99.0].into_iter().flat_map(move |thickness| {
                [(0.0, 0.0), (99.0, 1.0), (99.0, 99.0)].map(|(windows, window)| [radius, shells, thickness, windows, window, 4.0, 0.0])
            })
        })
    });
    for values in ends {
        let s = Shape::of(&values);
        let whole = set_once(&cells(&geometry::feed::<Edited<Shape>>(&values)()));
        assert!(!whole.is_empty(), "{s:?}: empty");
        assert!((whole.len() as i32) < s.cube().1.pow(3), "{s:?}: full");
        let all = spheres(&s);
        assert!(whole.keys().all(|c| all.contains(c)), "{s:?}: a cell off its shells");
    }
}
