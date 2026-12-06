use std::collections::{HashMap, HashSet};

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
        let knobs = [("extent", 32.0), ("cell", 3.0), ("density", 0.6), ("low", 4.0), ("high", 12.0)];
        match mr_testing::as_the_reference(graph, "needles", &knobs, [64, 40], 3) {
            None => println!("{graph}: its devices cannot be opened here"),
            Some(r) => r.unwrap_or_else(|e| panic!("{graph}: {e}")),
        }
    }
}

/// Checks `whole` of shape `s` under `seed`: a full floor; every other cell a needle's, in a
/// column of one cell from the floor up to a height of `low` to `high`, a tip on top only, no
/// two columns touching by face or edge; a needle in the squares by the hash as `needles` says.
fn check(s: &Shape, seed: u32, whole: &HashMap<[i32; 3], u16>) -> usize {
    let e = s.extent;
    for x in 0..e {
        for z in 0..e {
            assert_eq!(whole.get(&[x, 0, z]), Some(&FLOOR), "{s:?}: floor missing at {x} {z}");
        }
    }
    let mut columns: HashMap<[i32; 2], Vec<i32>> = HashMap::new();
    for (c, m) in whole.iter().filter(|(c, _)| c[1] > 0) {
        assert!([SHAFT, TIP].contains(m));
        columns.entry([c[0], c[2]]).or_default().push(c[1]);
    }
    columns.values_mut().for_each(|ys| ys.sort());
    for (col, ys) in &columns {
        let top = ys.len() as i32;
        assert_eq!(*ys, (1..=top).collect::<Vec<_>>(), "{s:?}: needle at {col:?} not from the floor");
        assert!((s.low..=s.high).contains(&top), "{s:?}: height {top}");
        assert_eq!(whole[&[col[0], top, col[1]]], TIP);
        assert!(ys[..ys.len() - 1].iter().all(|&y| whole[&[col[0], y, col[1]]] == SHAFT));
        for (dx, dz) in [(1, 0), (0, 1), (1, 1), (1, -1)] {
            assert!(!columns.contains_key(&[col[0] + dx, col[1] + dz]), "{s:?}: needles touch at {col:?}");
        }
    }
    let wanted: HashSet<[i32; 2]> = s.needles(seed).iter().map(|n| n.column).collect();
    assert_eq!(columns.keys().copied().collect::<HashSet<_>>(), wanted);
    columns.len()
}

#[test]
fn its_needles_stand_thin_apart_on_the_floor() {
    let values = defaults();
    let s = Shape::of(&values);
    let n = check(&s, 0, &set(&cells(&changes(&values)())));
    assert!(n > 0);
}

#[test]
fn its_density_asks_the_share_of_squares_it_says() {
    let count = |density: f64| {
        let values = with("density", density);
        let s = Shape::of(&values);
        let n = check(&s, 0, &set(&cells(&changes(&values)())));
        (n, s.squares().pow(2) as usize)
    };
    assert_eq!(count(0.0).0, 0);
    let (all, squares) = count(1.0);
    assert!(all <= squares && all * 10 >= squares * 7, "{all} of {squares}");
    let (half, squares) = count(0.5);
    assert!(half * 10 > squares * 3 && half * 10 < squares * 7, "{half} of {squares}");
}

#[test]
fn its_knobs_are_held_to_their_ranges() {
    let at = |v: [f64; 5]| {
        let s = Shape::of(&[v[0], v[1], v[2], v[3], v[4], 0.0, 0.0]);
        (s.extent, s.cell, s.density, s.low, s.high)
    };
    assert_eq!(at([0.0, 0.0, -1.0, 0.0, 0.0]), (8, 2, 0.0, 1, 1));
    assert_eq!(at([-8.0, f64::NAN, f64::NAN, -5.0, f64::NAN]), (8, 2, 0.0, 1, 1));
    assert_eq!(at([16.0, 99.0, 9.0, 99.0, 99.0]), (16, 16, 1.0, 15, 15));
    assert_eq!(at([96.0, 4.0, 0.5, 30.0, 20.0]), (96, 4, 0.5, 20, 20));
}

#[test]
fn it_is_neither_empty_nor_full_at_any_end_of_its_knobs() {
    let ends = [8.0, 17.0, 60.0].into_iter().flat_map(|extent| {
        [2.0, 5.0, 99.0].into_iter().flat_map(move |cell| {
            [0.0, 0.5, 1.0].into_iter().flat_map(move |density| {
                [(1.0, 1.0), (99.0, 99.0), (1.0, 99.0)]
                    .map(|(low, high)| [extent, cell, density, low, high, 4.0, 0.0])
            })
        })
    });
    for values in ends {
        let s = Shape::of(&values);
        let whole = set(&cells(&changes(&values)()));
        assert!(whole.len() as i32 >= s.extent * s.extent, "{s:?}: no floor");
        assert!((whole.len() as i32) < s.extent.pow(3), "{s:?}: full");
        check(&s, 0, &whole);
    }
}
