use super::*;
use crate::edges::ray_query::{Full, Plain};

/// Meets nothing.
struct Open;

impl RayQuery<Plain> for Open {
    fn cast(&self, _: &Ray, _: f32) -> Option<Hit<Plain>> {
        None
    }
}

const LIGHTS: Lights = Lights { sky: [0.1, 0.2, 0.3], sides: [0.5, 0.25, 1.0, 0.125, 0.75, 0.375] };
const LIST: [materials::Material; 1] = [materials::Material { colour: [0.5, 0.25, 1.0] }];

/// In the open the parts' shares sum to 1 - exp(-density L) within 1e-12, whatever the number
/// of parts; the pixel is the closed form c exp(-density L) + strength (1 - exp(-density L)),
/// in f64 and rounded once, within 2e-7; density 0 the surface as one shadow ray shows it bit
/// for bit.
#[test]
fn in_the_open_the_closed_form() {
    let mut s = 5u64;
    let mut next = move || mr_seeded::next(&mut s);
    let sun = Light::direction([0.6, 0.8, 0.0], [0.75, 0.5, 0.25], 0.0);
    let ls = [sun];
    for i in 0..2000 {
        let f = (next() >> 8) as f64 / 16_777_216.0;
        let (density, steps) = ((next() % 2001) as f32 * 1.0e-4, 1 + next() % MOST);
        let material = (i % 2) as u16;
        let h = ray_query::axis_hit(f as f32 * 100.0, [0, -1, 0], [0, 1, 0], material);
        let ray = Ray { origin: [0.5, 2.0, 0.25], dir: [0.25, -1.0, 0.5] };
        let length = if material == 0 { FAR } else { f64::from(h.t) };
        let all = 1.0 - (-f64::from(density) * length).exp();
        let s = scattered(&ray, length, f64::from(density), steps, &sun, &Open);
        assert!((s - all).abs() < 1.0e-12, "{density} {steps}: {s} {all}");
        let c = shade::<Full, Plain, _, (), { crate::image::HIGHEST }>(&h, &ray, &Node { held: 0, density: 0.0, steps, features: PhantomData }, &LIST, &LIGHTS, &ls, &Open, None);
        let surface = if material == 0 { LIGHTS.sky } else { *sun::shade(LIST[0].colour, [0.0, 1.0, 0.0], h.t, &ray, &LIGHTS, &ls, |_, _, _| 1.0) };
        assert_eq!(c.map(f32::to_bits), surface.map(f32::to_bits));
        let got = shade::<Full, Plain, _, (), { crate::image::HIGHEST }>(&h, &ray, &Node { held: 0, density, steps, features: PhantomData }, &LIST, &LIGHTS, &ls, &Open, None);
        for k in 0..3 {
            let want = f64::from(c[k]) * (1.0 - all) + f64::from(sun.strength[k]) * all;
            assert!((f64::from(got[k]) - want).abs() < 2.0e-7, "{density} {steps}");
        }
    }
}
