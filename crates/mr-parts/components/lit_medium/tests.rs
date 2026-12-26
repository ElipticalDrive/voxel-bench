use super::*;
use crate::edges::ray_query::{self, Full, Hit, Orientation, Plain, RayQuery};
use crate::edges::the_world::lighting::sky::{Lights, direct};
use crate::edges::the_world::lighting::{lights::Light, media::Medium};
use crate::edges::the_world::materials;
use crate::image::Rgb;
use crate::nodes::medium_stretches::MOST;

/// How far a ray meeting nothing is followed.
const FAR: f32 = 128.0;
/// How far the light reaches.
const REACH: f32 = 1000.0;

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
const LIST: [materials::Material; 2] = [materials::Material { colour: [0.5, 0.25, 1.0] }, materials::Material { colour: [0.3, 0.6, 0.9] }];

/// A random case: a light above the ground, a hit (or a miss) along a ray going down, a roof.
fn case(next: &mut impl FnMut() -> u32, i: usize) -> (Light, Roof, Hit<Full>, Ray) {
    let mut f = || (next() >> 8) as f32 / 16_777_216.0;
    let d = [f() * 2.0 - 1.0, f() + 1.0 / 16.0, f() * 2.0 - 1.0];
    let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    let light = Light::direction(d.map(|c| c / len), [f(), f(), f()], 0.0);
    let from = f() * 4.0 - 2.0;
    let roof = Roof { from, to: from + f() * 4.0 };
    let normals = [[0, 1, 0], [1, 0, 0], [0, 0, -1], [0, -1, 0]];
    let material = if i.is_multiple_of(5) { 0 } else { 1 + i as u16 % 2 };
    let h = ray_query::axis_hit(f() * 100.0, [0, -1, 0], normals[i % 4], material);
    let ray = Ray { origin: [f() * 4.0 - 2.0, 0.5, f()], dir: [f() - 0.5, -1.0, f() - 0.5] };
    (light, roof, h, ray)
}

/// The surface as one shadow ray shows it (the sky on a miss), as `sky::direct::shade` states it.
fn one_ray<Q: RayQuery<Plain>>(h: &Hit<Full>, ray: &Ray, light: &Light, query: &Q) -> Rgb {
    if h.material == 0 {
        return Rgb(LIGHTS.sky);
    }
    let n = h.part::<Orientation>();
    let c = materials::colour(&LIST, h.material);
    direct::shade(c, n, h.t, ray, &LIGHTS, &[*light], 0.0, |origin, _, _, dir| if query.cast(&Ray { origin, dir }, REACH).is_none() { [1.0; 3] } else { [0.0; 3] })
}

/// The surface as one shadow ray shows it ([`one_ray`]) seen through a medium of `density`, in
/// `steps` parts, up to the hit's t (`FAR` on a miss).
fn shade<Q: RayQuery<Plain>>(h: &Hit<Full>, ray: &Ray, density: f32, steps: u32, light: &Light, query: &Q) -> Rgb {
    let length = if h.material == 0 { FAR } else { h.t };
    let sees = |_, _, p| medium_stretches::sees(query, light, p);
    let seen = medium_stretches::through(&Medium::everywhere(density), ray, 0.0, length, steps, &[*light], 0.0, sees);
    Rgb(seen.of(*one_ray(h, ray, light, query)))
}

/// Density 0 is the colour given bit for bit (here one shadow ray's shading), whatever `steps` says: random lights,
/// roofs and hits.
#[test]
fn density_0_is_one_shadow_ray() {
    let mut s = 4243u64;
    let mut next = move || mr_seeded::next(&mut s);
    for i in 0..4000 {
        let (light, roof, h, ray) = case(&mut next, i);
        let got = shade(&h, &ray, 0.0, 1 + next() % MOST, &light, &roof);
        assert_eq!(got.map(f32::to_bits), one_ray(&h, &ray, &light, &roof).map(f32::to_bits), "case {i}");
    }
}

