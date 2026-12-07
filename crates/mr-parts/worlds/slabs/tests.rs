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
    let mut values = defaults();
    let edits = SETTINGS.iter().position(|s| s.0 == "edits").unwrap();
    values[edits] = 4.0;
    let mut a = world_changes::feed::<Edited<Shape>>(&values);
    let first = cells(&a());
    assert_eq!(first, Shape::of(&values).whole(values[values.len() - 1] as u32));
    assert!(!first.is_empty() && first.iter().all(|c| c.material != 0));
    let (lo, s) = Shape::of(&values).cube();
    assert!(first.iter().all(|c| c.cell.iter().all(|&a| (lo..lo + s).contains(&a))), "outside its cube");
    let later: Vec<Vec<Change>> = (0..6).map(|_| cells(&a())).collect();
    assert!(later.iter().all(|v| v.len() == 4 && v.iter().all(|c| c.cell.iter().all(|&a| (lo..lo + s).contains(&a)))));
    let mut b = world_changes::feed::<Edited<Shape>>(&values);
    assert_eq!(cells(&b()), first);
    assert_eq!((0..6).map(|_| cells(&b())).collect::<Vec<_>>(), later);
    let mut seeded = values.clone();
    *seeded.last_mut().unwrap() = 1.0;
    let mut other = world_changes::feed::<Edited<Shape>>(&seeded);
    other();
    assert_ne!((0..6).map(|_| cells(&other())).collect::<Vec<_>>(), later);
}

#[test]
fn each_layer_is_whole_or_empty_and_plates_are_gap_apart() {
    let s = Shape::of(&defaults());
    let cells = set(&s.whole(0));
    let full: Vec<i32> = (0..s.size).filter(|&y| cells.contains_key(&[0, y, 0])).collect();
    for y in 0..s.size {
        let n = (0..s.size).flat_map(|x| (0..s.size).map(move |z| [x, y, z])).filter(|c| cells.contains_key(c)).count();
        assert_eq!(n, if full.contains(&y) { (s.size * s.size) as usize } else { 0 }, "layer {y}");
    }
    assert_eq!(full[..4], [0, 1, 10, 11]);
    assert_eq!(cells.len(), full.len() * (s.size * s.size) as usize);
}
