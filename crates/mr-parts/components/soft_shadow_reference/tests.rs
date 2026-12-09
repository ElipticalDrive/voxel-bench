use super::*;
use crate::edges::ray_query::Plain;

/// A roof: the plane y = 1 where x is at least `edge` (every z), met within tmax. Seen from the
/// origin with the sun straight up (u = +x, v = -z), it blocks the disc of radius r where its x
/// is at least edge / r: a straight outline.
struct Roof {
    edge: f32,
}

impl RayQuery<Plain> for Roof {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<Plain>> {
        if ray.dir[1] <= 0.0 {
            return None;
        }
        let t = (1.0 - ray.origin[1]) / ray.dir[1];
        let x = ray.origin[0] + ray.dir[0] * t;
        (t <= tmax && x >= self.edge).then_some(Hit { material: 1, ..Hit::MISS })
    }
}

const UP: [f32; 3] = [0.0, 1.0, 0.0];
const RADIUS: f32 = 0.0625;

/// A direction light straight up whose disc has radius `r` at distance 1.
fn light(r: f32) -> Light {
    Light::direction(UP, [1.0; 3], 2.0 * r.atan())
}
/// [`seen_fraction`]'s bound per straight edge of the outline: (2 R + S / 2 + 2) / (R S).
const BOUND: f64 = (2 * RINGS + SPOKES / 2 + 2) as f64 / (RINGS * SPOKES) as f64;

/// The true fraction of the unit disc seen where the part with x at least `e` is hidden.
fn seen_beyond(e: f64) -> f64 {
    let e = e.clamp(-1.0, 1.0);
    1.0 - (e.acos() - e * (1.0 - e * e).sqrt()) / std::f64::consts::PI
}

/// In the open 1, under a roof over the whole disc 0, at a straight edge through the disc's
/// centre 1/2, and at edges anywhere across it the analytic fraction, each within the bound.
#[test]
fn the_true_fraction_knows_its_answers() {
    assert_eq!(seen_fraction(&Roof { edge: 1.0e9 }, [0.0; 3], &light(RADIUS)), 1.0);
    assert_eq!(seen_fraction(&Roof { edge: -1.0e9 }, [0.0; 3], &light(RADIUS)), 0.0);
    let half = seen_fraction(&Roof { edge: 0.0 }, [0.0; 3], &light(RADIUS));
    assert!((half - 0.5).abs() <= BOUND, "through the centre: {half}");
    for i in -20..=20 {
        let e = f64::from(i) / 16.0;
        let got = seen_fraction(&Roof { edge: (e * f64::from(RADIUS)) as f32 }, [0.0; 3], &light(RADIUS));
        assert!((got - seen_beyond(e)).abs() <= BOUND, "edge at {e}: {got} against {}", seen_beyond(e));
    }
    assert_eq!(seen_fraction(&Roof { edge: 0.0 }, [0.0; 3], &light(0.0)), 0.0);
    assert_eq!(seen_fraction(&Roof { edge: 1.0e-3 }, [0.0; 3], &light(0.0)), 1.0);
}

/// The places' share against the true fraction over 4096 pixels at a roof's edge half the
/// radius off the centre (true fraction 0.80): each pixel's share of 8 rays is k / 8, off the
/// fraction by up to 1, but unbiased for places uniform on the disc, so the mean over M pixels
/// is within 4 sigma / sqrt M (sigma at most 1 / (2 sqrt 8)) plus the quadrature's bound of it.
/// Places drawn wrongly (all in one half of the disc, or the radius halved) miss that by far:
/// the scenario a reference at the technique's own places cannot catch.
#[test]
fn places_drawn_wrongly_are_caught_against_the_true_fraction() {
    let (rays, m) = (8u32, 4096u32);
    let roof = Roof { edge: RADIUS * 0.5 };
    let truth = seen_fraction(&roof, [0.0; 3], &light(RADIUS));
    let limit = 4.0 * 0.5 / f64::from(rays * m).sqrt() + BOUND;
    let mean = |place: &dyn Fn([u32; 2], u32) -> [i32; 2]| {
        let sum: f64 = (0..m).map(|i| sampled(&roof, [0.0; 3], &light(RADIUS), rays, |k| place([i % 64, i / 64], k))).sum();
        sum / f64::from(m)
    };
    let right = mean(&sun::place);
    assert!((right - truth).abs() <= limit, "the technique's places: mean {right}, true {truth}, limit {limit}");
    let one_half = mean(&|px, k| {
        let [a, b] = sun::place(px, k);
        [-a.abs(), b]
    });
    let halved = mean(&|px, k| sun::place(px, k).map(|c| c / 2));
    for (name, wrong) in [("one half of the disc", one_half), ("the radius halved", halved)] {
        assert!((wrong - truth).abs() > 4.0 * limit, "{name}: mean {wrong}, true {truth}, limit {limit}");
    }
}
