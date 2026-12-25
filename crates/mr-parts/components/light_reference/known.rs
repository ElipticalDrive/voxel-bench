//! Known answers, derived by hand from a look given here (not any world's): the sun straight
//! along -z, its strength (0.5, 0.25, 1); a query answering only rays going towards -z from x < 1
//! and z between 3.99 and 4 (a hit point at t = 4 moved 1/1024 back along -z), so every ray
//! towards the disc from there is blocked and every one from elsewhere free. Factors are
//! powers of two and their sums, so every product is exact. A bounce ray (reaching t = 8)
//! meets nothing, so with bounces every surface gains ONE times the sky: (0.0625, 0.0625, 0.5).
use std::sync::Arc;

use crate::edges::{
    camera::{self, Rays},
    camera_data::View,
    field::{self, Field},
    the_world::lighting::sky::Lights,
    the_world::materials::{self, Material, pictures::{self, Textures}, transmission},
    ray_query::{self, Full, Hit, RayQuery},
    the_world::lighting::lights::{self, Light},
};
use mr_core::known::{Expect, Frame, Known, given};
use mr_core::Ray;
use crate::image::Rgb;

/// Blocks the rays towards the sun from hit points near x 0.5, z 4.
struct Blocker;

const BLOCK: Hit<Full> = ray_query::axis_hit(2.0, [0, 0, 1], [0, 0, 1], 1);

impl RayQuery<Full> for Blocker {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<Full>> {
        let o = ray.origin;
        (tmax > 8.0 && ray.dir[2] < 0.0 && o[0] < 1.0 && o[2] > 3.99 && o[2] < 4.0).then_some(BLOCK)
    }
}

const LIGHTS: Lights = Lights { sky: [0.125, 0.25, 0.5], sides: [0.5, 0.25, 1.0, 0.125, 0.75, 0.375] };
const SUN: Light = Light::direction([0.0, 0.0, -1.0], [0.5, 0.25, 1.0], 0.0);
const ONE: Rgb = Rgb([0.5, 0.25, 1.0]);

/// Pixel `i` looks along +z from (0.5 + i, 0.5, 0); `colours_out` without bounces, each
/// surface's gaining the sky's part where `bounces`.
fn case(name: &'static str, bounces: bool, hits: Vec<Hit<Full>>, colours_out: Vec<impl Into<Rgb>>) -> Known {
    let gains = |h: &Hit<Full>| if bounces && h.material != 0 { [0.0625, 0.0625, 0.5] } else { [0.0; 3] };
    let colours_out = hits.iter().map(gains).zip(colours_out.into_iter().map(Into::into)).map(|(g, c): (_, Rgb)| Rgb([0, 1, 2].map(|k| c[k] + g[k]))).collect();
    let w = hits.len() as u32;
    let cam: camera::Value = Arc::new(Rays((0..w).map(|i| Ray { origin: [0.5 + i as f32, 0.5, 0.0], dir: [0.0, 0.0, 1.0] }).collect()));
    let query: ray_query::Value = Arc::new(ray_query::Kept(Blocker));
    let hits: Vec<Hit<Full>> = hits;
    let hits = crate::edges::ray_query::laid::of(&hits);
    let list: materials::Value = Arc::new(vec![Material { colour: *ONE }]);
    let want: field::Value<Rgb> = Arc::new(Field { values: colours_out });
    let inputs = vec![given(hits), given(View { w, h: 1, ..View::EMPTY }), given(list), given(LIGHTS), given(Arc::new(vec![SUN]) as lights::Value), given(cam), given(query), given(Arc::new(Textures::default()) as pictures::Value), None, given(Arc::new(vec![]) as transmission::Value)];
    Known { name, at: vec![], frames: vec![Frame { inputs, expect: vec![Some(Expect::stored(want))] }] }
}

/// The answers of a node made with bounces, or without.
pub fn answers(bounces: bool) -> Vec<Known> {
    let facing_sun = ray_query::axis_hit(4.0, [0, 0, 4], [0, 0, -1], 1);
    vec![
        // Pixel 0: the face looks at the sun (n . toward = 1) but every ray to the disc is
        // blocked: ambient only, ONE times -z's light 0.375. Pixel 1: the same face at x 1.5,
        // the whole disc seen: ambient plus ONE times the strength. Pixel 2: a miss, the sky.
        case(
            "shadowed, lit, the sky",
            bounces,
            vec![facing_sun, facing_sun, Hit::MISS],
            vec![[0.1875, 0.09375, 0.375], [0.1875 + 0.25, 0.09375 + 0.0625, 0.375 + 1.0], LIGHTS.sky],
        ),
        // Faces not looking at the sun get no direct light: facing +y (n . toward = 0) ONE
        // times 1; facing +z (-1) ONE times 0.75; no orientation, as facing +y.
        case(
            "faces turned from the sun",
            bounces,
            vec![ray_query::axis_hit(4.0, [0, 0, 4], [0, 1, 0], 1), ray_query::axis_hit(4.0, [0, 0, 4], [0, 0, 1], 1), ray_query::axis_hit(4.0, [0, 0, 4], [0, 0, 0], 1)],
            vec![ONE, Rgb([0.375, 0.1875, 0.75]), ONE],
        ),
    ]
}
