//! Known answers, derived by hand: each pixel holds where its camera ray first meets a column
//! cell up to t = 1000, a miss where none. A column at (x, z) fills the cells `[x, y, z]` for
//! `bottom <= y <= top`, each the box `x..x+1, y..y+1, z..z+1`; an axis-aligned ray of unit
//! direction meets a box face at `t = |plane - origin|` along that axis, and the hit's normal
//! points back against the ray on that axis.
//! A hit's place on the face: from it and its ray (`ray_query::placed_along`), as produced.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Rays},
    heightfield::{self, Column, Given},
    ray_query::{self, Hit, Full},
};
use mr_core::known::{Expect, Frame, Known, given};
use crate::edges::camera_data::View;
use mr_core::Ray;

fn case(name: &'static str, screen: View, rays: Vec<Ray>, h: Given, hits: Vec<Hit<Full>>) -> Known {
    let hits = ray_query::placed_along(hits, &rays);
    let cam: camera::Value = Arc::new(Rays(rays));
    let h: heightfield::Value = Arc::new(h);
    let want: Vec<Hit<Full>> = hits;
    let want = crate::edges::ray_query::laid::of(&want);
    Known { name, at: vec![], frames: vec![Frame { inputs: vec![given(cam), given(h), given(screen)], expect: vec![Some(Expect::stored(want))] }] }
}

pub fn answers() -> Vec<Known> {
    let ray = |origin, dir| Ray { origin, dir };
    let down = [0.0, -1.0, 0.0];
    vec![
        // P at (0, 0): y 0..=2, material 3. Q at (2, 0): y 0..=0, material 1.
        case(
            "a top, a gap, the nearer side, beyond t = 1000",
            View { w: 4, h: 1, ..View::EMPTY },
            vec![
                // Down from y = 10 onto P: its top face y = 3 at t = 7.
                ray([0.5, 10.0, 0.5], down),
                // Down at x = 1.5: no column at (1, 0).
                ray([1.5, 10.0, 0.5], down),
                // Along -x at y = 0.5 from x = 5.5: Q's face x = 3 at t = 2.5, before P's at 4.5.
                ray([5.5, 0.5, 0.5], [-1.0, 0.0, 0.0]),
                // Down from y = 1500 onto Q: its face y = 1 at t = 1499 > 1000: a miss.
                ray([2.5, 1500.0, 0.5], down),
            ],
            Given { bounds: ([0, 0], [3, 1]), columns: vec![([0, 0], Column { bottom: 0, top: 2, material: 3 }), ([2, 0], Column { bottom: 0, top: 0, material: 1 })] },
            vec![
                ray_query::axis_hit(7.0, [0, 2, 0], [0, 1, 0], 3),
                Hit::MISS,
                ray_query::axis_hit(2.5, [2, 0, 0], [1, 0, 0], 1),
                Hit::MISS,
            ],
        ),
        // R at (1, 1): y 2..=3, material 5.
        case(
            "a column's side above its bottom",
            View { w: 1, h: 1, ..View::EMPTY },
            // Along +z at y = 2.5: R's cell [1,2,1], face z = 1 at t = 4.
            vec![ray([1.5, 2.5, -3.0], [0.0, 0.0, 1.0])],
            Given { bounds: ([-2, -2], [4, 4]), columns: vec![([1, 1], Column { bottom: 2, top: 3, material: 5 })] },
            vec![ray_query::axis_hit(4.0, [1, 2, 1], [0, 0, -1], 5)],
        ),
        // S at (0, 0): y 3..=4, material 2, floating: the cells y 0..=2 below it are empty.
        case(
            "under a floating column; its side above the bottom",
            View { w: 2, h: 1, ..View::EMPTY },
            vec![
                // Along +x at y = 1.5: under S's bottom (3), nothing met.
                ray([-2.0, 1.5, 0.5], [1.0, 0.0, 0.0]),
                // Along +x at y = 3.5: S's bottom cell [0,3,0], face x = 0 at t = 2.
                ray([-2.0, 3.5, 0.5], [1.0, 0.0, 0.0]),
            ],
            Given { bounds: ([0, 0], [1, 1]), columns: vec![([0, 0], Column { bottom: 3, top: 4, material: 2 })] },
            vec![Hit::MISS, ray_query::axis_hit(2.0, [0, 3, 0], [-1, 0, 0], 2)],
        ),
    ]
}
