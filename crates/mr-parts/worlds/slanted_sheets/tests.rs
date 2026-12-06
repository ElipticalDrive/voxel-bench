use std::collections::HashMap;

use super::*;

/// The settings' defaults.
fn defaults() -> Vec<f64> {
    SETTINGS.iter().map(|s| s.1).collect()
}

/// The defaults with setting `name` at `value`.
fn with(name: &str, value: f64) -> Vec<f64> {
    let mut values = defaults();
    values[SETTINGS.iter().position(|s| s.0 == name).unwrap()] = value;
    values
}

/// The cells of world changes in their stored form.
fn cells(words: &[u32]) -> Vec<Change> {
    words.chunks(4).map(|c| Change { cell: [c[0] as i32, c[1] as i32, c[2] as i32], material: c[3] as u16 }).collect()
}

#[test]
fn its_cells_are_full_where_the_dot_product_says() {
    let values = defaults();
    let s = Shape::of(&values);
    let whole: HashMap<[i32; 3], u16> = cells(&changes(&values)()).iter().map(|c| (c.cell, c.material)).collect();
    let mut full = 0;
    for x in 0..s.extent {
        for y in 0..s.extent {
            for z in 0..s.extent {
                let d = x + 2 * y + 3 * z;
                let got = whole.get(&[x, y, z]).copied();
                assert_eq!(got.is_some(), d % 12 < 2, "{x} {y} {z}");
                if let Some(m) = got {
                    assert_eq!(i32::from(m), (d / 12) % 3 + 1, "{x} {y} {z}");
                    full += 1;
                }
            }
        }
    }
    assert!(full > 0 && whole.len() == full);
}

#[test]
fn no_run_along_an_axis_is_longer_than_a_few_cells_and_a_slit_runs_the_cube() {
    let values = defaults();
    let s = Shape::of(&values);
    let e = s.extent;
    for axis in 0..3 {
        let longest = (0..e * e)
            .map(|i| {
                let mut run = 0;
                let mut best = 0;
                for a in 0..e {
                    let mut c = [i / e, i % e, 0];
                    c.rotate_right(axis);
                    c[axis] = a;
                    run = if s.material(c) != 0 { run + 1 } else { 0 };
                    best = best.max(run);
                }
                best
            })
            .max()
            .unwrap();
        // A sheet is `thickness` dot steps thick, a step along `axis` is `normal[axis]` of them.
        assert!(longest <= (s.thickness + s.normal[axis] - 1) / s.normal[axis], "axis {axis}: {longest}");
    }
    // Along (2, -1, 0) (perpendicular to the normal) every cell of a line is alike: the empty
    // slit between two sheets runs the whole cube.
    for start in [[0, 6, 0], [0, 0, 5], [0, 9, 9]] {
        let kind = s.material(start) != 0;
        assert!((0..e / 2).all(|k| (s.material([start[0] + 2 * k, start[1] - k, start[2]]) != 0) == kind));
    }
    assert!((0..e).any(|z| s.material([0, 3, z]) == 0));
}

#[test]
fn its_changes_are_the_whole_then_a_few_cells_alike_by_seed() {
    let values = defaults();
    let mut a = changes(&values);
    let first = cells(&a());
    assert_eq!(first, Shape::of(&values).whole());
    let (lo, s) = Shape::of(&values).cube();
    assert!(first.iter().all(|c| c.cell.iter().all(|&a| (lo..lo + s).contains(&a))), "outside its cube");
    let later: Vec<Vec<Change>> = (0..6).map(|_| cells(&a())).collect();
    assert!(later.iter().all(|v| v.len() == 4 && v.iter().all(|c| c.cell.iter().all(|&a| (lo..lo + s).contains(&a)))));
    let mut b = changes(&values);
    assert_eq!(cells(&b()), first);
    assert_eq!((0..6).map(|_| cells(&b())).collect::<Vec<_>>(), later);
    let mut other = changes(&with("seed", 1.0));
    assert_eq!(cells(&other()), first, "the sheets are not random");
    assert_ne!((0..6).map(|_| cells(&other())).collect::<Vec<_>>(), later);
}

#[test]
fn it_is_shown_by_the_spine_as_the_reference_shows_it() {
    for graph in ["spine.graph", "spine-all-gpu.graph"] {
        let knobs = [("extent", 32.0), ("spacing", 8.0), ("thickness", 2.0)];
        match mr_testing::as_the_reference(graph, "slanted_sheets", &knobs, [64, 40], 3) {
            None => println!("{graph}: its devices cannot be opened here"),
            Some(r) => r.unwrap_or_else(|e| panic!("{graph}: {e}")),
        }
    }
}

#[test]
fn its_knobs_are_held_to_their_ranges() {
    let at = |v: [f64; 6]| {
        let s = Shape::of(&[v[0], v[1], v[2], v[3], v[4], v[5], 0.0, 0.0]);
        (s.extent, s.normal, s.spacing, s.thickness)
    };
    assert_eq!(at([0.0, -9.0, 0.0, 9.0, 0.0, 0.0]), (8, [-4, 0, 4], 2, 1));
    assert_eq!(at([-8.0, f64::NAN, 1.5, f64::NAN, 999.0, 999.0]), (8, [0, 1, 0], 64, 64));
    assert_eq!(at([64.0, 1.0, 2.0, 3.0, 12.0, 30.0]), (64, [1, 2, 3], 12, 12));
}

#[test]
fn it_is_full_at_thickness_spacing_and_never_empty_at_any_end() {
    for extent in [8.0, 17.0, 40.0] {
        for normal in [[1.0, 2.0, 3.0], [-4.0, 0.0, 4.0], [0.0, 0.0, 1.0], [0.0, 0.0, 0.0]] {
            for spacing in [2.0, 7.0, 64.0] {
                let count = |t: f64| {
                    let values = [extent, normal[0], normal[1], normal[2], spacing, t, 4.0, 0.0];
                    cells(&changes(&values)()).len() as i32
                };
                let e = Shape::of(&[extent, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]).extent;
                assert_eq!(count(spacing), e * e * e, "{extent} {normal:?} {spacing}");
                assert!(count(1.0) > 0 && count(1.0) <= count(spacing / 2.0), "{extent} {normal:?} {spacing}");
            }
        }
    }
}
