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
        match mr_testing::as_the_reference(graph, "far_field", &[], [64, 40], 3) {
            None => println!("{graph}: its devices cannot be opened here"),
            Some(r) => r.unwrap_or_else(|e| panic!("{graph}: {e}")),
        }
    }
}

#[test]
fn its_balls_are_solid_far_apart_and_moved_by_the_seed() {
    let s = Shape::of(&defaults());
    let balls = s.balls(0);
    assert_eq!(balls.len(), s.count as usize);
    let whole = set(&s.whole(0));
    // Each ball whole: its box's cells are in it exactly where they are within its diameter.
    let per = (0..s.size.pow(3)).filter(|i| s.holds([i % s.size, i / s.size % s.size, i / s.size.pow(2)])).count();
    assert_eq!(whole.len(), per * balls.len());
    assert!(s.holds([s.size / 2; 3]) && !s.holds([0; 3]) || s.size <= 2);
    // No two balls' boxes come nearer than one cell on some axis; most are much farther.
    for (i, a) in balls.iter().enumerate() {
        assert!(a.0.iter().all(|&c| (0..s.extent - s.size).contains(&c)), "{a:?} outside");
        for b in &balls[i + 1..] {
            let gap = (0..3).map(|k| (a.0[k] - b.0[k]).abs() - s.size).max().unwrap();
            assert!(gap >= 1, "{a:?} and {b:?} touch");
        }
    }
    assert_ne!(s.balls(1), balls);
    // The filled share of the cube is small: rays mostly cross empty space.
    assert!((whole.len() as f64) < 1e-2 * f64::from(s.extent.pow(3)));
}

#[test]
fn its_knobs_are_held_to_their_ranges() {
    // Below or past their ranges, the settings are taken at the nearest end.
    let at = |extent: f64, count: f64, size: f64| {
        let s = Shape::of(&[extent, count, size, 0.0, 0.0]);
        (s.extent, s.count, s.size)
    };
    assert_eq!(at(0.0, 0.0, 0.0), (8, 1, 1));
    assert_eq!(at(-8.0, -3.0, -1.0), (8, 1, 1));
    assert_eq!(at(8.0, 999.0, 9.0), (8, 64, 1));
    assert_eq!(at(64.0, 9.0, 99.0), (64, 9, 20));
    assert_eq!(at(64.0, 8.0, 5.0), (64, 8, 5));
}

#[test]
fn it_is_neither_empty_nor_full_at_any_end_of_its_knobs() {
    let ends = [(8.0, 1.0, 1.0), (8.0, 1.0, 99.0), (8.0, 64.0, 99.0), (9.0, 2.0, 99.0), (40.0, 27.0, 1.0), (40.0, 64.0, 99.0)];
    for (extent, count, size) in ends {
        let values = [extent, count, size, 4.0, 0.0];
        let s = Shape::of(&values);
        let whole = set(&cells(&changes(&values)()));
        assert!(!whole.is_empty(), "{s:?}: empty");
        assert!((whole.len() as i32) < s.extent.pow(3), "{s:?}: full");
        assert!(whole.keys().all(|c| c.iter().all(|&a| (0..s.extent).contains(&a))), "{s:?}: outside");
    }
}
