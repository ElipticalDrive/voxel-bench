//! Known answers, derived by hand from a look given here (not any world's), at the knobs'
//! defaults (8 parts) and one medium filling all of space of density 0.02 and colour (1, 1, 1):
//! the sun straight up (+y), its strength (1, 0.5, 0.25); pixel i looks along +z from
//! (0.5 + i, 0.5, 0), its colour given (0.1875, 0.09375, 0.375); a query meeting a face at
//! t = 4 along the camera's rays from x < 2 (pixels 0 and 1; pixel 2 a miss, its colour the
//! sky's (0.1, 0.2, 0.3)) and answering rays going up from x < 1 and z >= 2 (a roof over the
//! far half of pixel 0's ray). And a medium whose box holds only z from 1 to 3 of pixel 1's
//! ray. The medium's closed forms in f64, each pixel within 1e-6.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Rays},
    camera_data::View,
    field::{self, Field},
    ray_query::{self, Full, Hit, RayQuery},
    the_world::lighting::lights::{self, Light},
    the_world::lighting::media::{self, Medium},
    the_world::lighting::sky::Lights,
};
use crate::image::Rgb;
use mr_core::known::{Expect, Frame, Known, given};
use mr_core::Ray;

/// Meets the face at t = 4 along +z from x < 2; answers the rays going up from x < 1, z >= 2.
struct Roof;

const ROOF: Hit<Full> = ray_query::axis_hit(2.0, [0, 3, 2], [0, -1, 0], 1);
const FACE: Hit<Full> = ray_query::axis_hit(4.0, [0, 0, 4], [0, 0, -1], 1);

impl RayQuery<Full> for Roof {
    fn cast(&self, ray: &Ray, _: f32) -> Option<Hit<Full>> {
        let o = ray.origin;
        if ray.dir[2] > 0.0 {
            return (o[0] < 2.0).then_some(FACE);
        }
        (ray.dir[1] > 0.0 && o[0] < 1.0 && o[2] >= 2.0).then_some(ROOF)
    }
}

const LIGHTS: Lights = Lights { sky: [0.1, 0.2, 0.3], sides: [0.5, 0.25, 1.0, 0.125, 0.75, 0.375] };
const SUN: Light = Light::direction([0.0, 1.0, 0.0], [1.0, 0.5, 0.25], 0.0);
const SURFACE: [f32; 3] = [0.1875, 0.09375, 0.375];

/// `c` kept by exp(-0.02 length) plus the sun's strength times the share `lit` scattered in.
fn seen(c: [f32; 3], length: f64, lit: f64) -> [f64; 3] {
    [0, 1, 2].map(|k| f64::from(c[k]) * (-0.02 * length).exp() + f64::from(SUN.strength[k]) * lit)
}

pub fn answers() -> Vec<Known> {
    let everywhere = [Medium::everywhere(0.02)];
    // Pixel 0: parts of 0.5, middles at z 0.25 to 3.75; those below z 2 (the first four) see
    // the sun: 1 - exp(-0.02 * 2) scattered in. Pixel 1: the whole ray: 1 - exp(-0.02 * 4).
    // Pixel 2: a miss, the sky through 128 of medium, all seen: 1 - exp(-0.02 * 128).
    let all = [seen(SURFACE, 4.0, 1.0 - (-0.04f64).exp()), seen(SURFACE, 4.0, 1.0 - (-0.08f64).exp()), seen(LIGHTS.sky, 128.0, 1.0 - (-2.56f64).exp())];
    // Pixel 1 through a box holding z 1 to 3 only: 2 of medium, all seen.
    let slab = [Medium { lo: [-10.0, -10.0, 1.0], hi: [10.0, 10.0, 3.0], ..Medium::everywhere(0.02) }];
    vec![
        case("a shaft, the open", &[0, 1], &everywhere, all[..2].to_vec()),
        case("the sky", &[2], &everywhere, vec![all[2]]),
        case("a box holding part of the ray", &[1], &slab, vec![seen(SURFACE, 2.0, 1.0 - (-0.04f64).exp())]),
    ]
}

/// The known answer `want` of the pixels `picked` of the look's three (each keeps its own ray)
/// through the media `ms`.
fn case(name: &'static str, picked: &'static [usize], ms: &[Medium], want: Vec<[f64; 3]>) -> Known {
    let colours: Vec<Rgb> = picked.iter().map(|&i| Rgb([SURFACE, SURFACE, LIGHTS.sky][i])).collect();
    let w = colours.len() as u32;
    let cam: camera::Value = Arc::new(Rays(picked.iter().map(|&i| Ray { origin: [0.5 + i as f32, 0.5, 0.0], dir: [0.0, 0.0, 1.0] }).collect()));
    let query: ray_query::Value = Arc::new(ray_query::Kept(Roof));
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
        given(Arc::new(vec![SUN]) as lights::Value),
        given(cam),
        given(query),
        given(Arc::new(ms.to_vec()) as media::Value),
    ];
    Known { name, at: vec![], frames: vec![Frame { inputs, expect: vec![Some(expect)] }] }
}
