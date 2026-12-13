use super::*;
use crate::sphere::CENTRE;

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
    let mut a = geometry::feed::<Edited<Shape>>(&values);
    let first = cells(&a());
    assert_eq!(first, Shape::of(&values).whole(values[values.len() - 1] as u32));
    assert!(!first.is_empty() && first.iter().all(|c| c.material != 0));
    let (lo, s) = Shape::of(&values).cube();
    assert!(first.iter().all(|c| c.cell.iter().all(|&a| (lo..lo + s).contains(&a))), "outside its cube");
    let later: Vec<Vec<Change>> = (0..6).map(|_| cells(&a())).collect();
    assert!(later.iter().all(|v| v.len() == 4 && v.iter().all(|c| c.cell.iter().all(|&a| (lo..lo + s).contains(&a)))));
    let mut b = geometry::feed::<Edited<Shape>>(&values);
    assert_eq!(cells(&b()), first);
    assert_eq!((0..6).map(|_| cells(&b())).collect::<Vec<_>>(), later);
    let mut seeded = values.clone();
    *seeded.last_mut().unwrap() = 1.0;
    let mut other = geometry::feed::<Edited<Shape>>(&seeded);
    other();
    assert_ne!((0..6).map(|_| cells(&other())).collect::<Vec<_>>(), later);
}

#[test]
fn the_shell_is_hollow_and_closed() {
    let s = Shape::of(&defaults());
    let cells = set(&s.whole(0));
    let r = s.radius;
    for c in cells.keys() {
        let d: i32 = c.iter().map(|a| (a - CENTRE).pow(2)).sum();
        assert!((r - s.thickness).pow(2) < d && d <= r * r, "{c:?} off the shell");
    }
    // Along each axis from the centre: empty, then the shell.
    for a in 0..3 {
        for d in [-1, 1] {
            let at = |k: i32| {
                let mut c = [CENTRE; 3];
                c[a] += d * k;
                cells.contains_key(&c)
            };
            assert!((0..r).all(|k| !at(k)) && at(r), "axis {a}, {d}");
        }
    }
    let area = 4.0 * std::f64::consts::PI * f64::from(r * r);
    assert!((cells.len() as f64 / area - 1.0).abs() < 0.5, "{} cells for an area of {area}", cells.len());
    // The shipped graphs' camera (eye and target) is inside.
    for p in [[-10, 20, -10], [16, 4, 16]] {
        let d: i32 = p.iter().map(|a| (a - CENTRE).pow(2)).sum();
        assert!(d < (r - s.thickness).pow(2));
    }
}

#[test]
fn its_lights_are_the_sun_the_second_direction_light_and_a_point_light_circling() {
    use mr_core::Element;
    let mut feed = lights::feed::<Shape>(&defaults());
    let list = |words: Vec<u32>| words.chunks(Light::WORDS).map(Light::read).collect::<Vec<_>>();
    let first = list(feed());
    assert_eq!(first.iter().map(|l| l.kind).collect::<Vec<_>>(), [lights::Kind::Direction, lights::Kind::Direction, lights::Kind::Point]);
    assert_eq!(first[0], lights::day::sun_light(&lights::day::Day { hour: 12.0, latitude: 45.0, day: 80.0 }, 0.0));
    let rest: Vec<Vec<Light>> = (1..TURN).map(|_| list(feed())).collect();
    assert!(rest.iter().all(|l| l[..2] == first[..2] && l.len() == 3), "the sun and the second light are the same each value");
    let mut at: Vec<_> = rest.iter().map(|l| l[2].at).collect();
    assert!(at.iter().all(|&a| a != first[2].at), "the point light moves each value");
    at.push(first[2].at);
    at.dedup();
    assert_eq!(at.len(), TURN as usize, "a place each value of a turn");
    assert_eq!(list(feed()), first, "a turn later, where it began");
}
