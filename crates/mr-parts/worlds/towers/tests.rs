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
        match mr_testing::as_the_reference(graph, "towers", &[], [64, 40], 3) {
            None => println!("{graph}: its devices cannot be opened here"),
            Some(r) => r.unwrap_or_else(|e| panic!("{graph}: {e}")),
        }
    }
}

#[test]
fn towers_stand_on_the_floor_one_cell_across_with_no_overhang() {
    let s = Shape::of(&defaults());
    let cells = set(&s.whole(0));
    assert!((0..s.size).all(|x| (0..s.size).all(|z| cells.contains_key(&[x, 0, z]))), "the floor is whole");
    let mut towers = 0;
    for (c, _) in cells.iter().filter(|c| c.0[1] > 0) {
        assert!(cells.contains_key(&[c[0], c[1] - 1, c[2]]), "{c:?} hangs over nothing");
        for n in [[c[0] + 1, c[1], c[2]], [c[0] - 1, c[1], c[2]], [c[0], c[1], c[2] + 1], [c[0], c[1], c[2] - 1]] {
            assert!(!cells.contains_key(&n), "{c:?} is more than one cell across");
        }
        towers += (c[1] == 1) as i32;
    }
    assert_eq!(towers, (s.size / s.spacing).pow(2));
    let heights: Vec<i32> = (0..s.size).flat_map(|x| (0..s.size).filter_map(move |z| s.tower(x, z, 0))).collect();
    assert!(heights.iter().all(|h| (s.height / 2..=s.height).contains(h)));
    assert!(heights.iter().any(|&h| h != heights[0]), "the heights vary");
}
