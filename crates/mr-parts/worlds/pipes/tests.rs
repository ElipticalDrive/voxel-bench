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
    words
        .chunks(4)
        .map(|c| Change { cell: [c[0] as i32, c[1] as i32, c[2] as i32], material: c[3] as u16 })
        .collect()
}

#[test]
fn walls_are_one_cell_thick_and_the_bore_is_empty_along_the_whole_tube() {
    let s = Shape::of(&defaults());
    // Across the tube along x whose axis is at y 3, z 3: wall, five empty, wall, then the gap.
    let across: Vec<bool> = (0..12).map(|y| s.solid([20, y, 3])).collect();
    let (w, e) = (true, false);
    assert_eq!(across, [w, e, e, e, e, e, w, e, e, e, e, e]);
    // Along it, the bore is empty at every x, and the wall above it solid, junctions apart.
    assert!((0..48).all(|x| !s.solid([x, 3, 3])));
    assert!((0..48).filter(|x| x % 12 == 0 || x % 12 >= 6).all(|x| s.solid([x, 0, 3])));
    // Where a crossing tube's bore meets it, the wall is open: the junction.
    assert!((1..=5).all(|x| !s.solid([x, 0, 3])));
    // The junction is open inside, and its walls are shut: the corner of three walls is solid.
    assert!(!s.solid([3, 3, 3]) && !s.solid([0, 3, 3]) && !s.solid([3, 0, 3]) && !s.solid([3, 3, 0]));
    assert!(s.solid([0, 0, 0]) && s.solid([6, 6, 6]));
    // Between the tubes it is empty.
    assert!(!s.solid([9, 9, 9]) && !s.solid([9, 3, 9]));
}

#[test]
fn it_is_the_walls_of_tubes_less_their_bores_by_brute_force() {
    for (pitch, bore) in [(12.0, 5.0), (4.0, 1.0), (9.0, 6.0)] {
        let mut values = with("pitch", pitch);
        values[2] = bore;
        let s = Shape::of(&values);
        let (p, b) = (s.pitch, s.bore);
        let tube = |u: i32, v: i32, f: &dyn Fn(i32) -> bool| f(u % p) && f(v % p);
        for c in [[0, 0, 0], [7, 3, 20], [13, 25, 1], [47, 46, 45], [5, 5, 5]].into_iter().chain((0..40).map(|i| [i, i * 7 % 48, i * 11 % 48])) {
            let wall = |u: i32| u < b + 2;
            let bore_of = |u: i32| (1..=b).contains(&u);
            let walls = tube(c[1], c[2], &wall) || tube(c[0], c[2], &wall) || tube(c[0], c[1], &wall);
            let bores = tube(c[1], c[2], &bore_of) || tube(c[0], c[2], &bore_of) || tube(c[0], c[1], &bore_of);
            assert_eq!(s.solid(c), walls && !bores, "{c:?} pitch {pitch} bore {bore}");
        }
        let counted = (0..48 * 48 * 48).filter(|i| s.solid([i % 48, i / 48 % 48, i / 2304])).count();
        assert_eq!(s.whole().len(), counted);
    }
}

#[test]
fn the_bore_knob_ends_leave_a_gap_between_tubes() {
    // The widest bore: pitch - 3, so walls at 0 and bore + 1 and one cell of gap.
    let widest = Shape::of(&with("bore", 99.0));
    assert_eq!(widest.bore, 9);
    assert!(!widest.solid([35, 11, 5]) && widest.solid([35, 10, 5]) && !widest.solid([35, 5, 5]));
    let thin = Shape::of(&with("bore", 0.0));
    assert_eq!(thin.bore, 1);
    assert!(thin.solid([30, 0, 1]) && !thin.solid([30, 1, 1]) && thin.solid([30, 2, 1]));
}

#[test]
fn its_changes_are_the_whole_then_a_few_cells_alike_by_seed() {
    let values = defaults();
    let mut a = changes(&values);
    let first = cells(&a());
    assert_eq!(first, Shape::of(&values).whole());
    let later: Vec<Vec<Change>> = (0..6).map(|_| cells(&a())).collect();
    assert!(later.iter().all(|v| v.len() == 4));
    let (lo, e) = Shape::of(&values).cube();
    assert!(later.iter().flatten().all(|c| c.cell.iter().all(|&a| (lo..lo + e).contains(&a))));
    let mut b = changes(&values);
    assert_eq!(cells(&b()), first);
    assert_eq!((0..6).map(|_| cells(&b())).collect::<Vec<_>>(), later);
    let mut other = changes(&with("seed", 1.0));
    other();
    let mut same = changes(&defaults());
    same();
    assert_ne!(cells(&other()), cells(&same()), "the edits are by the seed");
}

#[test]
fn it_is_shown_by_the_spine_as_the_reference_shows_it() {
    for graph in ["spine.graph", "spine-all-gpu.graph"] {
        let knobs = [("size", 24.0), ("pitch", 8.0), ("bore", 4.0)];
        match mr_testing::as_the_reference(graph, "pipes", &knobs, [64, 40], 3) {
            None => println!("{graph}: its devices cannot be opened here"),
            Some(r) => r.unwrap_or_else(|e| panic!("{graph}: {e}")),
        }
    }
}

#[test]
fn its_knobs_are_held_to_their_ranges() {
    let at = |v: [f64; 3]| {
        let s = Shape::of(&[v[0], v[1], v[2], 0.0, 0.0]);
        (s.size, s.pitch, s.bore)
    };
    assert_eq!(at([0.0, 0.0, -3.0]), (4, 4, 1));
    assert_eq!(at([9999.0, 999.0, 999.0]), (128, 64, 61));
    assert_eq!(at([f64::NAN; 3]), (4, 4, 1));
}
