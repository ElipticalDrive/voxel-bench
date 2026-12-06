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
fn its_columns_are_plateau_or_slot_by_the_rule() {
    // Regular: a slot of 3 at the start of every 12 along x, 16 deep under a plateau of 24.
    let s = Shape::of(&defaults());
    let whole: std::collections::HashSet<[i32; 3]> = s.whole().iter().map(|c| c.cell).collect();
    for x in 0..64 {
        for z in [0, 7, 63] {
            let h = if x % 12 < 3 { 8 } else { 24 };
            for y in 0..26 {
                assert_eq!(whole.contains(&[x, y, z]), y < h, "{x} {y} {z}");
            }
        }
    }
    // Along the slot every column is alike; across it the walls stand 3 cells apart.
    assert!((0..64).all(|z| s.column(1, z) == 8 && s.column(5, z) == 24));
}

#[test]
fn slots_off_is_one_flat_plateau_and_jitter_zero_is_regular() {
    for off in [with("width", 0.0), with("depth", 0.0)] {
        let s = Shape::of(&off);
        assert!((0..64).all(|x| (0..64).all(|z| s.column(x, z) == 24)));
        assert_eq!(s.whole().len(), 64 * 64 * 24);
    }
    let regular = Shape::of(&with("seed", 5.0));
    let other = Shape::of(&with("seed", 9.0));
    assert!((0..64).all(|x| regular.column(x, 0) == other.column(x, 0)), "no jitter: no seed");
    let s = Shape::of(&defaults());
    assert!((0..64).all(|x| (s.column(x, 0) == 8) == (x % 12 < 3)));
}

#[test]
fn the_cross_knob_cuts_the_other_axis_and_jitter_moves_the_slots() {
    let c = Shape::of(&with("cross", 10.0));
    assert_eq!((c.column(5, 1), c.column(5, 5), c.column(1, 5), c.column(1, 1)), (8, 24, 8, 8));
    let a = Shape::of(&[64.0, 24.0, 3.0, 16.0, 12.0, 0.0, 8.0, 1.0]);
    let b = Shape::of(&[64.0, 24.0, 3.0, 16.0, 12.0, 0.0, 8.0, 2.0]);
    let row = |s: &Shape| (0..64).map(|x| s.column(x, 0)).collect::<Vec<_>>();
    assert_ne!(row(&a), row(&b), "jitter is by the seed");
    assert_eq!(row(&a), row(&a));
    // Every slot keeps its width and lies within the jitter of its regular place.
    for s in [&a, &b] {
        let r = row(s);
        for k in 0..5 {
            let slot = (k * 12..k * 12 + 11).filter(|&x| r[x as usize] == 8).count();
            assert!((2..=6).contains(&slot), "slot {k}: {slot}");
        }
        assert!(r.iter().all(|&h| h == 8 || h == 24));
    }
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
        let knobs = [("size", 24.0), ("height", 10.0), ("width", 2.0), ("depth", 6.0), ("pitch", 6.0), ("cross", 8.0), ("jitter", 2.0)];
        match mr_testing::as_the_reference(graph, "canyons", &knobs, [64, 40], 3) {
            None => println!("{graph}: its devices cannot be opened here"),
            Some(r) => r.unwrap_or_else(|e| panic!("{graph}: {e}")),
        }
    }
}

#[test]
fn its_knobs_are_held_to_their_ranges() {
    let at = |v: [f64; 7]| {
        let s = Shape::of(&[v[0], v[1], v[2], v[3], v[4], v[5], v[6], 0.0, 0.0]);
        (s.size, s.height, s.width, s.depth, s.pitch, s.cross, s.jitter)
    };
    assert_eq!(at([0.0, 0.0, -3.0, -1.0, 0.0, -2.0, -1.0]), (1, 2, 0, 0, 2, 0, 0));
    assert_eq!(at([9999.0, 999.0, 999.0, 999.0, 999.0, 999.0, 999.0]), (512, 256, 256, 255, 256, 256, 255));
    assert_eq!(at([f64::NAN; 7]), (1, 2, 0, 0, 2, 0, 0));
    // A slot is never wider than the narrower pitch, and its jitter stays under it.
    assert_eq!(at([64.0, 24.0, 20.0, 5.0, 12.0, 6.0, 20.0]), (64, 24, 6, 5, 12, 6, 5));
}
