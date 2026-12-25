//! Known answers, derived by hand. A cell `[x, y, z]` is the box `x..x+1, y..y+1, z..z+1`; an
//! axis-aligned ray of unit direction meets a box face at `t = |plane - origin|` along that
//! axis, and the hit's normal points back against the ray on that axis.
use std::sync::Arc;

use crate::edges::{
    ray_query::{self, Hit, Full},
    voxel_volume::{self, Given},
};
use mr_core::Ray;
use mr_core::known::{Frame, Known, given};

fn ray(origin: [f32; 3], dir: [f32; 3]) -> Ray {
    Ray { origin, dir }
}

fn case(name: &'static str, volume: Given, asked: Vec<(Ray, f32, Option<Hit<Full>>)>) -> Known {
    let volume: voxel_volume::Value = Arc::new(volume);
    Known { name, at: vec![], frames: vec![Frame { inputs: vec![given(volume)], expect: vec![Some(ray_query::answers(asked))] }] }
}

pub fn answers() -> Vec<Known> {
    // The modes of its corner cases, as every walk reference decides them.
    let modes = ray_query::worked::answers(|cells| {
        let volume: voxel_volume::Value = Arc::new(Given { bounds: ([-1; 3], [4; 3]), cells: cells.to_vec() });
        given(volume)
    });
    own().into_iter().chain(modes).collect()
}

/// The answers at the default of every case.
fn own() -> Vec<Known> {
    vec![
        // Cells A [0,0,0] (material 1) and B [0,0,3] (material 2) on the z axis at x, y 0..1.
        case(
            "the nearer of two cells; a miss; beyond tmax",
            Given { bounds: ([0, 0, 0], [1, 1, 4]), cells: vec![([0, 0, 0], 1), ([0, 0, 3], 2)] },
            vec![
                // From z = -2 along +z: A's face z = 0 at t = 2, before B's z = 3 at t = 5.
                (ray([0.5, 0.5, -2.0], [0.0, 0.0, 1.0]), 100.0, Some(ray_query::axis_hit(2.0, [0, 0, 0], [0, 0, -1], 1))),
                // From z = 10 along -z: B's top face z = 4 at t = 6, before A.
                (ray([0.5, 0.5, 10.0], [0.0, 0.0, -1.0]), 100.0, Some(ray_query::axis_hit(6.0, [0, 0, 3], [0, 0, 1], 2))),
                // At x = 5.5 no cell is on the line.
                (ray([5.5, 0.5, -2.0], [0.0, 0.0, 1.0]), 100.0, None),
                // As the first, but A begins at t = 2 > 1.5.
                (ray([0.5, 0.5, -2.0], [0.0, 0.0, 1.0]), 1.5, None),
            ],
        ),
        // Cells A [0,0,0] (1) and C [0,0,2] (4); [0,0,1] between them is empty, inside the bounds.
        case(
            "an empty cell within the bounds is not hit; rays along x",
            Given { bounds: ([0, 0, 0], [1, 1, 3]), cells: vec![([0, 0, 0], 1), ([0, 0, 2], 4)] },
            vec![
                // Along +x at z = 1.5: only the empty cell [0,0,1] is on the line.
                (ray([-3.0, 0.5, 1.5], [1.0, 0.0, 0.0]), 100.0, None),
                // Along +x at z = 2.5: C's face x = 0 at t = 3.
                (ray([-3.0, 0.5, 2.5], [1.0, 0.0, 0.0]), 100.0, Some(ray_query::axis_hit(3.0, [0, 0, 2], [-1, 0, 0], 4))),
                // From z = -2 along +z: A's face z = 0 at t = 2.
                (ray([0.5, 0.5, -2.0], [0.0, 0.0, 1.0]), 100.0, Some(ray_query::axis_hit(2.0, [0, 0, 0], [0, 0, -1], 1))),
            ],
        ),
    ]
}
