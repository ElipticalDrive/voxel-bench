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

/// How many distinct materials the first value of the settings `values` holds.
fn distinct(values: &[f64]) -> usize {
    let first = cells(&changes(values)());
    first.iter().map(|c| c.material).collect::<std::collections::BTreeSet<_>>().len()
}

#[test]
fn its_cells_are_a_box_with_materials_by_the_rule() {
    let values = with("patch", 3.0);
    let s = Shape::of(&values);
    let whole = s.whole();
    assert_eq!(whole.len(), 32 * 32 * 32);
    for c in &whole {
        let [x, y, z] = c.cell;
        let want = 1 + hash3(0, x / 3, y / 3, z / 3) % 8;
        assert_eq!(c.material as u32, want, "{x} {y} {z}");
    }
    assert_eq!(s.material([-1, 0, 0]), 0);
    assert_eq!(s.material([0, 32, 0]), 0);
}

#[test]
fn the_materials_met_follow_the_knobs_at_their_ends() {
    // Every cell by itself, 8 kinds: all 8 are met; one kind: one.
    assert_eq!(distinct(&with("patch", 1.0)), 8);
    assert_eq!(distinct(&with("materials", 1.0)), 1);
    // A patch as wide as the block: one material, however many kinds.
    let mut v = with("patch", 32.0);
    assert_eq!(distinct(&v), 1);
    v[1] = 1000.0;
    assert_eq!(distinct(&v), 1);
    // Many kinds, every cell by itself: far more than a few.
    assert!(distinct(&with("materials", 65535.0)) > 5000);
    // Fewer patches, fewer materials met than cells a patch apart.
    assert!(distinct(&with("patch", 16.0)) <= 8);
}

#[test]
fn its_colours_are_one_for_each_kind() {
    let list = |v: &[f64]| colours(v)();
    assert_eq!(list(&with("materials", 5.0)).len(), 5 * <Material as mr_core::Element>::WORDS);
    assert_ne!(list(&defaults()), list(&with("seed", 1.0)));
}

#[test]
fn its_changes_are_the_whole_then_a_few_cells_alike_by_seed() {
    let values = defaults();
    let mut a = changes(&values);
    let first = cells(&a());
    assert_eq!(first, Shape::of(&values).whole());
    assert!(first.iter().all(|c| c.cell.iter().all(|&a| (0..32).contains(&a))));
    let later: Vec<Vec<Change>> = (0..6).map(|_| cells(&a())).collect();
    assert!(later.iter().all(|v| v.len() == 4));
    let mut b = changes(&values);
    assert_eq!(cells(&b()), first);
    assert_eq!((0..6).map(|_| cells(&b())).collect::<Vec<_>>(), later);
    let mut other = changes(&with("seed", 1.0));
    assert_ne!(cells(&other()), first, "the materials are by the seed");
}

#[test]
fn it_is_shown_by_the_spine_as_the_reference_shows_it() {
    for graph in ["spine.graph", "spine-all-gpu.graph"] {
        let knobs = [("size", 16.0), ("materials", 6.0), ("patch", 2.0)];
        match mr_testing::as_the_reference(graph, "noise_palette", &knobs, [64, 40], 3) {
            None => println!("{graph}: its devices cannot be opened here"),
            Some(r) => r.unwrap_or_else(|e| panic!("{graph}: {e}")),
        }
    }
}

#[test]
fn its_knobs_are_held_to_their_ranges() {
    let at = |v: [f64; 3]| {
        let s = Shape::of(&[v[0], v[1], v[2], 0.0, 0.0]);
        (s.size, s.materials, s.patch)
    };
    assert_eq!(at([0.0, 0.0, 0.0]), (1, 1, 1));
    assert_eq!(at([999.0, 99999.0, 999.0]), (256, 65535, 256));
    assert_eq!(at([f64::NAN, f64::NAN, 2.5]), (1, 1, 2));
}
