use super::*;
use geometry::shared_tests::{set, with, the_whole_then_a_few_cells_alike_by_seed};
use crate::sphere::CENTRE;

#[test]
fn its_changes_are_the_whole_then_a_few_cells_alike_by_seed() {
    the_whole_then_a_few_cells_alike_by_seed::<Edited<Shape>>(
        SETTINGS,
        &[],
        |v| Shape::of(v).whole(v[v.len() - 1] as u32),
    );
}

#[test]
fn the_shell_is_hollow_and_closed() {
    let s = Shape::of(&with(SETTINGS, &[]));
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
    // The shipped structures' camera (eye and target) is inside.
    for p in [[-10, 20, -10], [16, 4, 16]] {
        let d: i32 = p.iter().map(|a| (a - CENTRE).pow(2)).sum();
        assert!(d < (r - s.thickness).pow(2));
    }
}

#[test]
fn its_lights_are_the_sun_the_second_direction_light_and_a_point_light_circling() {
    use mr_core::Element;
    let mut feed = lights::feed::<Shape>(&with(SETTINGS, &[]));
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
