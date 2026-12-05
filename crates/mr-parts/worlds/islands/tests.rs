use std::collections::{HashMap, VecDeque};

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

/// The distance of cell `c` from the segment `p` to `q`.
fn from_segment(c: [i32; 3], p: [i32; 3], q: [i32; 3]) -> f64 {
    let f = |a: [i32; 3]| a.map(f64::from);
    let (c, p, q) = (f(c), f(p), f(q));
    let d: [f64; 3] = std::array::from_fn(|a| q[a] - p[a]);
    let len2: f64 = d.iter().map(|x| x * x).sum();
    let t = ((0..3).map(|a| (c[a] - p[a]) * d[a]).sum::<f64>() / len2).clamp(0.0, 1.0);
    (0..3).map(|a| (c[a] - p[a] - t * d[a]).powi(2)).sum::<f64>().sqrt()
}

/// Whether `to` is reached from `from` through cells of `through` touching by face, edge or
/// corner.
fn joined(from: [i32; 3], to: [i32; 3], through: &HashSet<[i32; 3]>) -> bool {
    let mut seen = HashSet::from([from]);
    let mut queue = VecDeque::from([from]);
    while let Some(c) = queue.pop_front() {
        if c == to {
            return true;
        }
        for d in (0..27).map(|k| [k % 3 - 1, k / 3 % 3 - 1, k / 9 - 1]) {
            let n = [c[0] + d[0], c[1] + d[1], c[2] + d[2]];
            if through.contains(&n) && seen.insert(n) {
                queue.push_back(n);
            }
        }
    }
    false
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
        let knobs = [("extent", 32.0), ("islands", 4.0), ("small", 2.0), ("large", 4.0), ("bridges", 1.0)];
        match mr_testing::as_the_reference(graph, "islands", &knobs, [64, 40], 3) {
            None => println!("{graph}: its devices cannot be opened here"),
            Some(r) => r.unwrap_or_else(|e| panic!("{graph}: {e}")),
        }
    }
}

/// Checks the islands `whole` of shape `s` under `seed`: `islands` islands, `small` to `large`
/// in radius, each in its own square and none within two cells of another along x or z; every
/// island's core (the ball its roughness cannot shorten) solid, nothing of it outside its
/// ball, grass exactly on its top cells; every plank on a bridge, within a cell or two of the
/// line between its islands' decks, and every bridge joining its two islands' decks. Gives
/// the islands, the bridges and the pairs a bridge may join.
fn islands_and_bridges(s: &Shape, seed: u32, whole: &HashMap<[i32; 3], u16>) -> (usize, usize, usize) {
    let e = s.extent;
    assert!(whole.keys().all(|c| c.iter().all(|&a| (0..e).contains(&a))), "{s:?}: outside");
    let islands = s.islands(seed);
    assert_eq!(islands.len() as i32, s.islands, "{s:?}: islands");
    for (a, i) in islands.iter().enumerate() {
        assert!((s.small..=s.large).contains(&i.r), "{s:?}: {i:?} radius");
        for j in &islands[a + 1..] {
            let apart = |k: usize| (i.centre[k] - j.centre[k]).abs() - i.r - j.r - 1;
            assert!(i.square != j.square && apart(0).max(apart(2)) >= 2, "{s:?}: {i:?} near {j:?}");
        }
    }
    let ground = |c: &[i32; 3]| islands.iter().position(|i| i.within(*c, f64::from(i.r)));
    for i in &islands {
        let core = f64::from(i.r) * (1.0 - s.roughness / 2.0);
        let (r, [x, y, z]) = (i.r, i.centre);
        for c in (x - r..=x + r).flat_map(|a| (y - r..=y + i.top()).flat_map(move |b| (z - r..=z + r).map(move |c| [a, b, c]))) {
            let m = whole.get(&c).copied();
            if i.within(c, core) {
                assert!(m.is_some_and(|m| m != PLANKS), "{s:?}: {i:?} core empty at {c:?}");
            }
            if m.is_some_and(|m| m != PLANKS) {
                let above = whole.get(&[c[0], c[1] + 1, c[2]]);
                let top = above.is_none_or(|&m| m == PLANKS);
                assert_eq!(m == Some(GRASS), top, "{s:?}: {i:?} grass not on top at {c:?}");
            }
        }
    }
    assert!(whole.iter().all(|(c, &m)| m == PLANKS || ground(c).is_some()), "{s:?}: ground off every island");
    let bridges = s.bridges(&islands, seed);
    let on = |c: &[i32; 3], b: &Bridge| {
        from_segment(*c, islands[b.a].deck(), islands[b.b].deck()) <= f64::from(b.thick) + 0.75
    };
    let planks: Vec<[i32; 3]> = whole.iter().filter(|c| *c.1 == PLANKS).map(|c| *c.0).collect();
    assert!(planks.iter().all(|c| bridges.iter().any(|b| on(c, b))), "{s:?}: a plank on no bridge");
    for b in &bridges {
        let (i, j) = (&islands[b.a], &islands[b.b]);
        let through: HashSet<[i32; 3]> = whole
            .iter()
            .filter(|(c, m)| if **m == PLANKS { on(c, b) } else { matches!(ground(c), Some(k) if k == b.a || k == b.b) })
            .map(|c| *c.0)
            .collect();
        assert!(joined(i.deck(), j.deck(), &through), "{s:?}: {b:?} joins nothing");
    }
    (islands.len(), bridges.len(), Shape::pairs(&islands).len())
}

