//! Known answers, derived by hand from a look given here (not any world's), with the default 4
//! occlusion rays: the sun straight along -z, its strength (0.5, 0.25, 1); a query answering
//! only short rays (t up to 2) heading +x and -z from points at x < 1, so of a face's four
//! turned diagonals those pointing that way are occluded and the shadow ray (along -z, x 0) is
//! free. Factors are powers of two and their sums, so every product is exact.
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

/// Occludes short rays heading +x and -z from points at x < 1.
struct Wall;

const WALL: Hit<Full> = ray_query::axis_hit(1.0, [1, 0, 3], [-1, 0, 0], 1);

impl RayQuery<Full> for Wall {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<Full>> {
        (ray.dir[0] > 0.0 && ray.dir[2] < 0.0 && ray.origin[0] < 1.0 && tmax <= 2.0).then_some(WALL)
    }
}

const LIGHTS: Lights = Lights { sky: [0.1, 0.2, 0.3], sides: [0.5, 0.25, 1.0, 0.125, 0.75, 0.375] };
const SUN: Light = Light::direction([0.0, 0.0, -1.0], [0.5, 0.25, 1.0], 0.0);
const ONE: Rgb = Rgb([0.5, 0.25, 1.0]);

/// Pixel `i` looks along +z from (0.5 + i, 0.5, 0).
fn case(name: &'static str, hits: Vec<Hit<Full>>, colours_out: Vec<impl Into<Rgb>>) -> Known {
    let colours_out: Vec<Rgb> = colours_out.into_iter().map(Into::into).collect();
    let w = hits.len() as u32;
    let cam: camera::Value = Arc::new(Rays((0..w).map(|i| Ray { origin: [0.5 + i as f32, 0.5, 0.0], dir: [0.0, 0.0, 1.0] }).collect()));
    let query: ray_query::Value = Arc::new(ray_query::Kept(Wall));
    let hits: Vec<Hit<Full>> = hits;
    let hits = crate::edges::ray_query::laid::of(&hits);
    let list: materials::Value = Arc::new(vec![Material { colour: *ONE }]);
    let want: field::Value<Rgb> = Arc::new(Field { values: colours_out });
    let inputs = vec![given(hits), given(View { w, h: 1, ..View::EMPTY }), given(list), given(LIGHTS), given(Arc::new(vec![SUN]) as lights::Value), given(cam), given(query), given(Arc::new(Textures::default()) as pictures::Value), None, given(Arc::new(vec![]) as transmission::Value)];
    Known { name, at: vec![], frames: vec![Frame { inputs, expect: vec![Some(Expect::stored(want))] }] }
}

pub fn answers() -> Vec<Known> {
    let facing_sun = ray_query::axis_hit(4.0, [0, 0, 4], [0, 0, -1], 1);
    vec![
        // A face looking at the sun (-z): diagonals 0-3 turned to its side are (-1,-1,-1),
        // (1,-1,-1), (-1,1,-1), (1,1,-1); at x 0.5 two head +x, so the share is 1/2: ambient
        // ONE times 0.375 times 0.5, plus ONE times the strength. At x 1.5 nothing is occluded.
        // Pixel 2: a miss, the sky.
        case(
            "half occluded, open, the sky",
            vec![facing_sun, facing_sun, Hit::MISS],
            vec![[0.09375 + 0.25, 0.046875 + 0.0625, 0.1875 + 1.0], [0.1875 + 0.25, 0.09375 + 0.0625, 0.375 + 1.0], [0.1, 0.2, 0.3]],
        ),
        // At x 0.5, facing +y: the turned diagonals (1,1,1), (-1,1,1), (-1,1,-1), (1,1,-1); one
        // heads +x and -z, the share 3/4, no direct light (n . toward = 0): ONE times 1 times
        // 0.75. No orientation: unoccluded, as facing +y: ONE.
        case(
            "a quarter occluded, no orientation",
            vec![ray_query::axis_hit(4.0, [0, 0, 4], [0, 1, 0], 1), ray_query::axis_hit(4.0, [0, 0, 4], [0, 0, 0], 1)],
            vec![[0.375, 0.1875, 0.75], ONE.into()],
        ),
    ]
}
