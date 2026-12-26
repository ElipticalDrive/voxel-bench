//! Known answers, derived by hand: each pixel holds what the query answers along the camera's
//! ray through it, asked up to t = 1000, a miss where it answers nothing; a hit holds the place
//! on the face where the ray met it.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Rays},
    ray_query::{self, Hit, Full, RayQuery},
};
use mr_core::known::{Expect, Frame, Known, given};
use crate::edges::camera_data::View;
use mr_core::Ray;

/// A query knowing two things: along +z a cell at t = 4, along +x one at t = 2000; nothing else.
struct Two;

const NEAR: Hit<Full> = ray_query::axis_hit(4.0, [0, 0, 4], [0, 0, -1], 1);
const FAR: Hit<Full> = ray_query::axis_hit(2000.0, [2000, 0, 0], [-1, 0, 0], 2);

impl RayQuery<Full> for Two {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<Full>> {
        match ray.dir {
            [0.0, 0.0, 1.0] if NEAR.t <= tmax => Some(NEAR),
            [1.0, 0.0, 0.0] if FAR.t <= tmax => Some(FAR),
            _ => None,
        }
    }
}

fn case(name: &'static str, screen: View, dirs: Vec<[f32; 3]>, hits: Vec<Hit<Full>>) -> Known {
    let cam: camera::Value = Arc::new(Rays(dirs.into_iter().map(|dir| Ray { origin: [0.5, 0.5, 0.0], dir }).collect()));
    let query: ray_query::Value = Arc::new(ray_query::Kept(Two));
    // The near cell's place on its -z side, met at (0.5, 0.5, 4): u = 1 - x, v = 1 - y; its ray
    // along +z.
    let placed = |h: Hit<Full>| {
        if h == NEAR { h.with::<ray_query::Place>(|| [0.5, 0.5]).with::<ray_query::Direction>(|| [0.0, 0.0, 1.0]) } else { h }
    };
    let want: Vec<Hit<Full>> = hits.into_iter().map(placed).collect();
    let want = crate::edges::ray_query::laid::of(&want);
    Known { name, at: vec![], frames: vec![Frame { inputs: vec![given(cam), given(query), given(screen)], expect: vec![Some(Expect::stored(want))] }] }
}

pub fn answers() -> Vec<Known> {
    let hits = vec![
        // Pixel 0 along +z: the near cell (4 <= 1000). Pixel 1 along -z: nothing. Pixel 2 along
        // +x: the far cell lies beyond 1000, so a miss.
        case("a hit, a miss, beyond t = 1000", View { w: 3, h: 1, ..View::EMPTY }, vec![[0.0, 0.0, 1.0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]], vec![NEAR, Hit::MISS, Hit::MISS]),
        // Two rows of one pixel: the top along +x (a miss), the bottom along +z (the near cell).
        case("rows in order", View { w: 1, h: 2, ..View::EMPTY }, vec![[1.0, 0.0, 0.0], [0.0, 0.0, 1.0]], vec![Hit::MISS, NEAR]),
    ];
    let edges = ray_query::beside::worked::edges().into_iter().map(|a| {
        let inputs = vec![given(Arc::new(Rays(vec![a.ray])) as camera::Value), given(a.query), given(View { w: 1, h: 1, ..View::EMPTY })];
        Known { name: a.name, at: a.at, frames: vec![Frame { inputs, expect: vec![Some(Expect::stored(ray_query::laid::of(&[a.hit])))] }] }
    });
    hits.into_iter().chain(edges).collect()
}
