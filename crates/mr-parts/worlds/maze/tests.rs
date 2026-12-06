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

/// A small maze: 7 by 7 cells, width 2, wall 1, `storeys` storeys.
fn small(storeys: f64) -> Shape {
    let mut v = with("size", 7.0);
    v[1] = 2.0;
    v[3] = storeys;
    Shape::of(&v)
}

/// The cell at the middle of the wall slot between maze cells (i, k) and its north (`up`) or
/// west neighbour, on the corridor's floor level of `storey`.
fn slot(s: &Shape, i: i32, k: i32, storey: i32, up: bool) -> [i32; 3] {
    let (p, w) = (s.pitch(), s.wall);
    let y = storey * p + w;
    if up { [i * p + w, y, k * p] } else { [i * p, y, k * p + w] }
}

#[test]
fn a_passage_is_where_the_rule_says() {
    let s = small(2.0);
    let (p, w) = (s.pitch(), s.wall);
    for storey in 0..2 {
        for k in 0..s.size {
            for i in 0..s.size {
                // The cell's own corridor is empty.
                let c = [i * p + w, storey * p + w, k * p + w];
                assert_eq!(s.material(c), 0);
                let bit = hash3(s.seed, i, k, storey) & 1 == 1;
                let (north, west) = match (i > 0, k > 0) {
                    (true, true) => (bit, !bit),
                    (false, true) => (true, false),
                    (true, false) => (false, true),
                    (false, false) => (false, false),
                };
                assert_eq!(s.material(slot(&s, i, k, storey, true)) == 0, north, "{i} {k}");
                assert_eq!(s.material(slot(&s, i, k, storey, false)) == 0, west, "{i} {k}");
                // The wall's pillars are full.
                assert_ne!(s.material([i * p, storey * p + w, k * p]), 0);
            }
        }
    }
    // Floor, roof, outer wall.
    let [dx, dy, dz] = s.dims();
    assert_eq!(s.material([3, 0, 3]), 1);
    assert_eq!(s.material([3, dy - 1, 3]), 1);
    assert_eq!(s.material([dx - 1, 1, 4]), 2);
    assert_eq!(s.material([4, 1, dz - 1]), 2);
    assert_eq!(s.material([-1, 1, 4]), 0);
    assert_eq!(s.material([4, 1, dz]), 0);
}

#[test]
fn each_storey_is_one_connected_component_without_a_loop() {
    let s = small(2.0);
    let n = (s.size * s.size) as usize;
    for storey in 0..2 {
        let mut parent: Vec<usize> = (0..n).collect();
        fn root(parent: &mut [usize], mut a: usize) -> usize {
            while parent[a] != a {
                parent[a] = parent[parent[a]];
                a = parent[a];
            }
            a
        }
        let mut edges = 0;
        for k in 0..s.size {
            for i in 0..s.size {
                for (up, (ni, nk)) in [(true, (i, k - 1)), (false, (i - 1, k))] {
                    if s.material(slot(&s, i, k, storey, up)) != 0 {
                        continue;
                    }
                    assert!(ni >= 0 && nk >= 0, "a passage out of the block");
                    edges += 1;
                    let (a, b) = ((k * s.size + i) as usize, (nk * s.size + ni) as usize);
                    let (ra, rb) = (root(&mut parent, a), root(&mut parent, b));
                    assert_ne!(ra, rb, "a loop at {i} {k}");
                    parent[ra] = rb;
                }
            }
        }
        assert_eq!(edges, n - 1);
        let r0 = root(&mut parent, 0);
        assert!((0..n).all(|a| root(&mut parent, a) == r0));
    }
}

#[test]
fn its_empty_cells_of_a_storey_are_one_flood_filled_space_and_a_run_is_long() {
    let s = small(1.0);
    let [dx, dy, dz] = s.dims();
    let mut seen = std::collections::HashSet::new();
    let start = [s.wall, s.wall, s.wall];
    let mut todo = vec![start];
    seen.insert(start);
    while let Some(c) = todo.pop() {
        for (axis, d) in (0..3).flat_map(|a| [(a, -1), (a, 1)]) {
            let mut n = c;
            n[axis] += d;
            if s.material(n) == 0 && n.iter().all(|&a| a >= 0) && seen.insert(n) {
                todo.push(n);
            }
        }
    }
    let empty = (0..dx).flat_map(|x| (0..dy).flat_map(move |y| (0..dz).map(move |z| [x, y, z])));
    assert_eq!(empty.filter(|&c| s.material(c) == 0).count(), seen.len());
    // The floor is one run the block long; the outer wall runs along x its whole length.
    assert!((0..dx).all(|x| s.material([x, 0, 5]) != 0));
    assert!((0..dx).all(|x| s.material([x, 1, dz - 1]) != 0));
}

#[test]
fn its_changes_are_the_whole_then_a_few_cells_alike_by_seed() {
    let values = defaults();
    let mut a = changes(&values);
    let first = cells(&a());
    assert_eq!(first, Shape::of(&values).whole());
    let (lo, e) = Shape::of(&values).cube();
    assert!(first.iter().all(|c| c.cell.iter().all(|&a| (lo..lo + e).contains(&a))));
    let later: Vec<Vec<Change>> = (0..6).map(|_| cells(&a())).collect();
    assert!(later.iter().all(|v| v.len() == 4));
    let mut b = changes(&values);
    assert_eq!(cells(&b()), first);
    assert_eq!((0..6).map(|_| cells(&b())).collect::<Vec<_>>(), later);
    let mut other = changes(&with("seed", 1.0));
    assert_ne!(cells(&other()), first, "the maze is by the seed");
}

#[test]
fn it_is_shown_by_the_spine_as_the_reference_shows_it() {
    for graph in ["spine.graph", "spine-all-gpu.graph"] {
        let knobs = [("size", 5.0), ("width", 2.0), ("wall", 1.0)];
        match mr_testing::as_the_reference(graph, "maze", &knobs, [64, 40], 3) {
            None => println!("{graph}: its devices cannot be opened here"),
            Some(r) => r.unwrap_or_else(|e| panic!("{graph}: {e}")),
        }
    }
}

#[test]
fn its_knobs_are_held_to_their_ranges() {
    let at = |v: [f64; 4]| {
        let s = Shape::of(&[v[0], v[1], v[2], v[3], 0.0, 0.0]);
        (s.size, s.width, s.wall, s.storeys)
    };
    assert_eq!(at([0.0, 0.0, 0.0, 0.0]), (1, 1, 1, 1));
    assert_eq!(at([999.0, 999.0, 999.0, 999.0]), (64, 16, 8, 16));
    assert_eq!(at([f64::NAN, -3.0, f64::NAN, 2.5]), (1, 1, 1, 2));
}

#[test]
fn it_is_never_empty_at_either_end() {
    for (size, width, wall, storeys) in [(1.0, 1.0, 1.0, 1.0), (64.0, 1.0, 1.0, 1.0), (2.0, 16.0, 8.0, 3.0)] {
        let n = cells(&changes(&[size, width, wall, storeys, 0.0, 0.0])()).len();
        assert!(n > 0, "{size} {width}");
    }
}
