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
fn its_cells_are_floors_pillars_and_air_by_the_rule() {
    let s = Shape::of(&defaults());
    let [dx, dy, dz] = s.dims();
    assert_eq!(dy, 50);
    let whole: std::collections::HashMap<[i32; 3], u16> =
        s.whole().iter().map(|c| (c.cell, c.material)).collect();
    for x in 0..dx {
        for y in 0..dy {
            for z in 0..dz {
                let pillar = x % 16 < 2 && z % 16 < 2;
                let (floor, up) = (y / 10, y % 10);
                let hole = floor > 0 && hash3(0, x / 4, z / 4, floor) % 100 < 30;
                let want = if pillar { 2 } else { u16::from(up < 1 && !hole) };
                assert_eq!(whole.get(&[x, y, z]).copied().unwrap_or(0), want, "{x} {y} {z}");
            }
        }
    }
}

#[test]
fn a_column_has_many_spans_the_ground_has_no_hole_and_the_air_is_long() {
    let s = Shape::of(&defaults());
    let [dx, dy, dz] = s.dims();
    // The ground floor is whole; some column has a floor in every storey (several spans).
    assert!((0..dx).all(|x| (0..dz).all(|z| s.material([x, 0, z]) != 0)));
    let spans = |x, z| (0..dy).filter(|&y| s.material([x, y, z]) != 0 && (y == 0 || s.material([x, y - 1, z]) == 0)).count();
    assert!((0..dx).any(|x| (0..dz).any(|z| spans(x, z) == 5)));
    assert!((0..dx).any(|x| (0..dz).any(|z| spans(x, z) < 5 && !(x % 16 < 2 && z % 16 < 2))));
    // A pillar is one run from the ground to the top; air runs the block long between floors.
    assert!((0..dy).all(|y| s.material([0, y, 0]) == 2));
    assert!((0..dx).all(|x| s.material([x, 5, 8]) == 0));
    assert!((0..dx).filter(|&x| s.material([x, 5, 8]) == 0).count() > dx as usize / 2);
}

#[test]
fn holes_follow_their_share_at_its_ends() {
    let count = |holes: f64| cells(&changes(&with("holes", holes))()).iter().filter(|c| c.material == 1).count();
    assert!(count(0.0) > count(30.0) && count(30.0) > count(100.0));
    // At 100 only the ground (64 by 64) is left, less the pillars' 4 by 4 columns' cells.
    assert_eq!(count(100.0), 64 * 64 - 16 * 4);
    // At 0 every floor is whole.
    assert_eq!(count(0.0), 5 * (64 * 64 - 16 * 4));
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
    assert_ne!(cells(&other()), first, "the holes are by the seed");
}

#[test]
fn it_is_shown_by_the_spine_as_the_reference_shows_it() {
    for graph in ["spine.graph", "spine-all-gpu.graph"] {
        let knobs = [("size", 32.0), ("storeys", 3.0), ("height", 5.0), ("pillars", 8.0)];
        match mr_testing::as_the_reference(graph, "overhangs", &knobs, [64, 40], 3) {
            None => println!("{graph}: its devices cannot be opened here"),
            Some(r) => r.unwrap_or_else(|e| panic!("{graph}: {e}")),
        }
    }
}

#[test]
fn its_knobs_are_held_to_their_ranges() {
    let at = |v: [f64; 6]| {
        let s = Shape::of(&[v[0], v[1], v[2], v[3], v[4], v[5], 0.0, 0.0]);
        (s.size, s.storeys, s.thick, s.height, s.pillars, s.holes)
    };
    assert_eq!(at([0.0, 0.0, 0.0, 0.0, 0.0, -5.0]), (8, 1, 1, 1, 4, 0));
    assert_eq!(at([999.0, 99.0, 99.0, 99.0, 999.0, 999.0]), (256, 16, 8, 32, 64, 100));
    assert_eq!(at([f64::NAN, f64::NAN, 2.5, f64::NAN, f64::NAN, 50.5]), (8, 1, 2, 1, 4, 50));
}
