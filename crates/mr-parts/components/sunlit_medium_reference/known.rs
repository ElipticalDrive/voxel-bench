//! Known answers, derived by hand from a look given here (not any world's), at the knobs'
//! defaults (density 0.02, 8 parts): the sun straight up (+y), its strength (1, 0.5, 0.25);
//! pixel i looks along +z from (0.5 + i, 0.5, 0); a query answering only rays going up from
//! x < 1 and z >= 2 (a roof over the far half of pixel 0's ray). A face at t = 4 facing -z
//! (n . toward = 0: no direct light) shows the material (0.5, 0.25, 1) times -z's light 0.375.
//! The medium's closed forms in f64, each pixel within 1e-6.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Rays},
    camera_data::View,
    field::{self, Field},
    the_world::lighting::sky::Lights,
    the_world::materials::{self, Material, pictures::{self, Textures}},
    ray_query::{self, Full, Hit, RayQuery},
    the_world::lighting::lights::{self, Light},
};
use mr_core::known::{Expect, Frame, Known, given};
use mr_core::Ray;
use crate::image::Rgb;

/// Answers the rays going up from x < 1, z >= 2.
struct Roof;

const ROOF: Hit<Full> = ray_query::axis_hit(2.0, [0, 3, 2], [0, -1, 0], 1);

impl RayQuery<Full> for Roof {
    fn cast(&self, ray: &Ray, _: f32) -> Option<Hit<Full>> {
        let o = ray.origin;
        (ray.dir[1] > 0.0 && o[0] < 1.0 && o[2] >= 2.0).then_some(ROOF)
    }
}

const LIGHTS: Lights = Lights { sky: [0.1, 0.2, 0.3], sides: [0.5, 0.25, 1.0, 0.125, 0.75, 0.375] };
const SUN: Light = Light::direction([0.0, 1.0, 0.0], [1.0, 0.5, 0.25], 0.0);

/// `c` kept by exp(-0.02 length) plus the sun's strength times the share `lit` scattered in.
fn seen(c: Rgb, length: f64, lit: f64) -> [f64; 3] {
    [0, 1, 2].map(|k| f64::from(c[k]) * (-0.02 * length).exp() + f64::from(SUN.strength[k]) * lit)
}

pub fn answers() -> Vec<Known> {
    vec![case("a shaft, the open", &[0, 1]), case("the sky", &[2])]
}

/// The known answer of the pixels `picked` of the look's three (each keeps its own ray).
fn case(name: &'static str, picked: &'static [usize]) -> Known {
    let face = ray_query::axis_hit(4.0, [0, 0, 4], [0, 0, -1], 1);
    let hits: Vec<Hit<Full>> = picked.iter().map(|&i| [face, face, Hit::MISS][i]).collect();
    let w = hits.len() as u32;
    let cam: camera::Value = Arc::new(Rays(picked.iter().map(|&i| Ray { origin: [0.5 + i as f32, 0.5, 0.0], dir: [0.0, 0.0, 1.0] }).collect()));
    let query: ray_query::Value<Full> = Arc::new(Roof);
    let list: materials::Value = Arc::new(vec![Material { colour: [0.5, 0.25, 1.0] }]);
    let surface = [0.1875, 0.09375, 0.375];
    // Pixel 0: parts of 0.5, middles at z 0.25 to 3.75; those below z 2 (the first four) see
    // the sun: 1 - exp(-0.02 * 2) scattered in. Pixel 1: the whole ray: 1 - exp(-0.02 * 4).
    // Pixel 2: a miss, the sky through 128 of medium, all seen: 1 - exp(-0.02 * 128).
    let all = [seen(Rgb(surface), 4.0, 1.0 - (-0.04f64).exp()), seen(Rgb(surface), 4.0, 1.0 - (-0.08f64).exp()), seen(Rgb(LIGHTS.sky), 128.0, 1.0 - (-2.56f64).exp())];
    let want: Vec<[f64; 3]> = picked.iter().map(|&i| all[i]).collect();
    let expect = Expect::asked(move |got: &field::Value<Rgb>| {
        let far = |i: usize| (0..3).any(|k| (f64::from(got.values[i][k]) - want[i][k]).abs() >= 1.0e-6);
        if got.values.len() != want.len() {
            return vec![format!("{} pixels, not {}", got.values.len(), want.len())];
        }
        (0..want.len()).filter(|&i| far(i)).map(|i| format!("pixel {i}: {:?}, not {:?} within 1e-6", got.values[i], want[i])).collect()
    });
    let hits: field::Value<Hit<Full>> = Arc::new(Field { values: hits });
    let inputs = vec![given(hits), given(View { w, h: 1, ..View::EMPTY }), given(list), given(LIGHTS), given(Arc::new(vec![SUN]) as lights::Value), given(cam), given(query), given(Arc::new(Textures::default()) as pictures::Value)];
    Known { name, frames: vec![Frame { inputs, expect: vec![Some(expect)] }] }
}
