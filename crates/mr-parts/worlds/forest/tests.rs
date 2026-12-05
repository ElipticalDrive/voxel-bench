use std::collections::HashMap;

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
    words.chunks(4).map(|c| Change { cell: [c[0] as i32, c[1] as i32, c[2] as i32], material: c[3] as u16 }).collect()
}

/// The cells set in `whole`, each once, checking no cell is set twice.
fn set(whole: &[Change]) -> HashMap<[i32; 3], u16> {
    let out: HashMap<[i32; 3], u16> = whole.iter().map(|c| (c.cell, c.material)).filter(|c| c.1 != 0).collect();
    assert_eq!(out.len(), whole.len(), "a cell set twice or emptied");
    out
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
    let mut other = changes(&with("seed", 1.0));
    assert_ne!(cells(&other()), first);
    assert_ne!((0..6).map(|_| cells(&other())).collect::<Vec<_>>(), later);
}

#[test]
fn it_is_shown_by_the_spine_as_the_reference_shows_it() {
    for graph in ["spine.graph", "spine-all-gpu.graph"] {
        let knobs = [("extent", 24.0), ("trees", 4.0), ("high", 12.0), ("canopy", 2.0)];
        match mr_testing::as_the_reference(graph, "forest", &knobs, [64, 40], 3) {
            None => println!("{graph}: its devices cannot be opened here"),
            Some(r) => r.unwrap_or_else(|e| panic!("{graph}: {e}")),
        }
    }
}

/// Checks the forest `whole` of shape `s` under `seed`: the ground solid from y 0 to its height
/// in every column, grass on top; every tree's trunk solid bark from the ground's top to its own
/// top, `low` to `high` tall unless cut at the cube's top, with grass under it and no bark beside
/// it along x or z; no bark but the trunks'; every other cell a leaf inside some tree's canopy
/// above the ground. Gives the canopies' free cells (inside a canopy, above the ground, not
/// bark) and how many of them are leaves.
fn trunks_and_canopies(s: &Shape, seed: u32, whole: &HashMap<[i32; 3], u16>) -> (usize, usize) {
    let e = s.extent;
    assert!(whole.keys().all(|c| c.iter().all(|&a| (0..e).contains(&a))), "{s:?}: outside");
    for (x, z) in (0..e).flat_map(|x| (0..e).map(move |z| (x, z))) {
        let g = s.ground(x, z, seed);
        assert!((1..=1 + e / 8).contains(&g), "{s:?}: ground {g} at ({x}, {z})");
        assert!((0..g - 1).all(|y| whole.get(&[x, y, z]) == Some(&SOIL)), "{s:?}: ({x}, {z}) not soil");
        assert_eq!(whole.get(&[x, g - 1, z]), Some(&GRASS), "{s:?}: ({x}, {z}) no grass");
    }
    let trees = s.trees(seed);
    assert!(!trees.is_empty(), "{s:?}: no tree");
    let mut bark = 0;
    for t in &trees {
        assert_eq!(t.ground, s.ground(t.x, t.z, seed));
        assert_eq!(whole.get(&[t.x, t.ground - 1, t.z]), Some(&GRASS), "{s:?}: {t:?} on no ground");
        let tall = t.top - t.ground + 1;
        assert!((s.low..=s.high).contains(&tall) || (t.top == e - 1 && tall < s.low), "{s:?}: {t:?} {tall} tall");
        for y in t.ground..=t.top {
            assert_eq!(whole.get(&[t.x, y, t.z]), Some(&BARK), "{s:?}: {t:?} not solid at {y}");
            for [dx, dz] in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
                assert_ne!(whole.get(&[t.x + dx, y, t.z + dz]), Some(&BARK), "{s:?}: {t:?} thicker at {y}");
            }
        }
        bark += tall as usize;
    }
    assert_eq!(whole.values().filter(|&&m| m == BARK).count(), bark, "{s:?}: bark off the trunks");
    let free: HashSet<[i32; 3]> = trees
        .iter()
        .flat_map(|t| s.canopy_of(t))
        .filter(|c| c[1] >= s.ground(c[0], c[2], seed) && whole.get(c) != Some(&BARK))
        .collect();
    let leaves: Vec<_> = whole.iter().filter(|c| LEAVES.contains(c.1)).collect();
    assert!(leaves.iter().all(|c| free.contains(c.0)), "{s:?}: a leaf outside every canopy");
    let ground_or_tree = |c: &[i32; 3], m: u16| m == SOIL || m == GRASS || m == BARK || LEAVES.contains(&m) && free.contains(c);
    assert!(whole.iter().all(|(c, &m)| ground_or_tree(c, m)), "{s:?}: a cell of no material of its own");
    (free.len(), leaves.len())
}

