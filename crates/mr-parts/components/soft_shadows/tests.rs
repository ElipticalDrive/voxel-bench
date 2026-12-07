use super::*;
use crate::edges::ray_query::Full;

/// A roof: the plane y = 1 over x from `from` to `to` (every z), met within tmax.
struct Roof {
    from: f32,
    to: f32,
}

impl RayQuery<Plain> for Roof {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<Plain>> {
        if ray.dir[1] <= 0.0 {
            return None;
        }
        let t = (1.0 - ray.origin[1]) / ray.dir[1];
        let x = ray.origin[0] + ray.dir[0] * t;
        (t <= tmax && x >= self.from && x <= self.to).then_some(Hit { material: 1, ..Hit::MISS })
    }
}

const LIGHTS: Lights = Lights { sky: [0.1, 0.2, 0.3], sides: [0.5, 0.25, 1.0, 0.125, 0.75, 0.375] };
const COLOUR: Rgb = [0.5, 0.25, 1.0];

/// The share of the sun seen at x on the ground (y = 0, facing up) under `roof`, the sun
/// straight up, of `rays` rays at `radius`: read back from the colour.
fn seen(x: f32, roof: &Roof, radius: f32, rays: u32) -> f32 {
    let sun = Sunlight { toward: [0.0, 1.0, 0.0], strength: [1.0, 1.0, 1.0] };
    let node = Node { held: 0, rays, radius, features: PhantomData };
    let h = ray_query::axis_hit(1.0, [0, -1, 0], [0, 1, 0], 1);
    let ray = Ray { origin: [x, 1.0, 0.25], dir: [0.0, -1.0, 0.0] };
    let list = [materials::Material { colour: COLOUR }];
    let c = shade::<Full, Plain, _, ()>(&h, &ray, [3, 5], &node, &list, &LIGHTS, &sun, roof, None);
    (c[0] - COLOUR[0] * LIGHTS.sides[2]) / COLOUR[0]
}

/// In the open the whole sun, under a roof far wider than the disc none, at a shadow's edge
/// strictly between at a radius above 0 (and wholly one or the other at radius 0).
#[test]
fn open_roofed_and_at_the_edge() {
    let open = Roof { from: 1.0e9, to: 2.0e9 };
    let wide = Roof { from: -100.0, to: 100.0 };
    let edge = Roof { from: 0.0, to: 100.0 };
    for rays in [1, 4, 8, 16] {
        assert_eq!(seen(0.0, &open, 0.0625, rays), 1.0);
        assert_eq!(seen(0.0, &wide, 0.0625, rays), 0.0);
    }
    for rays in [4, 8, 16] {
        let s = seen(0.0, &edge, 0.0625, rays);
        assert!(s > 0.0 && s < 1.0, "{rays} rays at the edge: {s}");
    }
    assert!([0.0, 1.0].contains(&seen(0.0, &edge, 0.0, 16)));
}

/// Radius 0 is `lights::sun::shade` with one ray along the sun's direction (the shading of
/// one shadow ray) bit for bit, whatever `rays` says: random suns, roofs and hits.
#[test]
fn radius_0_is_one_shadow_ray() {
    let mut s = 4242u64;
    let mut next = move || mr_testing::seeded::next(&mut s);
    let f = |w: u32| (w >> 8) as f32 / 16_777_216.0;
    let list = [materials::Material { colour: COLOUR }, materials::Material { colour: [0.3, 0.6, 0.9] }];
    for i in 0..4000 {
        let d = [f(next()) * 2.0 - 1.0, f(next()) + 1.0 / 16.0, f(next()) * 2.0 - 1.0];
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        let sun = Sunlight { toward: d.map(|c| c / len), strength: [f(next()), f(next()), f(next())] };
        let from = f(next()) * 4.0 - 2.0;
        let roof = Roof { from, to: from + f(next()) * 4.0 };
        let normals = [[0, 1, 0], [1, 0, 0], [0, 0, -1], [0, -1, 0]];
        let h = ray_query::axis_hit(f(next()) * 2.0, [0, -1, 0], normals[i % 4], (next() % 3) as u16);
        let ray = Ray { origin: [f(next()) * 4.0 - 2.0, 0.5, f(next())], dir: [f(next()) - 0.5, -1.0, f(next()) - 0.5] };
        let node = Node { held: 0, rays: 1 + next() % 16, radius: 0.0, features: PhantomData };
        let px = [next() % 320, next() % 200];
        let got = shade::<Full, Plain, _, ()>(&h, &ray, px, &node, &list, &LIGHTS, &sun, &roof, None);
        let dir = sun.toward;
        let c = if h.material == 0 { LIGHTS.sky } else { materials::colour(&list, h.material) };
        let n = h.part::<crate::edges::ray_query::Orientation>();
        let one = if h.material == 0 { LIGHTS.sky } else { sun::shade(c, n, h.t, &ray, &LIGHTS, sun.toward, sun.strength, |origin| if roof.cast(&Ray { origin, dir }, sun::TMAX).is_none() { 1.0 } else { 0.0 }) };
        assert_eq!(got.map(f32::to_bits), one.map(f32::to_bits), "case {i}");
    }
}
