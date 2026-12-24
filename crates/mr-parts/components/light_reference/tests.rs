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
/// [`seen_fraction`]'s bound per straight edge of the outline across a disc.
const BOUND: f64 = 130.0 / 4096.0;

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
        let sum: f64 = (0..m).map(|i| sampled(&roof, None::<&Panes<Roof>>, [0.0; 3], &light(RADIUS), rays, true, |k| place([i % 64, i / 64], k))[0]).sum();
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

/// A corner of a roof: the plane y = 1 where x and z are both at least `edge`, met within tmax.
struct Corner {
    edge: f32,
}

impl RayQuery<Plain> for Corner {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<Plain>> {
        if ray.dir[1] <= 0.0 {
            return None;
        }
        let t = (1.0 - ray.origin[1]) / ray.dir[1];
        let [x, z] = [0, 2].map(|k| ray.origin[k] + ray.dir[k] * t);
        (t <= tmax && x >= self.edge && z >= self.edge).then_some(Hit { material: 1, ..Hit::MISS })
    }
}

/// An area light of the square x, z from -1 to 1 at y = 2 (its centre straight above the origin,
/// u = +x, v = +z, at distance 2), seen from the origin: under a [`Corner`] at y = 1 a ray to
/// the light's place (x, z) meets the roof at (x / 2, z / 2).
fn square() -> Light {
    Light { kind: lights::Kind::Area, at: [0.0, 2.0, 0.0], strength: [1.0; 3], size: 0.0, u: [1.0, 0.0, 0.0], v: [0.0, 0.0, 1.0] }
}

/// The square's shape bound per straight edge of the outline.
const SQUARE: f64 = 127.0 / 4096.0;

/// A roof over the light's places x and z beyond 0.75 hides the corner 0.25 x 0.25 of the 2 x 2
/// square: 1 - 1 / 64 = 0.984375 seen, within the bound of its two straight edges; the unit
/// disc, the shape a parallelogram was sampled on before, has no place there and would see it
/// all. A corner beyond 0.5 (1 - 1/16 = 0.9375 seen): the square's places (`Shape::place`)
/// average to the true fraction over 4096 pixels as the disc's do in
/// [`places_drawn_wrongly_are_caught_against_the_true_fraction`].
#[test]
fn an_area_light_is_seen_across_its_square() {
    assert_eq!(lights::shape(&square()), lights::Shape::Square);
    assert_eq!(lights::Shape::Square.bound(), SQUARE);
    let roof = Corner { edge: 0.375 };
    let got = seen_fraction(&roof, [0.0; 3], &square());
    assert!((got - 63.0 / 64.0).abs() <= 2.0 * SQUARE, "the corner beyond 0.75: {got}");
    let on_disc = lights::Shape::Disc.cells().iter().filter(|&&[x, y]| x >= 0.75 && y >= 0.75).count();
    assert_eq!(on_disc, 0, "the disc has places in the corner");
    let (rays, m) = (8u32, 4096u32);
    let roof = Corner { edge: 0.25 };
    let truth = seen_fraction(&roof, [0.0; 3], &square());
    assert!((truth - 0.9375).abs() <= 2.0 * SQUARE, "the corner beyond 0.5: {truth}");
    let limit = 4.0 * 0.5 / f64::from(rays * m).sqrt() + 2.0 * SQUARE;
    let sum: f64 = (0..m).map(|i| sampled(&roof, None::<&Panes<Corner>>, [0.0; 3], &square(), rays, true, |k| lights::Shape::Square.place([i % 64, i / 64], k))[0]).sum();
    let mean = sum / f64::from(m);
    assert!((mean - truth).abs() <= limit, "the square's places: mean {mean}, true {truth}, limit {limit}");
}

/// Made without some of its features, the node gives the answers of the rest: a statement of
/// the features left out per feature, each set's answers its own (those with every feature
/// are the ones it is trusted by).
#[test]
fn each_feature_left_out_gives_its_answers() {
    // With bounces held, occlusion does nothing: its own answers are those without bounces.
    let bouncing = || known::answers(true).into_iter().chain(known_bounce::answers());
    let sets: Vec<(Vec<&'static str>, Vec<mr_core::known::Known>)> = vec![
        (vec!["extent"], bouncing().chain(known_through::answers(true)).collect()),
        (vec!["transparency"], bouncing().collect()),
        (vec!["occlusion"], bouncing().chain(known_through::answers(true)).collect()),
        (vec!["bounces"], known_occlusion::answers()),
        (vec!["bounces", "occlusion"], known::answers(false).into_iter().chain(known_through::answers(false)).collect()),
    ];
    for (without, answers) in sets {
        let c = component();
        let (new, off) = (c.new.clone(), without.clone());
        let c = Component { new: mr_core::node_maker(move |k| new(&mr_core::Knobs { without: off.clone(), ..k.clone() })), ..c };
        for k in answers {
            mr_core::known::run(&c, &k).unwrap_or_else(|e| panic!("without {without:?}: {e}"));
        }
    }
}
