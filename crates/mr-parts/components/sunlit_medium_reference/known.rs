//! Known answers, derived by hand from a look given here (not any world's), at the knobs'
//! defaults (8 parts) and one medium filling all of space of density 0.02 and colour (1, 1, 1):
//! the sun straight up (+y), its strength (1, 0.5, 0.25); pixel i looks along +z from
//! (0.5 + i, 0.5, 0), its colour given (0.1875, 0.09375, 0.375); a query meeting a face at
//! t = 4 along the camera's rays from x < 2 (pixels 0 and 1; pixel 2 a miss, its colour the
//! sky's (0.1, 0.2, 0.3)); the share of the sun nothing from x < 1 and z >= 2 (a roof over the
//! far half of pixel 0's ray), else all of it. A medium whose box holds only z from 1 to 3 of pixel
//! 1's ray. And two lights, a share between nothing and all of each, told apart by the light, the
//! colour and the point. The medium's closed forms in f64, each pixel within 1e-6.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Rays},
    camera_data::View,
    field::{self, Field},
    light_share::{self, Shares},
    ray_query::{self, Full, Hit, RayQuery},
    the_world::lighting::lights::{self, Light},
    the_world::lighting::media::{self, Medium},
    the_world::lighting::sky::Lights,
};
use crate::image::Rgb;
use mr_core::known::{Expect, Frame, Known, given};
use mr_core::Ray;

/// Meets the face at t = 4 along +z from x < 2; asked no other ray.
struct Face;

const FACE: Hit<Full> = ray_query::axis_hit(4.0, [0, 0, 4], [0, 0, -1], 1);

impl RayQuery<Full> for Face {
    fn cast(&self, ray: &Ray, _: f32) -> Option<Hit<Full>> {
        assert!(ray.dir[2] > 0.0, "a ray of its own towards a light");
        (ray.origin[0] < 2.0).then_some(FACE)
    }
}

/// The share of a light, per colour, at a point.
struct Told(fn([f32; 3], usize) -> [f32; 3]);

impl Shares for Told {
    fn share<const N: usize>(&self, p: [f32; 3], which: usize, _: [u32; 2]) -> [f32; N] {
        light_share::numbers((self.0)(p, which))
    }
}

const LIGHTS: Lights = Lights { sky: [0.1, 0.2, 0.3], sides: [0.5, 0.25, 1.0, 0.125, 0.75, 0.375] };
const SUN: Light = Light::direction([0.0, 1.0, 0.0], [1.0, 0.5, 0.25], 0.0);
const SURFACE: [f32; 3] = [0.1875, 0.09375, 0.375];

/// A second light, whose share is a quarter everywhere.
const LAMP: Light = Light::direction([1.0, 0.0, 0.0], [0.25, 1.0, 0.5], 0.0);

/// `c` kept by exp(-0.02 length) plus the sun's strength times the share `lit` scattered in.
fn seen(c: [f32; 3], length: f64, lit: f64) -> [f64; 3] {
    [0, 1, 2].map(|k| f64::from(c[k]) * (-0.02 * length).exp() + f64::from(SUN.strength[k]) * lit)
}

