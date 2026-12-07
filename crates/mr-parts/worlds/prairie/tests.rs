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
fn the_columns_are_the_rule_by_brute_force() {
    let mut values = with("rarity", 7.0);
    values[4] = 5.0;
    let s = Shape::of(&values);
    for (x, z) in (0..96).flat_map(|x| (0..96).map(move |z| (x, z))) {
        let post = hash3(0, x, z, 0).is_multiple_of(7);
        let up = hash3(0, x, z, 1).is_multiple_of(5);
        assert_eq!(s.column(x, z), if post { 26 } else { 6 + up as i32 }, "({x}, {z})");
    }
    // Every column's cells are full from the ground to its height and no more.
    let whole = s.whole();
    let total: i32 = (0..96).flat_map(|x| (0..96).map(move |z| (x, z))).map(|(x, z)| s.column(x, z)).sum();
    assert_eq!(whole.len() as i32, total);
    assert!(whole.iter().all(|c| c.cell[1] < s.column(c.cell[0], c.cell[2])));
}

#[test]
fn with_no_posts_and_no_ripple_it_is_one_flat_floor() {
    let s = Shape::of(&with("rarity", 65536.0));
    assert!((0..96).all(|x| (0..96).all(|z| s.column(x, z) == 6)));
    assert_eq!(s.whole().len(), 96 * 96 * 6);
    // A larger rarity than the end is held to it: still none.
    assert_eq!(Shape::of(&with("rarity", 1e9)).rarity, 65536);
}

#[test]
fn posts_are_rare_and_stand_above_a_rippled_floor() {
    let s = Shape::of(&defaults());
    let posts = (0..96).flat_map(|x| (0..96).map(move |z| (x, z))).filter(|&(x, z)| s.post(x, z)).count();
    assert!((1..=60).contains(&posts), "{posts} posts in 9216 columns at one in 512");
    let mut rippled = defaults();
    rippled[4] = 2.0;
    let r = Shape::of(&rippled);
    let all: Vec<i32> = (0..96).flat_map(|x| (0..96).map(move |z| (x, z))).map(|(x, z)| r.column(x, z)).collect();
    // The height range of the floor stays 1; posts alone rise above it.
    assert!(all.iter().all(|&h| h == 6 || h == 7 || h == 26));
    assert!(all.contains(&6) && all.contains(&7));
    // Ripple 1 is held to 2 (not every column lifted), 0 is off.
    assert_eq!(Shape::of(&with("ripple", 1.0)).ripple, 2);
    assert_eq!(Shape::of(&with("ripple", 0.0)).ripple, 0);
    // Rarity 1: every column a post.
    let all_posts = Shape::of(&with("rarity", 1.0));
    assert!((0..20).all(|x| all_posts.column(x, 3) == 26));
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
        let knobs = [("size", 32.0), ("rarity", 40.0), ("ripple", 3.0)];
        match mr_testing::as_the_reference(graph, "prairie", &knobs, [64, 40], 3) {
            None => println!("{graph}: its devices cannot be opened here"),
            Some(r) => r.unwrap_or_else(|e| panic!("{graph}: {e}")),
        }
    }
}

#[test]
fn its_knobs_are_held_to_their_ranges() {
    let at = |v: [f64; 5]| {
        let s = Shape::of(&[v[0], v[1], v[2], v[3], v[4], 0.0, 0.0]);
        (s.size, s.floor, s.tall, s.rarity, s.ripple)
    };
    assert_eq!(at([0.0, 0.0, 0.0, 0.0, -3.0]), (1, 1, 2, 1, 0));
    assert_eq!(at([9999.0, 999.0, 999.0, 1e9, 999.0]), (512, 128, 128, 65536, 64));
    assert_eq!(at([f64::NAN; 5]), (1, 1, 2, 1, 0));
}
