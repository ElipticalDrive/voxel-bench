use super::*;

/// The settings' defaults.
fn defaults() -> Vec<f64> {
    SETTINGS.iter().map(|s| s.1).collect()
}

/// The cells of world changes in their stored form.
fn cells(words: &[u32]) -> Vec<Change> {
    words.chunks(4).map(|c| Change { cell: [c[0] as i32, c[1] as i32, c[2] as i32], material: c[3] as u16 }).collect()
}

/// The cells set in `whole`, each once (a later change of a cell is the one kept).
fn set(whole: &[Change]) -> std::collections::HashMap<[i32; 3], u16> {
    whole.iter().map(|c| (c.cell, c.material)).filter(|c| c.1 != 0).collect()
}

#[test]
fn its_changes_are_the_whole_then_a_few_cells_alike_by_seed() {
    let values = defaults();
    let mut a = changes(&values);
    let first = cells(&a());
    assert_eq!(first, Shape::of(&values).whole(values[values.len() - 1] as u32));
    assert!(!first.is_empty() && first.iter().all(|c| c.material != 0));
    let (lo, s) = Shape::of(&values).cube();
    assert!(first.iter().all(|c| c.cell.iter().all(|&a| (lo..lo + s).contains(&a))), "outside its cube");
    let later: Vec<Vec<Change>> = (0..6).map(|_| cells(&a())).collect();
    assert!(later.iter().all(|v| v.len() == 4 && v.iter().all(|c| c.cell.iter().all(|&a| (lo..lo + s).contains(&a)))));
    let mut b = changes(&values);
    assert_eq!(cells(&b()), first);
    assert_eq!((0..6).map(|_| cells(&b())).collect::<Vec<_>>(), later);
    let mut seeded = values.clone();
    *seeded.last_mut().unwrap() = 1.0;
    let mut other = changes(&seeded);
    other();
    assert_ne!((0..6).map(|_| cells(&other())).collect::<Vec<_>>(), later);
}

#[test]
fn it_is_shown_by_the_spine_as_the_reference_shows_it() {
    for graph in ["spine.graph", "spine-all-gpu.graph"] {
        match mr_testing::as_the_reference(graph, "lattice", &[("size", 24.0)], [64, 40], 3) {
            None => println!("{graph}: its devices cannot be opened here"),
            Some(r) => r.unwrap_or_else(|e| panic!("{graph}: {e}")),
        }
    }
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
    let s = Shape::of(&defaults());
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
        let whole = set(&cells(&changes(&values)()));
        assert!(!whole.is_empty(), "{s:?}: empty");
        assert!((whole.len() as i32) < s.size * s.size * s.size, "{s:?}: full");
    }
}
