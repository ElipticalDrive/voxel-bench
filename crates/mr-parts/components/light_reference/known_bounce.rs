//! Known answers, derived by hand from a look given here (not any world's): the sun straight
//! along -z, its strength (0.5, 0.25, 1); a query answering only bounce rays (t up to 8; and
//! occlusion rays, t up to 2, so that a surface dimmed beside its bounce shows) from points at x < 1, each with a hit at t = 0 in cell (0, 0, 3), so the bounce brings the same
//! whatever direction is drawn, in every frame, and its hit point is where the bounce leaves.
//! Factors are powers of two and their sums, so every product is exact.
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

/// Meets bounce and occlusion rays from points at x < 1 at once, in cell (0, 0, 3).
struct Floor;

const FLOOR: Hit<Full> = ray_query::axis_hit(0.0, [0, 0, 3], [0, 0, 0], 1);

impl RayQuery<Full> for Floor {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<Full>> {
        (ray.origin[0] < 1.0 && tmax <= 8.0).then_some(FLOOR)
    }
}

const LIGHTS: Lights = Lights { sky: [0.5, 0.25, 0.125], sides: [0.5, 0.25, 1.0, 0.125, 0.75, 0.375] };
const SUN: Light = Light::direction([0.0, 0.0, -1.0], [0.5, 0.25, 1.0], 0.0);
const ONE: Rgb = Rgb([0.5, 0.25, 1.0]);

/// Pixel `i` looks along +z from (0.5 + i, 0.5, 0); three frames alike.
fn case(name: &'static str, hits: Vec<Hit<Full>>, colours_out: Vec<impl Into<Rgb>>) -> Known {
    let colours_out: Vec<Rgb> = colours_out.into_iter().map(Into::into).collect();
    let w = hits.len() as u32;
    let cam: camera::Value = Arc::new(Rays((0..w).map(|i| Ray { origin: [0.5 + i as f32, 0.5, 0.0], dir: [0.0, 0.0, 1.0] }).collect()));
    let query: ray_query::Value = Arc::new(ray_query::Kept(Floor));
    let hits: Vec<Hit<Full>> = hits;
    let hits = crate::edges::ray_query::laid::of(&hits);
    let list: materials::Value = Arc::new(vec![Material { colour: *ONE }]);
    let want: field::Value<Rgb> = Arc::new(Field { values: colours_out });
    let frame = || Frame {
        inputs: vec![
            given(hits.clone()),
            given(View { w, h: 1, ..View::EMPTY }),
            given(list.clone()),
            given(LIGHTS),
            given(Arc::new(vec![SUN]) as lights::Value),
            given(cam.clone()),
            given(query.clone()),
            given(Arc::new(Textures::default()) as pictures::Value),
            None,
            given(Arc::new(vec![]) as transmission::Value),
        ],
        expect: vec![Some(Expect::stored(want.clone()))],
    };
    Known { name, at: vec![], frames: vec![frame(), frame(), frame()] }
}

pub fn answers() -> Vec<Known> {
    let facing_sun = ray_query::axis_hit(4.0, [0, 0, 4], [0, 0, -1], 1);
    vec![
        // A face looking at the sun (-z) at z 4: lit, ONE times its side's 0.375 plus ONE times
        // the strength (the shadow ray meets nothing). At x 0.5 the bounce leaves from z
        // 4 - 1/1024 and meets cell (0, 0, 3) there, nearest its upper z bound: oriented +z,
        // its side's 0.75, no direct light (n . toward = -1); it brings ONE times 0.75, added
        // times ONE. At x 1.5 the bounce meets nothing and brings the sky. Pixel 2: a miss.
        case(
            "a bounce meeting a face, one meeting nothing, the sky",
            vec![facing_sun, facing_sun, Hit::MISS],
            vec![
                [0.1875 + 0.25 + 0.1875, 0.09375 + 0.0625 + 0.046875, 0.375 + 1.0 + 0.75],
                [0.1875 + 0.25 + 0.25, 0.09375 + 0.0625 + 0.0625, 0.375 + 1.0 + 0.125],
                [0.5, 0.25, 0.125],
            ],
        ),
        // No orientation: lit as facing +y (1), no direct light; the bounce, not turned, leaves
        // from z 4 itself, on the cell's upper z bound: +z, bringing ONE times 0.75.
        case(
            "no orientation",
            vec![ray_query::axis_hit(4.0, [0, 0, 4], [0, 0, 0], 1)],
            vec![[0.5 + 0.1875, 0.25 + 0.046875, 1.0 + 0.75]],
        ),
    ]
}
