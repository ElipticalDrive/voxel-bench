//! Known answers, derived by hand from a query given here (not any world's), with the default 4
//! occlusion rays: it answers only short rays (t up to 2) heading +x and -z from points at x < 1,
//! so of a face's four turned diagonals those pointing that way are occluded; or every short ray.
use std::sync::Arc;

use crate::edges::{camera_data::View, ray_query::{self, Full, Hit, RayQuery}, sky_openness::Value};
use mr_core::Ray;
use mr_core::known::{Expect, Frame, Known, given};

/// Occludes short rays: heading +x and -z from points at x < 1, or everywhere.
struct Wall {
    everywhere: bool,
}

const WALL: Hit<Full> = ray_query::axis_hit(1.0, [1, 0, 3], [-1, 0, 0], 1);

impl RayQuery<Full> for Wall {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<Full>> {
        let heading = ray.dir[0] > 0.0 && ray.dir[2] < 0.0 && ray.origin[0] < 1.0;
        ((self.everywhere || heading) && tmax <= 2.0).then_some(WALL)
    }
}

/// A look through `wall`, asked at each point, its surface facing so: how open the sky is there.
fn look(name: &'static str, wall: Wall, asked: [([f32; 3], [f32; 3], f32); 4]) -> Known {
    let expect = Expect::asked(move |v: &Value| {
        let wrong = |&(p, n, want): &([f32; 3], [f32; 3], f32)| {
            let got = v.open(p, n, [3, 5]);
            (got != want).then(|| format!("at {p:?} facing {n:?}: {got}, expected {want}"))
        };
        asked.iter().filter_map(wrong).collect()
    });
    let inputs = vec![given(View::EMPTY), given(Arc::new(ray_query::Kept(wall)) as ray_query::Value)];
    Known { name, at: vec![], frames: vec![Frame { inputs, expect: vec![Some(expect)] }] }
}

pub fn answers() -> Vec<Known> {
    let (near, far) = ([0.5, 0.5, 4.0], [1.5, 0.5, 4.0]);
    let (back, up, none) = ([0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [0.0; 3]);
    // Facing -z: diagonals 0-3 turned to its side are (-1,-1,-1), (1,-1,-1), (-1,1,-1),
    // (1,1,-1); at x 0.5 two head +x. At x 1.5 nothing is occluded. Facing +y: (1,1,1),
    // (-1,1,1), (-1,1,-1), (1,1,-1); one heads +x and -z.
    let wall = [(near, back, 0.5), (far, back, 1.0), (near, up, 0.75), (near, none, 1.0)];
    let closed = [(near, back, 0.0), (far, back, 0.0), (near, up, 0.0), (near, none, 1.0)];
    vec![
        look("half, a quarter and nothing occluded, no orientation", Wall { everywhere: false }, wall),
        look("everything occluded, no orientation", Wall { everywhere: true }, closed),
    ]
}
