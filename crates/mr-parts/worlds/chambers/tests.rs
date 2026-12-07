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

/// The empty cells of the whole cube.
fn empty(s: &Shape) -> Vec<[i32; 3]> {
    let n = s.size;
    (0..n * n * n).map(|i| [i % n, i / n % n, i / n / n]).filter(|&c| !s.solid(c)).collect()
}

#[test]
fn rooms_are_boxes_between_walls_and_the_rest_of_the_cube_is_solid() {
    let s = Shape::of(&defaults());
    // 64 cells, pitch 16, wall 2: three rooms a side (3 * 16 + 2 = 50), then rock.
    assert_eq!((s.rooms(), s.extent()), (3, 50));
    assert!(s.solid([0, 5, 5]) && s.solid([1, 5, 5]) && !s.solid([2, 5, 5]) && !s.solid([15, 5, 5]));
    assert!(s.solid([49, 5, 5]) && s.solid([50, 5, 5]) && s.solid([60, 60, 60]));
    // The corner where walls cross is solid; a room's inside is empty.
    assert!(s.solid([16, 16, 5]) && s.solid([16, 16, 16]) && !s.solid([20, 20, 20]));
    // Every outer wall is shut.
    assert!((0..64).all(|a| s.solid([0, a, 8]) && s.solid([a, 0, 8]) && s.solid([8, a, 0])));
}

#[test]
fn sealed_rooms_have_no_door_and_every_wall_has_one_at_the_top_end() {
    let sealed = Shape::of(&with("doors", 0.0));
    // Empty cells are only room insides: every one's three coordinates are inside a room.
    let inside = |s: &Shape, c: [i32; 3]| c.iter().all(|a| a % s.pitch >= s.wall);
    assert!(empty(&sealed).iter().all(|&c| inside(&sealed, c)));
    assert_eq!(empty(&sealed).len(), 27 * 14 * 14 * 14);
    let open = Shape::of(&with("doors", 100.0));
    // Every inner wall of the cube has a door: one cell of its centre line at least.
    let doored = |a: usize, line: i32, j: i32, k: i32| {
        let n = open.size;
        (0..n * n).any(|i| {
            let mut c = [0; 3];
            c[a] = line * 16;
            c[(a + 1) % 3] = j * 16 + 2 + i % n % 14;
            c[(a + 2) % 3] = k * 16 + 2 + i / n % 14;
            !open.solid(c)
        })
    };
    for a in 0..3 {
        for line in 1..3 {
            for (j, k) in [(0, 0), (1, 2), (2, 1)] {
                assert!(doored(a, line, j, k), "axis {a} line {line} room ({j}, {k})");
            }
        }
    }
}

#[test]
fn a_door_is_door_cells_wide_and_high_and_lies_inside_its_wall() {
    let s = Shape::of(&with("doors", 100.0));
    // The wall of axis x at line 1 (x 16 and 17), room column (1, 1): its open cells.
    for (seed, door) in [(0.0, 4.0), (5.0, 1.0), (9.0, 12.0)] {
        let mut v = with("doors", 100.0);
        v[3] = door;
        v[5] = seed;
        let s = Shape::of(&v);
        let open: Vec<[i32; 3]> = (0..s.size)
            .flat_map(|y| (0..s.size).map(move |z| [16, y, z]))
            .filter(|&c| c[1] / 16 == 1 && c[2] / 16 == 1 && !s.solid(c))
            .collect();
        let d = door as i32;
        assert_eq!(open.len() as i32, d * d, "seed {seed} door {door}");
        let (ys, zs): (Vec<i32>, Vec<i32>) = open.iter().map(|c| (c[1], c[2])).unzip();
        assert_eq!(ys.iter().max().unwrap() - ys.iter().min().unwrap(), d - 1);
        assert_eq!(zs.iter().max().unwrap() - zs.iter().min().unwrap(), d - 1);
        // The whole wall thickness is open there.
        assert!(open.iter().all(|c| !s.solid([17, c[1], c[2]])));
        // Its door is inside the room's inside, not in the crossing walls.
        assert!(ys.iter().chain(&zs).all(|a| a % 16 >= 2));
    }
    // The door's place differs between walls and seeds (not one place everywhere).
    let places: std::collections::HashSet<[i32; 3]> = (0..3)
        .flat_map(|j| (0..3).map(move |k| (j, k)))
        .filter_map(|(j, k)| {
            (0..16).flat_map(|y| (0..16).map(move |z| [16, j * 16 + y, k * 16 + z])).find(|&c| !s.solid(c))
        })
        .map(|c| [c[1] % 16, c[2] % 16, 0])
        .collect();
    assert!(places.len() > 2, "{places:?}");
}

#[test]
fn doors_share_is_by_the_hash_and_grows_with_the_knob() {
    let walls = |doors: f64| {
        let s = Shape::of(&with("doors", doors));
        let doored = |a: i32, line: i32, j: i32, k: i32| {
            (0..12).any(|u| (0..12).any(|v| s.doorway(a, line, j, k, u, v)))
        };
        (0..3).flat_map(|a| (1..3).flat_map(move |l| (0..3).flat_map(move |j| (0..3).map(move |k| (a, l, j, k)))))
            .filter(|&(a, l, j, k)| doored(a, l, j, k))
            .count()
    };
    assert_eq!(walls(0.0), 0);
    assert_eq!(walls(100.0), 54);
    let (some, more) = (walls(30.0), walls(70.0));
    assert!(0 < some && some < more && more < 54, "{some} {more}");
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
        let knobs = [("size", 32.0), ("pitch", 8.0), ("wall", 1.0), ("door", 3.0)];
        match mr_testing::as_the_reference(graph, "chambers", &knobs, [64, 40], 3) {
            None => println!("{graph}: its devices cannot be opened here"),
            Some(r) => r.unwrap_or_else(|e| panic!("{graph}: {e}")),
        }
    }
}

#[test]
fn its_knobs_are_held_to_their_ranges() {
    let at = |v: [f64; 5]| {
        let s = Shape::of(&[v[0], v[1], v[2], v[3], v[4], 0.0, 0.0]);
        (s.size, s.pitch, s.wall, s.door, s.doors)
    };
    assert_eq!(at([0.0, 0.0, -3.0, 0.0, -1.0]), (4, 4, 1, 1, 0));
    assert_eq!(at([9999.0, 999.0, 999.0, 999.0, 999.0]), (256, 64, 62, 2, 100));
    assert_eq!(at([f64::NAN; 5]), (4, 4, 1, 1, 0));
    // The rooms never come to none, however small the cube.
    assert_eq!(Shape::of(&with("size", 4.0)).rooms(), 1);
}
