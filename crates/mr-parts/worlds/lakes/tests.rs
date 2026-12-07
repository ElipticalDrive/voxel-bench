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

/// Every column of the default ground.
fn columns() -> impl Iterator<Item = (i32, i32)> {
    (0..96).flat_map(|x| (0..96).map(move |z| (x, z)))
}

/// The rule, cell by cell: the material of (`x`, `y`, `z`), 0 = empty.
fn material(s: &Shape, x: i32, y: i32, z: i32) -> u16 {
    if y < s.height(x, z) {
        GROUND
    } else if y < s.level {
        WATER
    } else {
        0
    }
}

#[test]
fn at_the_lattice_points_the_height_is_the_hashed_values() {
    // hill 24, fine 12: at multiples of 24 both octaves stand on their lattice points.
    let s = Shape::of(&defaults());
    for (x, z) in columns().filter(|&(x, z)| x % 24 == 0 && z % 24 == 0) {
        let a = i64::from(hash3(0, x / 24, z / 24, 0) & 0xffff);
        let b = i64::from(hash3(0, x / 12, z / 12, 1) & 0xffff);
        assert_eq!(i64::from(s.height(x, z)), 1 + 23 * (2 * a + b) / (3 * 65536), "({x}, {z})");
    }
}

#[test]
fn the_hills_are_smooth_within_their_relief() {
    let s = Shape::of(&defaults());
    let h: Vec<i32> = columns().map(|(x, z)| s.height(x, z)).collect();
    assert!(h.iter().all(|h| (1..=24).contains(h)));
    // Hills, not noise: neighbours differ by little, and the ground is not flat.
    let steep = columns().filter(|c| c.0 > 0).map(|(x, z)| s.height(x, z) - s.height(x - 1, z));
    assert!(steep.map(i32::abs).max().unwrap() <= 4);
    let (lo, hi) = (h.iter().min().unwrap(), h.iter().max().unwrap());
    assert!(hi - lo >= 8, "the hills span {lo} to {hi}");
    let other = Shape::of(&with("seed", 1.0));
    assert!(columns().any(|(x, z)| other.height(x, z) != s.height(x, z)), "hills by the seed");
}

#[test]
fn the_cells_are_ground_to_its_height_then_water_to_the_level() {
    let s = Shape::of(&defaults());
    let whole = s.whole();
    let total: i32 = columns().map(|(x, z)| s.height(x, z).max(10)).sum();
    assert_eq!(whole.len() as i32, total);
    for c in &whole {
        let [x, y, z] = c.cell;
        assert_eq!(c.material, material(&s, x, y, z), "{:?}", c.cell);
        assert_ne!(c.material, 0);
    }
    // One flat surface: every water cell lies under the level, every water column's top is it.
    let water: Vec<&Change> = whole.iter().filter(|c| c.material == WATER).collect();
    assert!(!water.is_empty() && water.iter().all(|c| c.cell[1] < 10));
    for (x, z) in columns().filter(|&(x, z)| s.height(x, z) < 10) {
        assert_eq!(material(&s, x, 9, z), WATER);
        assert_eq!(material(&s, x, 10, z), 0);
    }
    // And dry land stands above it: a shoreline.
    assert!(columns().any(|(x, z)| s.height(x, z) > 10));
}

#[test]
fn level_at_its_low_end_is_the_dry_hills_and_at_its_top_one_sheet_of_water() {
    for level in [-5.0, 0.0, 1.0] {
        let s = Shape::of(&with("level", level));
        assert!(s.whole().iter().all(|c| c.material == GROUND), "level {level}");
    }
    let s = Shape::of(&with("level", 25.0));
    assert!(columns().all(|(x, z)| material(&s, x, 24, z) == WATER || s.height(x, z) == 24));
    assert!(columns().all(|(x, z)| material(&s, x, 25, z) == 0));
}

#[test]
fn its_changes_are_the_whole_then_a_few_cells_alike_by_seed() {
    let mut values = defaults();
    let edits = SETTINGS.iter().position(|s| s.0 == "edits").unwrap();
    values[edits] = 4.0;
    let mut a = world_changes::feed::<Shape>(&values);
    let first = cells(&a());
    assert_eq!(first, Shape::of(&values).whole());
    let later: Vec<Vec<Change>> = (0..6).map(|_| cells(&a())).collect();
    assert!(later.iter().all(|v| v.len() == 4));
    let (lo, e) = Shape::of(&values).cube();
    assert!(later.iter().flatten().all(|c| c.cell.iter().all(|&a| (lo..lo + e).contains(&a))));
    let mut b = world_changes::feed::<Shape>(&values);
    assert_eq!(cells(&b()), first);
    assert_eq!((0..6).map(|_| cells(&b())).collect::<Vec<_>>(), later);
    let mut seeded = values.clone();
    seeded[SETTINGS.iter().position(|s| s.0 == "seed").unwrap()] = 1.0;
    let mut other = world_changes::feed::<Shape>(&seeded);
    other();
    let mut same = world_changes::feed::<Shape>(&values);
    same();
    assert_ne!(cells(&other()), cells(&same()), "the edits are by the seed");
}

#[test]
fn its_knobs_are_held_to_their_ranges() {
    let at = |v: [f64; 4]| {
        let s = Shape::of(&[v[0], v[1], v[2], v[3], 0.0, 0.0]);
        (s.size, s.relief, s.hill, s.level)
    };
    assert_eq!(at([0.0, 0.0, 0.0, -1.0]), (1, 1, 2, 0));
    assert_eq!(at([9999.0, 999.0, 999.0, 999.0]), (512, 128, 256, 129));
    assert_eq!(at([f64::NAN; 4]), (1, 1, 2, 0));
    // The largest lattice and relief stay within the arithmetic: heights 1 to relief.
    let s = Shape::of(&[64.0, 128.0, 256.0, 0.0, 3.0, 0.0]);
    assert!((0..64).all(|x| (1..=128).contains(&s.height(x * 7, x * 3))));
}