/// In the open (nothing shadows the medium nor the surface) the shares telescope: the pixel is
/// c exp(-tau) + strength (1 - exp(-tau)) of the surface's colour c, the closed form of a
/// medium scattering the light in, whatever the number of parts, within 4e-6 (each of up to 33
/// exponentials off by half an ulp of 1 below 1, 33 * 6e-8 = 2e-6, times strengths below 1,
/// plus the sums' rounding), at densities to 0.2, distances to 100 and on misses.
#[test]
fn in_the_open_the_closed_form() {
    let mut s = 99u64;
    let mut next = move || mr_seeded::next(&mut s);
    let open = Roof { from: 1.0e9, to: 2.0e9 };
    let mut worst = 0.0f32;
    for i in 0..4000 {
        let (light, _, h, ray) = case(&mut next, i);
        let density = (next() % 2001) as f32 * 1.0e-4;
        let got = shade(&h, &ray, density, 1 + next() % MOST, &light, &open);
        let length = if h.material == 0 { FAR } else { h.t };
        let (c, left) = (one_ray(&h, &ray, &light, &open), (-f64::from(density) * f64::from(length)).exp());
        for k in 0..3 {
            let want = f64::from(c[k]) * left + f64::from(light.strength[k]) * (1.0 - left);
            worst = worst.max((f64::from(got[k]) - want).abs() as f32);
        }
    }
    assert!(worst < 4.0e-6, "{worst}");
}

/// A shaft: the light straight up, a roof over x >= 0, a level ray along +x from x = -10 to a hit
/// at t 20 (in the roof's shadow): the parts whose middle is at x < 0 scatter the light in, the
/// others not; so the pixel lies strictly between the medium seen all shadowed and all seen, by
/// exactly the shares of the parts before x = 0 (in f64, within 1e-6).
#[test]
fn a_shaft() {
    let light = Light::direction([0.0, 1.0, 0.0], [1.0, 1.0, 1.0], 0.0);
    let roof = Roof { from: 0.0, to: 100.0 };
    let h = ray_query::axis_hit(20.0, [10, 0, 0], [-1, 0, 0], 1);
    let ray = Ray { origin: [-10.0, 0.5, 0.25], dir: [1.0, 0.0, 0.0] };
    let c = one_ray(&h, &ray, &light, &roof);
    for (density, steps) in [(0.05, 4), (0.05, 8), (0.2, 32), (0.01, 7)] {
        let got = shade(&h, &ray, density, steps, &light, &roof);
        let (d, n) = (f64::from(density), f64::from(steps));
        let left = |i: u32| (-d * 20.0 * f64::from(i) / n).exp();
        let lit: f64 = (0..steps).filter(|&i| -10.0 + 20.0 * (f64::from(i) + 0.5) / n < 0.0).map(|i| left(i) - left(i + 1)).sum();
        assert!(lit > 0.0 && lit < 1.0 - left(steps), "{density} {steps}");
        for k in 0..3 {
            let want = f64::from(c[k]) * left(steps) + lit;
            assert!((f64::from(got[k]) - want).abs() < 1.0e-6, "{density} {steps}: {got:?} {want}");
        }
    }
}

/// The march against itself in f64: random lights, roofs, hits and misses, densities from 0 to
/// 2 (optical depths density L to 256), every channel within [`BOUND`] of its depth (steps,
/// f32s in between by their bits) of the same sum in f64 over the parts the technique finds
/// seen, c exp(-density L) + strength (exp(-density L i / steps) - exp(-density L (i + 1) /
/// steps)), rounded once (found over 400000 cases: 3 steps below depth 1, 4 below 4, beyond 0.95
/// density L).
#[test]
fn within_steps_of_its_sum_in_f64() {
    let mut s = 5150u64;
    let mut next = move || mr_seeded::next(&mut s);
    for i in 0..20_000 {
        let (light, roof, h, ray) = case(&mut next, i);
        let density = match i % 3 {
            0 => (next() % 2001) as f32 * 1.0e-5,
            1 => (next() % 2001) as f32 * 1.0e-4,
            _ => (next() % 2001) as f32 * 1.0e-3,
        };
        let steps = 1 + next() % MOST;
        let got = shade(&h, &ray, density, steps, &light, &roof);
        let c = one_ray(&h, &ray, &light, &roof);
        let length = if h.material == 0 { FAR } else { h.t };
        let free = |o| roof.cast(&Ray { origin: o, dir: light.at }, REACH).is_none();
        let (d, l, n) = (f64::from(density), f64::from(length), f64::from(steps));
        let left = |i: u32| (-d * l * f64::from(i) / n).exp();
        let lit: f64 = (0..steps).filter(|&i| free(direct::at(&ray, length * ((i as f32 + 0.5) / steps as f32)))).map(|i| left(i) - left(i + 1)).sum();
        for k in 0..3 {
            let want = (f64::from(c[k]) * left(steps) + f64::from(light.strength[k]) * lit) as f32;
            let off = (got[k].to_bits() as i64 - want.to_bits() as i64).unsigned_abs() as u32;
            assert!(off <= BOUND(d * l), "case {i} density {density} steps {steps} t {length}: {off} steps");
        }
    }
}