#[test]
fn its_islands_are_dense_apart_and_joined_by_thin_bridges() {
    for seed in 0..3 {
        let s = Shape::of(&defaults());
        let whole = set(&s.whole(seed));
        let (_, bridges, pairs) = islands_and_bridges(&s, seed, &whole);
        assert!(bridges > 0 && pairs > bridges, "seed {seed}: {bridges} bridges of {pairs}");
        // Sparse: most of the cube is void.
        assert!((whole.len() as f64) < 0.02 * f64::from(s.extent.pow(3)), "seed {seed}: {} cells", whole.len());
    }
}

#[test]
fn its_bridges_join_the_share_of_pairs_asked() {
    let at = |share: f64| {
        let values = [160.0, 64.0, 2.0, 5.0, share, 0.5, 0.0, 0.0];
        let s = Shape::of(&values);
        islands_and_bridges(&s, 0, &set(&s.whole(0)))
    };
    let (_, bridges, pairs) = at(0.5);
    assert_eq!(pairs, 112);
    assert!((bridges as f64 / pairs as f64 - 0.5).abs() < 0.15, "{bridges} of {pairs}");
    assert_eq!(at(0.0).1, 0);
    let (_, bridges, pairs) = at(1.0);
    assert_eq!(bridges, pairs);
}

#[test]
fn its_roughness_takes_from_the_surface_only() {
    let count = |roughness: f64| {
        let s = Shape::of(&with("roughness", roughness));
        let whole = set(&s.whole(0));
        islands_and_bridges(&s, 0, &whole);
        let islands = s.islands(0);
        (whole.values().filter(|&&m| m != PLANKS).count(), islands)
    };
    let (smooth, islands) = count(0.0);
    let ball = |i: &Island| {
        let (r, [x, y, z]) = (i.r, i.centre);
        (x - r..=x + r)
            .flat_map(|a| (y - r..=y + r).flat_map(move |b| (z - r..=z + r).map(move |c| [a, b, c])))
            .filter(|&c| i.within(c, f64::from(r)))
            .count()
    };
    assert_eq!(smooth, islands.iter().map(ball).sum::<usize>(), "not exactly the cut balls");
    let (half, _) = count(0.5);
    let (rough, _) = count(1.0);
    assert!(rough < half && half < smooth, "{rough} {half} {smooth}");
}

#[test]
fn its_knobs_are_held_to_their_ranges() {
    // Below or past their ranges, the settings are taken at the nearest end.
    let at = |values: [f64; 6]| {
        let s = Shape::of(&[values[0], values[1], values[2], values[3], values[4], values[5], 0.0, 0.0]);
        (s.extent, s.islands, s.small, s.large, s.bridges, s.roughness)
    };
    assert_eq!(at([0.0, 0.0, 0.0, 0.0, -1.0, -1.0]), (16, 1, 1, 1, 0.0, 0.0));
    assert_eq!(at([-8.0, f64::NAN, -5.0, f64::NAN, f64::NAN, f64::NAN]), (16, 1, 1, 1, 0.0, 0.0));
    assert_eq!(at([16.0, 99.0, 99.0, 99.0, 9.0, 9.0]), (16, 9, 1, 1, 1.0, 1.0));
    assert_eq!(at([16.0, 1.0, 99.0, 99.0, 0.5, 0.5]), (16, 1, 6, 6, 0.5, 0.5));
    assert_eq!(at([400.0, 99.0, 9.0, 99.0, 0.5, 0.5]), (400, 64, 9, 23, 0.5, 0.5));
    assert_eq!(at([96.0, 12.0, 30.0, 20.0, 0.5, 0.5]), (96, 12, 10, 10, 0.5, 0.5));
}

#[test]
fn it_is_neither_empty_nor_full_at_any_end_of_its_knobs() {
    let ends = [16.0, 17.0, 60.0].into_iter().flat_map(|extent| {
        [1.0, 5.0, 99.0].into_iter().flat_map(move |islands| {
            [(1.0, 1.0), (99.0, 99.0), (1.0, 99.0)].into_iter().flat_map(move |(small, large)| {
                [(0.0, 0.0), (1.0, 1.0), (0.5, 0.0)]
                    .map(|(bridges, roughness)| [extent, islands, small, large, bridges, roughness, 4.0, 0.0])
            })
        })
    });
    for values in ends {
        let s = Shape::of(&values);
        let whole = set(&cells(&changes(&values)()));
        assert!(!whole.is_empty(), "{s:?}: empty");
        assert!((whole.len() as i32) < s.extent.pow(3), "{s:?}: full");
        islands_and_bridges(&s, 0, &whole);
    }
}
