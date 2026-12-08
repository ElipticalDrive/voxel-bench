//! Known answers, derived by hand. A cell `[x, y, z]` is the box `x..x+1, y..y+1, z..z+1`; an
//! axis-aligned ray of unit direction meets a box face at `t = |plane - origin|` along that
//! axis, and the hit's normal points back against the ray on that axis. A change of material
//! 0 empties its cell; cells not changed keep their material from frame to frame. Its query
//! gives where the ray leaves the cell met: each hit's far side ([`ray_query::exiting`]).
use std::sync::Arc;

use crate::edges::{
    ray_query::{self, Hit, Full},
    the_world::geometry::{self, Change},
};
use mr_core::Ray;
use mr_core::known::{Frame, Known, given};

fn ray(origin: [f32; 3], dir: [f32; 3]) -> Ray {
    Ray { origin, dir }
}

fn frame(changes: Vec<([i32; 3], u16)>, asked: Vec<(Ray, f32, Option<Hit<Full>>)>) -> Frame {
    let changes: geometry::Value = Arc::new(changes.into_iter().map(|(cell, material)| Change { cell, material }).collect());
    Frame { inputs: vec![given(changes)], expect: vec![Some(ray_query::answers(ray_query::exiting(asked)))] }
}

pub fn answers() -> Vec<Known> {
    // The ray from z = -2 along +z at x, y = 0.5.
    let along_z = ray([0.5, 0.5, -2.0], [0.0, 0.0, 1.0]);
    vec![
        Known {
            name: "edits applied: a cell removed, a material changed, nothing changed",
            frames: vec![
                // A [0,0,0] (1) and B [0,0,3] (2): A's face z = 0 at t = 2 comes first.
                frame(vec![([0, 0, 0], 1), ([0, 0, 3], 2)], vec![(along_z, 100.0, Some(ray_query::axis_hit(2.0, [0, 0, 0], [0, 0, -1], 1)))]),
                // A removed: B's face z = 3 at t = 5.
                frame(vec![([0, 0, 0], 0)], vec![(along_z, 100.0, Some(ray_query::axis_hit(5.0, [0, 0, 3], [0, 0, -1], 2)))]),
                // B now of material 5: same place.
                frame(vec![([0, 0, 3], 5)], vec![(along_z, 100.0, Some(ray_query::axis_hit(5.0, [0, 0, 3], [0, 0, -1], 5)))]),
                // No change: the world stays.
                frame(vec![], vec![(along_z, 100.0, Some(ray_query::axis_hit(5.0, [0, 0, 3], [0, 0, -1], 5)))]),
            ],
        },
        Known {
            name: "the nearer along x either way; a miss",
            // C [2,0,0] (3) and D [4,0,0] (1) on the x axis at y, z 0..1.
            frames: vec![frame(
                vec![([2, 0, 0], 3), ([4, 0, 0], 1)],
                vec![
                    // From x = -1.5 along +x: C's face x = 2 at t = 3.5.
                    (ray([-1.5, 0.5, 0.5], [1.0, 0.0, 0.0]), 100.0, Some(ray_query::axis_hit(3.5, [2, 0, 0], [-1, 0, 0], 3))),
                    // From x = 10.5 along -x: D's face x = 5 at t = 5.5.
                    (ray([10.5, 0.5, 0.5], [-1.0, 0.0, 0.0]), 100.0, Some(ray_query::axis_hit(5.5, [4, 0, 0], [1, 0, 0], 1))),
                    // Down at x = 0.5: no cell has x = 0.
                    (ray([0.5, 5.5, 0.5], [0.0, -1.0, 0.0]), 100.0, None),
                ],
            )],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mode_of_every_case_gives_the_answers_worked_by_hand() {
        ray_query::worked::check(super::super::component(), |cells| {
            let changes: geometry::Value = Arc::new(cells.iter().map(|&(cell, material)| Change { cell, material }).collect());
            given(changes)
        });
    }
}