#[test]
fn its_trunks_are_solid_and_thin_on_the_ground_under_canopies_of_the_leaf_share_asked() {
    for seed in 0..3 {
        let s = Shape::of(&defaults());
        let (free, leaves) = trunks_and_canopies(&s, seed, &set(&s.whole(seed)));
        let got = leaves as f64 / free as f64;
        assert!((got - s.leaves).abs() < 0.05, "seed {seed}: {leaves} leaves of {free}");
    }
    // At its ends: no leaf at 0, every free canopy cell a leaf at 1.
    let at = |leaves: f64| {
        let s = Shape::of(&with("leaves", leaves));
        trunks_and_canopies(&s, 0, &set(&s.whole(0)))
    };
    let (free, leaves) = at(0.0);
    assert!(free > 0 && leaves == 0);
    let (free, leaves) = at(1.0);
    assert_eq!(leaves, free);
}

#[test]
fn its_trees_are_about_as_many_per_area_as_asked() {
    for trees in [0.5, 2.0, 8.0] {
        let s = Shape::of(&with("trees", trees));
        let asked = trees * (s.extent * s.extent) as f64 / 100.0;
        let got = s.trees(0).len() as f64;
        assert!(got > asked * 0.6 && got < asked * 1.6, "{trees} per 100: {got} of {asked}");
    }
    assert_eq!(Shape::of(&with("trees", 0.0)).trees(0).len(), 1);
}

#[test]
fn its_knobs_are_held_to_their_ranges() {
    // Below or past their ranges, the settings are taken at the nearest end.
    let at = |values: [f64; 6]| {
        let s = Shape::of(&[values[0], values[1], values[2], values[3], values[4], values[5], 0.0, 0.0]);
        (s.extent, s.spacing, s.low, s.high, s.canopy, s.leaves)
    };
    assert_eq!(at([0.0, 0.0, 0.0, 0.0, 0.0, -1.0]), (8, 8, 1, 1, 1, 0.0));
    assert_eq!(at([-8.0, -3.0, -5.0, -2.0, -1.0, f64::NAN]), (8, 8, 1, 1, 1, 0.0));
    assert_eq!(at([8.0, f64::NAN, 99.0, 99.0, 99.0, 9.0]), (8, 8, 7, 7, 2, 1.0));
    assert_eq!(at([64.0, 99.0, 30.0, 20.0, 5.0, 0.5]), (64, 3, 20, 20, 5, 0.5));
    assert_eq!(at([64.0, 0.01, 3.0, 20.0, 5.0, 0.5]), (64, 64, 3, 20, 5, 0.5));
    assert_eq!(at([64.0, 1.0, 3.0, 20.0, 5.0, 0.5]), (64, 10, 3, 20, 5, 0.5));
}

#[test]
fn it_is_neither_empty_nor_full_at_any_end_of_its_knobs() {
    let ends = [8.0, 9.0, 40.0].into_iter().flat_map(|extent| {
        [0.0, 2.0, 99.0].into_iter().flat_map(move |trees| {
            [(1.0, 1.0, 1.0), (99.0, 99.0, 99.0), (1.0, 99.0, 1.0)].into_iter().flat_map(move |(low, high, canopy)| {
                [0.0, 0.5, 1.0].map(|leaves| [extent, trees, low, high, canopy, leaves, 4.0, 0.0])
            })
        })
    });
    for values in ends {
        let s = Shape::of(&values);
        let whole = set(&cells(&changes(&values)()));
        assert!(!whole.is_empty(), "{s:?}: empty");
        assert!((whole.len() as i32) < s.extent.pow(3), "{s:?}: full");
        trunks_and_canopies(&s, 0, &whole);
    }
}
