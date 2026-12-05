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
        match mr_testing::as_the_reference(graph, "terraces", &[], [64, 40], 3) {
            None => println!("{graph}: its devices cannot be opened here"),
            Some(r) => r.unwrap_or_else(|e| panic!("{graph}: {e}")),
        }
    }
}

/// The height of each column of `whole` (cells from the floor up, the floor 0), checking that
/// each column is solid from the floor to its top and empty above.
fn columns(s: &Shape, whole: &std::collections::HashMap<[i32; 3], u16>) -> Vec<i32> {
    let mut out = vec![];
    for x in 0..s.extent {
        for z in 0..s.extent {
            let top = (0..s.extent).rev().find(|&y| whole.contains_key(&[x, y, z])).expect("a column without ground");
            assert!((0..=top).all(|y| whole.contains_key(&[x, y, z])), "a hole under ({x}, {z})");
            out.push(top);
        }
    }
    out
}

#[test]
fn every_column_is_solid_from_the_ground_to_its_height_and_empty_above() {
    for seed in 0..4 {
        let s = Shape::of(&defaults());
        let whole = set(&s.whole(seed));
        let heights = columns(&s, &whole);
        let expected: Vec<i32> = (0..s.extent).flat_map(|x| (0..s.extent).map(move |z| s.height(x, z, seed).0)).collect();
        assert_eq!(heights, expected);
        assert_eq!(whole.len() as i32, heights.iter().map(|h| h + 1).sum::<i32>());
        assert!(heights.iter().all(|h| (0..=s.relief).contains(h)));
        // The hills reach over most of the relief.
        let (lo, hi) = (*heights.iter().min().unwrap(), *heights.iter().max().unwrap());
        assert!(hi - lo >= s.relief / 2, "seed {seed}: heights {lo} to {hi}");
    }
}

#[test]
fn the_flat_share_is_level_ground() {
    // The share of columns on level ground follows `flat`: none at 0, all at 1, between else.
    let level = |flat: f64| {
        let s = Shape::of(&[32.0, 16.0, flat, 4.0, 0.0, 0.0]);
        let n = (0..s.extent).flat_map(|x| (0..s.extent).map(move |z| s.height(x, z, 0))).filter(|h| h.1).count();
        (n as f64 / f64::from(s.extent * s.extent), s)
    };
    assert_eq!(level(0.0).0, 0.0);
    assert_eq!(level(1.0).0, 1.0);
    let half = level(0.5).0;
    assert!((0.2..0.8).contains(&half), "{half}");
    // At 1 every column stands on a terrace: heights are multiples of the step.
    let (_, s) = level(1.0);
    assert!((0..s.extent).all(|x| (0..s.extent).all(|z| s.height(x, z, 0).0 % s.step == 0)));
}

#[test]
fn its_knobs_are_held_to_their_ranges() {
    // Below or past their ranges, the settings are taken at the nearest end.
    let at = |extent: f64, relief: f64, flat: f64, step: f64| {
        let s = Shape::of(&[extent, relief, flat, step, 0.0, 0.0]);
        (s.extent, s.relief, s.flat, s.step)
    };
    assert_eq!(at(0.0, 0.0, -1.0, 0.0), (8, 1, 0.0, 1));
    assert_eq!(at(-8.0, -3.0, f64::NAN, -1.0), (8, 1, 0.0, 1));
    assert_eq!(at(8.0, 99.0, 9.0, 99.0), (8, 7, 1.0, 7));
    assert_eq!(at(64.0, 20.0, 0.25, 99.0), (64, 20, 0.25, 20));
    assert_eq!(at(64.0, 20.0, 0.75, 5.0), (64, 20, 0.75, 5));
}

#[test]
fn it_is_neither_empty_nor_full_at_any_end_of_its_knobs() {
    let ends = [8.0, 9.0, 40.0].into_iter().flat_map(|extent| {
        [(1.0, 0.0, 1.0), (1.0, 1.0, 99.0), (99.0, 0.0, 1.0), (99.0, 1.0, 1.0), (99.0, 0.5, 99.0)]
            .map(|(relief, flat, step)| [extent, relief, flat, step, 4.0, 0.0])
    });
    for values in ends {
        let s = Shape::of(&values);
        let whole = set(&cells(&changes(&values)()));
        assert!(!whole.is_empty(), "{s:?}: empty");
        assert!((whole.len() as i32) < s.extent.pow(3), "{s:?}: full");
        assert!(whole.keys().all(|c| c.iter().all(|&a| (0..s.extent).contains(&a))), "{s:?}: outside");
        columns(&s, &whole);
    }
}
