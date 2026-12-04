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
        match mr_testing::as_the_reference(graph, "dust", &[], [64, 40], 3) {
            None => println!("{graph}: its devices cannot be opened here"),
            Some(r) => r.unwrap_or_else(|e| panic!("{graph}: {e}")),
        }
    }
}

#[test]
fn no_grain_touches_another_and_their_share_is_the_density() {
    let s = Shape::of(&defaults());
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