/// The answers, a share told per colour where `coloured`, else by its one number.
fn answers_of(coloured: bool) -> Vec<Known> {
    let roofed = |p: [f32; 3], _| if p[0] < 1.0 && p[2] >= 2.0 { [0.0; 3] } else { [1.0; 3] };
    let one = [SUN];
    let everywhere = [Medium::everywhere(0.02)];
    // Pixel 0: parts of 0.5, middles at z 0.25 to 3.75; those below z 2 (the first four) see
    // the sun: 1 - exp(-0.02 * 2) scattered in. Pixel 1: the whole ray: 1 - exp(-0.02 * 4).
    // Pixel 2: a miss, the sky through 128 of medium, all seen: 1 - exp(-0.02 * 128).
    let all = [seen(SURFACE, 4.0, 1.0 - (-0.04f64).exp()), seen(SURFACE, 4.0, 1.0 - (-0.08f64).exp()), seen(LIGHTS.sky, 128.0, 1.0 - (-2.56f64).exp())];
    // Pixel 1 through a box holding z 1 to 3 only: 2 of medium, all seen.
    let slab = [Medium { lo: [-10.0, -10.0, 1.0], hi: [10.0, 10.0, 3.0], ..Medium::everywhere(0.02) }];
    // Pixel 1, the sun's shares before z 2 (0.5, 0.25, 0.75), their one number 0.5, beyond it half
    // of every colour; the lamp's a quarter: each times what its half of the ray takes away.
    let (first, second) = (1.0 - (-0.04f64).exp(), (-0.04f64).exp() - (-0.08f64).exp());
    let near = if coloured { [0.5, 0.25, 0.75] } else { [0.5; 3] };
    let partly = [0, 1, 2].map(|k| {
        let sun = f64::from(SUN.strength[k]) * (near[k] * first + 0.5 * second);
        f64::from(SURFACE[k]) * (-0.08f64).exp() + sun + f64::from(LAMP.strength[k]) * 0.25 * (first + second)
    });
    let told = |p: [f32; 3], which| match which {
        0 if p[2] < 2.0 => [0.5, 0.25, 0.75],
        0 => [0.5; 3],
        _ => [0.25; 3],
    };
    vec![
        case("a shaft, the open", &[0, 1], &everywhere, &one, roofed, all[..2].to_vec()),
        case("the sky", &[2], &everywhere, &one, roofed, vec![all[2]]),
        case("a box holding part of the ray", &[1], &slab, &one, roofed, vec![seen(SURFACE, 2.0, 1.0 - (-0.04f64).exp())]),
        case("two lights partly seen", &[1], &everywhere, &[SUN, LAMP], told, vec![partly]),
    ]
}

/// The answers of a node made with every feature.
pub fn answers() -> Vec<Known> {
    answers_of(true)
}

/// Those of a node made without coloured shadows: a share is one number.
#[cfg(test)]
pub fn grey() -> Vec<Known> {
    answers_of(false)
}

/// The known answer `want` of the pixels `picked` of the look's three (each keeps its own ray)
/// through the media `ms`, lit by `suns`, their shares as `told`.
fn case(
    name: &'static str, picked: &'static [usize], ms: &[Medium], suns: &[Light], told: fn([f32; 3], usize) -> [f32; 3], want: Vec<[f64; 3]>,
) -> Known {
    let colours: Vec<Rgb> = picked.iter().map(|&i| Rgb([SURFACE, SURFACE, LIGHTS.sky][i])).collect();
    let w = colours.len() as u32;
    let cam: camera::Value = Arc::new(Rays(picked.iter().map(|&i| Ray { origin: [0.5 + i as f32, 0.5, 0.0], dir: [0.0, 0.0, 1.0] }).collect()));
    let query: ray_query::Value = Arc::new(ray_query::Kept(Face));
    let expect = Expect::asked(move |got: &field::Value<Rgb>| {
        let far = |i: usize| (0..3).any(|k| (f64::from(got.values[i][k]) - want[i][k]).abs() >= 1.0e-6);
        if got.values.len() != want.len() {
            return vec![format!("{} pixels, not {}", got.values.len(), want.len())];
        }
        (0..want.len()).filter(|&i| far(i)).map(|i| format!("pixel {i}: {:?}, not {:?} within 1e-6", got.values[i], want[i])).collect()
    });
    let colours: field::Value<Rgb> = Arc::new(Field { values: colours });
    let inputs = vec![
        given(colours),
        given(View { w, h: 1, ..View::EMPTY }),
        given(LIGHTS),
        given(Arc::new(suns.to_vec()) as lights::Value),
        given(cam),
        given(query),
        given(Arc::new(Told(told)) as light_share::Value),
        given(Arc::new(ms.to_vec()) as media::Value),
    ];
    Known { name, at: vec![], frames: vec![Frame { inputs, expect: vec![Some(expect)] }] }
}
