//! Known answers, derived by hand: each pixel holds what the query answers along the camera's
//! ray through it, asked up to t = 1000, a miss where it answers nothing.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Rays},
    field::{self, Field},
    ray_query::{self, Hit, Orientation, RayQuery},
};
use mr_core::known::{Expect, Frame, Known, given};
use crate::edges::camera_data::View;
use mr_core::Ray;

/// A query knowing two things: along +z a cell at t = 4, along +x one at t = 2000; nothing else.
struct Two;

const NEAR: Hit<Orientation> = ray_query::axis_hit(4.0, [0, 0, 4], [0, 0, -1], 1);
const FAR: Hit<Orientation> = ray_query::axis_hit(2000.0, [2000, 0, 0], [-1, 0, 0], 2);

impl RayQuery<Orientation> for Two {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<Orientation>> {
        match ray.dir {
            [0.0, 0.0, 1.0] if NEAR.t <= tmax => Some(NEAR),
            [1.0, 0.0, 0.0] if FAR.t <= tmax => Some(FAR),
            _ => None,
        }
    }
}

fn case(name: &'static str, screen: View, dirs: Vec<[f32; 3]>, hits: Vec<Hit<Orientation>>) -> Known {
    let cam: camera::Value = Arc::new(Rays(dirs.into_iter().map(|dir| Ray { origin: [0.5, 0.5, 0.0], dir }).collect()));
    let query: ray_query::Value<Orientation> = Arc::new(Two);
    let want: field::Value<Hit<Orientation>> = Arc::new(Field { values: hits });
    Known { name, frames: vec![Frame { inputs: vec![given(cam), given(query), given(screen)], expect: vec![Some(Expect::stored(want))] }] }
}

pub fn answers() -> Vec<Known> {
    vec![
        // Pixel 0 along +z: the near cell (4 <= 1000). Pixel 1 along -z: nothing. Pixel 2 along
        // +x: the far cell lies beyond 1000, so a miss.
        case("a hit, a miss, beyond t = 1000", View { w: 3, h: 1, ..View::EMPTY }, vec![[0.0, 0.0, 1.0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]], vec![NEAR, Hit::MISS, Hit::MISS]),
        // Two rows of one pixel: the top along +x (a miss), the bottom along +z (the near cell).
        case("rows in order", View { w: 1, h: 2, ..View::EMPTY }, vec![[1.0, 0.0, 0.0], [0.0, 0.0, 1.0]], vec![Hit::MISS, NEAR]),
    ]
}
