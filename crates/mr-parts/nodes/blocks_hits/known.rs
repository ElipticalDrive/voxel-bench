//! Known answers, derived by hand: each pixel holds the nearest box its camera ray enters from
//! outside up to t = 1000, with the cell and face entered, a miss where none. A box of cells
//! from `cell` of `extent` fills the interval `cell .. cell + extent` along each axis; a ray of
//! unit direction along an axis enters it through the plane at the near end, `t = |plane -
//! origin|`, into the cell that plane's face belongs to.
//! A hit's place on the face: from it and its ray (`ray_query::placed_along`), as produced.
use std::sync::Arc;

use crate::edges::{
    blocks::{self, Block},
    camera::{self, Rays},
    camera_data::View,
    ray_query::{self, Full, Hit},
};
use mr_core::Ray;
use mr_core::known::{Expect, Frame, Known, given};

fn case(name: &'static str, screen: View, rays: Vec<Ray>, set: Vec<Block>, hits: Vec<Hit<Full>>) -> Known {
    let hits = ray_query::placed_along(hits, &rays);
    let cam: camera::Value = Arc::new(Rays(rays));
    let set: blocks::Value = Arc::new(set);
    let want: Vec<Hit<Full>> = hits;
    let want = crate::edges::ray_query::laid::of(&want);
    Known { name, at: vec![], frames: vec![Frame { inputs: vec![given(cam), given(set), given(screen)], expect: vec![Some(Expect::stored(want))] }] }
}

/// One ray, asked at the settings `at` of the component's knobs.
pub(crate) fn one(name: &'static str, at: Vec<(&'static str, &'static str)>, ray: Ray, set: Vec<Block>, hit: Hit<Full>) -> Known {
    Known { at, ..case(name, View { w: 1, h: 1, ..View::EMPTY }, vec![ray], set, vec![hit]) }
}

pub(crate) fn answers() -> Vec<Known> {
    let block = |cell, extent, material| Block { cell, extent, material };
    let ray = |origin, dir| Ray { origin, dir };
    vec![
        // B1 cells [0,0,2] .. [1,0,3]: x 0..2, y 0..1, z 2..4 (material 1).
        case(
            "entered through the near side, from inside a miss",
            View { w: 5, h: 1, ..View::EMPTY },
            vec![
                // From z = -1 along +z at x = 1.5: the plane z = 2 at t = 3, the cell [1,0,2].
                ray([1.5, 0.5, -1.0], [0.0, 0.0, 1.0]),
                // From z = 10 along -z at x = 0.5: the plane z = 4 at t = 6, the cell [0,0,3].
                ray([0.5, 0.5, 10.0], [0.0, 0.0, -1.0]),
                // From x = -3 along +x at z = 3.5: the plane x = 0 at t = 3, the cell [0,0,3].
                ray([-3.0, 0.5, 3.5], [1.0, 0.0, 0.0]),
                // From inside the box, along +z: it leaves, nothing is entered.
                ray([0.5, 0.5, 2.5], [0.0, 0.0, 1.0]),
                // Beside the box (x = 5.5): a miss.
                ray([5.5, 0.5, -1.0], [0.0, 0.0, 1.0]),
            ],
            vec![block([0, 0, 2], [2, 1, 2], 1)],
            vec![
                ray_query::axis_hit(3.0, [1, 0, 2], [0, 0, -1], 1),
                ray_query::axis_hit(6.0, [0, 0, 3], [0, 0, 1], 1),
                ray_query::axis_hit(3.0, [0, 0, 3], [-1, 0, 0], 1),
                Hit::MISS,
                Hit::MISS,
            ],
        ),
        // C1 cell [0,0,0] (material 1), C2 cell [0,0,5] (material 2), C3 cell [1,0,0] (3).
        case(
            "the nearer of two; a tie on the line between cells goes to the lesser",
            View { w: 3, h: 1, ..View::EMPTY },
            vec![
                // From z = -1 along +z at x = 0.5: C1 at t = 1 (C2 at t = 6).
                ray([0.5, 0.5, -1.0], [0.0, 0.0, 1.0]),
                // From z = 10 along -z at x = 0.5: C2's plane z = 6 at t = 4 (C1 behind it).
                ray([0.5, 0.5, 10.0], [0.0, 0.0, -1.0]),
                // From z = -1 along +z at x = 1: the line between C1 and C3, both entered at
                // t = 1: C1, the lesser cell, though C3 is listed first.
                ray([1.0, 0.5, -1.0], [0.0, 0.0, 1.0]),
            ],
            vec![block([1, 0, 0], [1, 1, 1], 3), block([0, 0, 5], [1, 1, 1], 2), block([0, 0, 0], [1, 1, 1], 1)],
            vec![
                ray_query::axis_hit(1.0, [0, 0, 0], [0, 0, -1], 1),
                ray_query::axis_hit(4.0, [0, 0, 5], [0, 0, 1], 2),
                ray_query::axis_hit(1.0, [0, 0, 0], [0, 0, -1], 1),
            ],
        ),
    ]
}
