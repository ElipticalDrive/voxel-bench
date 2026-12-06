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
fn its_columns_rise_by_the_rule_and_wrap() {
    let values = [32.0, 4.0, 8.0, 5.0, 0.0, 0.0];
    let s = Shape::of(&values);
    let whole: std::collections::HashSet<[i32; 3]> = s.whole().iter().map(|c| c.cell).collect();
    for x in 0..32 {
        for z in 0..32 {
            let h = 1 + (x / 4 + z / 8) % 5;
            for y in 0..8 {
                assert_eq!(whole.contains(&[x, y, z]), y < h, "{x} {y} {z}");
            }
        }
    }
    assert!(whole.iter().all(|c| (0..32).contains(&c[0]) && (0..32).contains(&c[2]) && c[1] >= 0));
}

#[test]
fn slant_zero_is_a_staircase_along_x_alone_and_one_surface_a_column() {
    let s = Shape::of(&defaults());
    // Along z every column is the same height; along x it steps one cell every 4, wrapping at 16.
    assert!((0..64).all(|x| (0..64).all(|z| s.height(x, z) == s.height(x, 0))));
    assert_eq!((0..64).map(|x| s.height(x, 0)).max(), Some(16));
    assert_eq!(s.height(3, 0), 1);
    assert_eq!(s.height(4, 0), 2);
    assert_eq!(s.height(64 - 1, 0), 16);
    // One surface a column: cells below the height all set, none above.
    let cells: Vec<Change> = s.whole();
    let column = |x: i32, z: i32| {
        let mut ys: Vec<i32> = cells.iter().filter(|c| c.cell[0] == x && c.cell[2] == z).map(|c| c.cell[1]).collect();
        ys.sort();
        ys
    };
    assert!((0..64).all(|x| column(x, 5) == (0..s.height(x, 5)).collect::<Vec<_>>()));
    // The slant makes the other axis step too.
    let t = Shape::of(&with("slant", 4.0));
    assert_ne!(t.height(0, 0), t.height(0, 4));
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
        let knobs = [("size", 24.0), ("run", 3.0), ("slant", 5.0), ("rise", 6.0)];
        match mr_testing::as_the_reference(graph, "stairs", &knobs, [64, 40], 3) {
            None => println!("{graph}: its devices cannot be opened here"),
            Some(r) => r.unwrap_or_else(|e| panic!("{graph}: {e}")),
        }
    }
}

#[test]
fn its_knobs_are_held_to_their_ranges() {
    let at = |v: [f64; 4]| {
        let s = Shape::of(&[v[0], v[1], v[2], v[3], 0.0, 0.0]);
        (s.size, s.run, s.slant, s.rise)
    };
    assert_eq!(at([0.0, 0.0, -3.0, 0.0]), (1, 1, 0, 1));
    assert_eq!(at([9999.0, 999.0, 999.0, 9999.0]), (512, 64, 64, 256));
    assert_eq!(at([f64::NAN, f64::NAN, f64::NAN, f64::NAN]), (1, 1, 0, 1));
}
