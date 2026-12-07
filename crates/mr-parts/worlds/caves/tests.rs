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
    let mut values = defaults();
    let edits = SETTINGS.iter().position(|s| s.0 == "edits").unwrap();
    values[edits] = 4.0;
    let mut a = world_changes::feed::<Edited<Shape>>(&values);
    let first = cells(&a());
    assert_eq!(first, Shape::of(&values).whole(values[values.len() - 1] as u32));
    assert!(!first.is_empty() && first.iter().all(|c| c.material != 0));
    let (lo, s) = Shape::of(&values).cube();
    assert!(first.iter().all(|c| c.cell.iter().all(|&a| (lo..lo + s).contains(&a))), "outside its cube");
    let later: Vec<Vec<Change>> = (0..6).map(|_| cells(&a())).collect();
    assert!(later.iter().all(|v| v.len() == 4 && v.iter().all(|c| c.cell.iter().all(|&a| (lo..lo + s).contains(&a)))));
    let mut b = world_changes::feed::<Edited<Shape>>(&values);
    assert_eq!(cells(&b()), first);
    assert_eq!((0..6).map(|_| cells(&b())).collect::<Vec<_>>(), later);
    let mut seeded = values.clone();
    *seeded.last_mut().unwrap() = 1.0;
    let mut other = world_changes::feed::<Edited<Shape>>(&seeded);
    other();
    assert_ne!((0..6).map(|_| cells(&other())).collect::<Vec<_>>(), later);
}

#[test]
fn rock_is_where_the_noise_is_at_least_open() {
    let s = Shape::of(&defaults());
    let rock = set(&s.whole(0));
    let n = s.size.pow(3) as usize;
    for x in 0..s.size {
        for y in 0..s.size {
            for z in 0..s.size {
                let v = s.noise([x, y, z], 0);
                assert!((0.0..=1.0).contains(&v));
                assert_eq!(rock.contains_key(&[x, y, z]), v >= s.open);
            }
        }
    }
    assert!(rock.len() > n / 5 && rock.len() < n * 4 / 5, "{} of {n} cells of rock", rock.len());
    assert_eq!(Shape { open: 0.0, ..s }.whole(0).len(), n);
    assert!(Shape { open: 1.1, ..s }.whole(0).is_empty());
    assert_ne!(set(&s.whole(1)).len(), rock.len());
}

#[test]
fn the_noise_changes_little_from_a_cell_to_the_next() {
    let s = Shape::of(&defaults());
    for c in [[0, 0, 0], [3, 9, 17], [7, 7, 7], [31, 2, 15]] {
        let step = (s.noise([c[0] + 1, c[1], c[2]], 0) - s.noise(c, 0)).abs();
        assert!(step <= 1.0 / f64::from(s.scale) + 1e-9, "{c:?}: {step}");
    }
}
