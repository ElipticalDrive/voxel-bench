//! Known answers, derived by hand. A column at (x, z) fills the cells `[x, y, z]` for
//! `bottom <= y <= top`, each the box `x..x+1, y..y+1, z..z+1`; an axis-aligned ray of unit
//! direction meets a box face at `t = |plane - origin|` along that axis, and the hit's normal
//! points back against the ray on that axis.
use std::sync::Arc;

use crate::edges::{
    heightfield::{self, Column, Given},
    ray_query::{self, Hit, Full},
};
use mr_core::Ray;
use mr_core::known::{Frame, Known, given};

fn ray(origin: [f32; 3], dir: [f32; 3]) -> Ray {
    Ray { origin, dir }
}

fn case(name: &'static str, h: Given, asked: Vec<(Ray, f32, Option<Hit<Full>>)>) -> Known {
    let h: heightfield::Value = Arc::new(h);
    Known { name, at: vec![], frames: vec![Frame { inputs: vec![given(h)], expect: vec![Some(ray_query::answers(asked))] }] }
}

pub fn answers() -> Vec<Known> {
    // The modes of its corner cases, as every walk reference decides them.
    let modes = ray_query::worked::answers(|cells| {
        let column = |&([x, y, z], material): &([i32; 3], u16)| ([x, z], Column { bottom: y, top: y, material });
        let h: heightfield::Value = Arc::new(Given { bounds: ([-1; 2], [4; 2]), columns: cells.iter().map(column).collect() });
        given(h)
    });
    own().into_iter().chain(modes).collect()
}

/// The answers at the default of every case.
fn own() -> Vec<Known> {
    let down = [0.0, -1.0, 0.0];
    vec![
        // P at (0, 0): y 0..=2, material 3. Q at (2, 0): y 0..=0, material 1.
        case(
            "tops, a gap, a column's side, the nearer of two",
            Given { bounds: ([0, 0], [3, 1]), columns: vec![([0, 0], Column { bottom: 0, top: 2, material: 3 }), ([2, 0], Column { bottom: 0, top: 0, material: 1 })] },
            vec![
                // Down from y = 10 onto P: its top cell's face y = 3 at t = 7.
                (ray([0.5, 10.0, 0.5], down), 100.0, Some(ray_query::axis_hit(7.0, [0, 2, 0], [0, 1, 0], 3))),
                // Down at x = 1.5: no column at (1, 0).
                (ray([1.5, 10.0, 0.5], down), 100.0, None),
                // Down onto Q: its face y = 1 at t = 9.
                (ray([2.5, 10.0, 0.5], down), 100.0, Some(ray_query::axis_hit(9.0, [2, 0, 0], [0, 1, 0], 1))),
                // Along +x at y = 1.5: P's middle cell, face x = 0 at t = 2.
                (ray([-2.0, 1.5, 0.5], [1.0, 0.0, 0.0]), 100.0, Some(ray_query::axis_hit(2.0, [0, 1, 0], [-1, 0, 0], 3))),
                // Along -x at y = 0.5 from x = 5.5: Q's face x = 3 at t = 2.5, before P's x = 1 at 4.5.
                (ray([5.5, 0.5, 0.5], [-1.0, 0.0, 0.0]), 100.0, Some(ray_query::axis_hit(2.5, [2, 0, 0], [1, 0, 0], 1))),
            ],
        ),
        // R at (1, 1): y 2..=3, material 5; the bounds larger than needed.
        case(
            "below a column's bottom is empty",
            Given { bounds: ([-2, -2], [4, 4]), columns: vec![([1, 1], Column { bottom: 2, top: 3, material: 5 })] },
            vec![
                // Along +z at y = 0.5: under R's bottom.
                (ray([1.5, 0.5, -3.0], [0.0, 0.0, 1.0]), 100.0, None),
                // Along +z at y = 2.5: R's cell [1,2,1], face z = 1 at t = 4.
                (ray([1.5, 2.5, -3.0], [0.0, 0.0, 1.0]), 100.0, Some(ray_query::axis_hit(4.0, [1, 2, 1], [0, 0, -1], 5))),
                // Down from y = 10: R's top cell [1,3,1], face y = 4 at t = 6.
                (ray([1.5, 10.0, 1.5], down), 100.0, Some(ray_query::axis_hit(6.0, [1, 3, 1], [0, 1, 0], 5))),
            ],
        ),
    ]
}
