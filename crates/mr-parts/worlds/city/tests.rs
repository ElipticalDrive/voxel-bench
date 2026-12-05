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
    assert_ne!(cells(&other()), first);
    assert_ne!((0..6).map(|_| cells(&other())).collect::<Vec<_>>(), later);
}

#[test]
fn it_is_shown_by_the_spine_as_the_reference_shows_it() {
    for graph in ["spine.graph", "spine-all-gpu.graph"] {
        match mr_testing::as_the_reference(graph, "city", &[("extent", 24.0), ("block", 8.0), ("high", 12.0)], [64, 40], 3) {
            None => println!("{graph}: its devices cannot be opened here"),
            Some(r) => r.unwrap_or_else(|e| panic!("{graph}: {e}")),
        }
    }
}

/// The columns of lot (`i`, `j`) of shape `s`: from its least x and z, to past its greatest (cut
/// at the ground's edge).
fn footprint(s: &Shape, (i, j): (i32, i32)) -> ([i32; 2], [i32; 2]) {
    let at = |k: i32| (k * s.block + s.street, ((k + 1) * s.block).min(s.extent));
    let ((x0, x1), (z0, z1)) = (at(i), at(j));
    ([x0, z0], [x1, z1])
}

/// Checks the city `whole` of shape `s`: the ground solid everywhere; every street empty from
/// the ground up along its whole length; every lot empty above the ground or one solid box
/// filling it from the ground to between `low` and `high`; nothing outside the cube. Gives the
/// lots that are courts and the lots in all.
fn streets_and_boxes(s: &Shape, whole: &std::collections::HashMap<[i32; 3], u16>) -> (usize, usize) {
    let e = s.extent;
    assert!(whole.keys().all(|c| c.iter().all(|&a| (0..e).contains(&a))), "{s:?}: outside");
    for x in 0..e {
        for z in 0..e {
            assert!(whole.contains_key(&[x, 0, z]), "{s:?}: no ground at ({x}, {z})");
            if s.street_at(x) || s.street_at(z) {
                assert!((1..e).all(|y| !whole.contains_key(&[x, y, z])), "{s:?}: street ({x}, {z}) not empty");
            }
        }
    }
    let lots = (0..e).step_by(s.block as usize).count() as i32;
    let (mut courts, mut all) = (0, 0);
    for i in 0..lots {
        for j in 0..lots {
            let ([x0, z0], [x1, z1]) = footprint(s, (i, j));
            if x0 >= x1 || z0 >= z1 {
                continue;
            }
            all += 1;
            let column = |x: i32, z: i32| (1..e).filter(|&y| whole.contains_key(&[x, y, z])).collect::<Vec<_>>();
            let first = column(x0, z0);
            if first.is_empty() {
                courts += 1;
            } else {
                let h = first.len() as i32;
                assert_eq!(first, (1..=h).collect::<Vec<_>>(), "{s:?}: lot ({i}, {j}) not solid from the ground");
                assert!((s.low..=s.high).contains(&h), "{s:?}: lot ({i}, {j}) {h} tall");
                let m = whole[&[x0, 1, z0]];
                for (x, z) in (x0..x1).flat_map(|x| (z0..z1).map(move |z| (x, z))) {
                    assert_eq!(column(x, z), first, "{s:?}: lot ({i}, {j}) not one box at ({x}, {z})");
                    assert!((1..=h).all(|y| whole[&[x, y, z]] == m), "{s:?}: lot ({i}, {j}) of two materials");
                }
            }
        }
    }
    (courts, all)
}

#[test]
fn its_streets_are_empty_and_every_building_is_one_solid_box() {
    for seed in 0..4 {
        let s = Shape::of(&defaults());
        let (courts, all) = streets_and_boxes(&s, &set(&s.whole(seed)));
        assert!(courts > 0 && courts < all, "seed {seed}: {courts} courts of {all} lots");
    }
    // The court share follows `court`: none at 0, all at 1.
    let at = |court: f64| {
        let mut values = defaults();
        values[5] = court;
        let s = Shape::of(&values);
        streets_and_boxes(&s, &set(&s.whole(0)))
    };
    assert_eq!(at(0.0).0, 0);
    let (courts, all) = at(1.0);
    assert_eq!(courts, all);
}

#[test]
fn its_knobs_are_held_to_their_ranges() {
    // Below or past their ranges, the settings are taken at the nearest end.
    let at = |values: [f64; 6]| {
        let s = Shape::of(&[values[0], values[1], values[2], values[3], values[4], values[5], 0.0, 0.0]);
        (s.extent, s.block, s.street, s.low, s.high, s.court)
    };
    assert_eq!(at([0.0, 0.0, 0.0, 0.0, 0.0, -1.0]), (8, 2, 1, 1, 1, 0.0));
    assert_eq!(at([-8.0, -3.0, -1.0, -5.0, -2.0, f64::NAN]), (8, 2, 1, 1, 1, 0.0));
    assert_eq!(at([8.0, 99.0, 99.0, 99.0, 99.0, 9.0]), (8, 8, 7, 7, 7, 1.0));
    assert_eq!(at([64.0, 16.0, 4.0, 30.0, 20.0, 0.5]), (64, 16, 4, 20, 20, 0.5));
    assert_eq!(at([64.0, 16.0, 4.0, 3.0, 20.0, 0.5]), (64, 16, 4, 3, 20, 0.5));
}

#[test]
fn it_is_neither_empty_nor_full_at_any_end_of_its_knobs() {
    let ends = [8.0, 9.0, 40.0].into_iter().flat_map(|extent| {
        [(2.0, 1.0), (99.0, 1.0), (99.0, 99.0), (10.0, 3.0)].into_iter().flat_map(move |(block, street)| {
            [(1.0, 1.0, 0.0), (99.0, 99.0, 0.0), (1.0, 99.0, 0.5), (1.0, 99.0, 1.0)]
                .map(|(low, high, court)| [extent, block, street, low, high, court, 4.0, 0.0])
        })
    });
    for values in ends {
        let s = Shape::of(&values);
        let whole = set(&cells(&changes(&values)()));
        assert!(!whole.is_empty(), "{s:?}: empty");
        assert!((whole.len() as i32) < s.extent.pow(3), "{s:?}: full");
        streets_and_boxes(&s, &whole);
    }
}
