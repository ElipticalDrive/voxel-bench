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

/// The formula's function at cell `c`'s centre, in floating point.
fn formula(s: &Shape, c: [i32; 3]) -> f64 {
    let [x, y, z] = c.map(|c| std::f64::consts::TAU * (f64::from(c) + 0.5) / f64::from(s.period));
    x.sin() * y.cos() + y.sin() * z.cos() + z.sin() * x.cos()
}

#[test]
fn its_sine_is_within_its_bound_of_the_sine() {
    for p in -5000..5000 {
        let exact = (std::f64::consts::TAU * p as f64 / TURN as f64).sin();
        assert!((sin(p) as f64 / ONE as f64 - exact).abs() < 0.0017, "sin {p}");
        let exact = (std::f64::consts::TAU * p as f64 / TURN as f64).cos();
        assert!((cos(p) as f64 / ONE as f64 - exact).abs() < 0.0017, "cos {p}");
    }
}

#[test]
fn its_function_is_the_formula_within_the_bound() {
    for period in [4.0, 7.0, 16.0, 33.0] {
        let s = Shape::of(&with("period", period));
        let mut worst: f64 = 0.0;
        for x in (0..s.extent).step_by(3) {
            for y in (0..s.extent).step_by(5) {
                for z in 0..s.extent {
                    let d = (s.value([x, y, z]) as f64 / (ONE * ONE) as f64 - formula(&s, [x, y, z])).abs();
                    worst = worst.max(d);
                }
            }
        }
        assert!(worst < BOUND, "period {period}: {worst}");
    }
}

#[test]
fn its_cells_are_full_where_the_formula_says_but_at_the_bound() {
    let values = defaults();
    let s = Shape::of(&values);
    let t = values[2];
    let whole: HashMap<[i32; 3], u16> = cells(&changes(&values)()).iter().map(|c| (c.cell, c.material)).collect();
    for x in 0..s.extent {
        for y in 0..s.extent {
            for z in 0..s.extent {
                let f = formula(&s, [x, y, z]);
                let got = whole.get(&[x, y, z]).copied();
                if (f.abs() - t).abs() > BOUND {
                    assert_eq!(got.is_some(), f.abs() < t, "{x} {y} {z}: {f}");
                }
                if let Some(m) = got {
                    assert_eq!(m, if f < 0.0 { INSIDE } else { OUTSIDE }, "{x} {y} {z}: {f}");
                }
            }
        }
    }
    assert!(!whole.is_empty());
}

#[test]
fn it_has_no_large_empty_or_full_box_by_default() {
    let values = defaults();
    let s = Shape::of(&values);
    let e = s.extent;
    let full: Vec<bool> = (0..e * e * e).map(|i| s.material([i / (e * e), i / e % e, i % e]) != 0).collect();
    let at = |x: i32, y: i32, z: i32| full[((x * e + y) * e + z) as usize];
    // Every box of `k` cells a side holds both a full and an empty cell.
    let k = s.period / 2;
    for x in 0..=e - k {
        for y in 0..=e - k {
            for z in 0..=e - k {
                let n = (0..k * k * k).filter(|i| at(x + i / (k * k), y + i / k % k, z + i % k)).count() as i32;
                assert!(n > 0 && n < k * k * k, "box of {k} at {x} {y} {z}: {n}");
            }
        }
    }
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
    assert_eq!(cells(&other()), first, "the gyroid is not random");
    assert_ne!((0..6).map(|_| cells(&other())).collect::<Vec<_>>(), later);
}

#[test]
fn it_is_shown_by_the_spine_as_the_reference_shows_it() {
    for graph in ["spine.graph", "spine-all-gpu.graph"] {
        let knobs = [("extent", 32.0), ("period", 12.0), ("thickness", 0.4)];
        match mr_testing::as_the_reference(graph, "gyroid", &knobs, [64, 40], 3) {
            None => println!("{graph}: its devices cannot be opened here"),
            Some(r) => r.unwrap_or_else(|e| panic!("{graph}: {e}")),
        }
    }
}

#[test]
fn its_knobs_are_held_to_their_ranges() {
    let at = |v: [f64; 3]| {
        let s = Shape::of(&[v[0], v[1], v[2], 0.0, 0.0]);
        (s.extent, s.period, s.thickness)
    };
    let full = ONE * ONE;
    assert_eq!(at([0.0, 0.0, -1.0]), (8, 4, 0));
    assert_eq!(at([-8.0, f64::NAN, f64::NAN]), (8, 4, 0));
    assert_eq!(at([16.0, 999.0, 9.0]), (16, 64, 2 * full));
    assert_eq!(at([64.0, 16.0, 0.5]), (64, 16, full / 2));
}

#[test]
fn it_is_empty_at_thickness_0_full_at_2_and_between_in_between() {
    for extent in [8.0, 17.0, 40.0] {
        for period in [4.0, 9.0, 999.0] {
            let count = |t: f64| {
                let values = [extent, period, t, 4.0, 0.0];
                cells(&changes(&values)()).len() as i32
            };
            let e = Shape::of(&[extent, period, 0.0, 0.0, 0.0]).extent;
            assert_eq!(count(0.0), 0);
            assert_eq!(count(2.0), e * e * e);
            assert!(count(0.1) <= count(0.5) && count(0.5) <= count(1.0), "{extent} {period}");
            assert!(count(1.0) > 0 && count(1.0) < e * e * e, "{extent} {period}");
        }
    }
}
