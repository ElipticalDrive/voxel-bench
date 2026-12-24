use super::*;
use crate::edges::ray_query::{self, Hit, Plain};
use crate::edges::the_world::lighting::sky::{sun, Lights};
use crate::nodes::medium::FAR;

/// Meets nothing.
struct Open;

impl RayQuery<Plain> for Open {
    fn cast(&self, _: &Ray, _: f32) -> Option<Hit<Plain>> {
        None
    }
}

const LIGHTS: Lights = Lights { sky: [0.1, 0.2, 0.3], sides: [0.5, 0.25, 1.0, 0.125, 0.75, 0.375] };


/// In the open the parts' shares sum to 1 - exp(-tau) within 1e-12 (tau the depth over the ray,
/// density L where the medium is even, half of them thinning with height), whatever the number
/// of parts; the pixel is the closed form c exp(-tau) + strength (1 - exp(-tau)),
/// in f64 and rounded once, within 2e-7; density 0 the colour given bit for bit.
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
        let length = if material == 0 { f64::from(FAR) } else { f64::from(h.t) };
        // Every other one thinning with height (halving 4 above y 1): the shares telescope alike.
        let m = Medium { halving: [0.0, 4.0][i % 2], base: 1.0, ..Medium::everywhere(density) };
        let all = 1.0 - (-m.depth_exact(&ray, 0.0, length)[0]).exp();
        let s = scattered(&ray, 0.0, length, &m, steps, &sun, &Open)[0];
        assert!((s - all).abs() < 1.0e-12, "{density} {steps}: {s} {all}");
        let surface = if material == 0 { Rgb(LIGHTS.sky) } else { sun::shade([0.5, 0.25, 1.0], [0.0, 1.0, 0.0], h.t, &ray, &LIGHTS, &ls, 0.0, |_, _, _, _| [1.0; 3]) };
        let c = through(surface, &ray, length, &Medium::everywhere(0.0), steps, &ls, 0.0, &Open);
        assert_eq!(c.map(f32::to_bits), surface.map(f32::to_bits));
        let got = through(surface, &ray, length, &m, steps, &ls, 0.0, &Open);
        for k in 0..3 {
            let want = f64::from(c[k]) * (1.0 - all) + f64::from(sun.strength[k]) * all;
            assert!((f64::from(got[k]) - want).abs() < 2.0e-7, "{density} {steps}");
        }
    }
}
