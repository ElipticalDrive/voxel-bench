//! Known answers, derived by hand. A ray meets a triangle's plane at
//! `t = n . (a - o) / n . d` (`n = (b - a) x (c - a)`); the hit's normal is `n`'s largest axis,
//! pointing back towards the ray's side; its cell is the cell of the first corner.
use std::sync::Arc;

use crate::edges::{
    ray_query::{self, Hit},
    triangles::{self, Triangle},
};
use mr_core::Ray;
use mr_core::known::{Frame, Known, given};

fn ray(origin: [f32; 3], dir: [f32; 3]) -> Ray {
    Ray { origin, dir }
}

fn tri(a: [f32; 3], b: [f32; 3], c: [f32; 3], material: u16) -> Triangle {
    Triangle { corners: [a, b, c], material }
}

fn frame(tris: Vec<Triangle>, asked: Vec<(Ray, f32, Option<Hit>)>) -> Frame {
    let tris: triangles::Value = Arc::new(tris);
    Frame { inputs: vec![given(tris)], expect: vec![Some(ray_query::answers(asked))] }
}

fn hit(t: f32, cell: [i32; 3], normal: [i8; 3], material: u16) -> Option<Hit> {
    Some(Hit { t, cell, normal, material })
}

pub fn answers() -> Vec<Known> {
    // T: the right triangle (0,0), (4,0), (0,4) in the plane z = 5; n = (4,0,0) x (0,4,0) =
    // (0,0,16), so its normal axis is z; its cell [0,0,5].
    let t = |dz: f32, material| tri([0.0, 0.0, 5.0 + dz], [4.0, 0.0, 5.0 + dz], [0.0, 4.0, 5.0 + dz], material);
    let up = |x, y| ray([x, y, 0.0], [0.0, 0.0, 1.0]);
    vec![
        Known {
            name: "one triangle: hit from either side, miss, edge, corner, edge-on, tmax, behind",
            frames: vec![
                frame(
                    vec![t(0.0, 2)],
                    vec![
                        // From z = 0 along +z (n . d = 16 > 0: met from behind n): t = 5, normal -z.
                        (up(1.0, 1.0), 100.0, hit(5.0, [0, 0, 5], [0, 0, -1], 2)),
                        // From z = 10 along -z: t = 16 * (5 - 10) / -16 = 5, normal +z.
                        (ray([1.0, 1.0, 10.0], [0.0, 0.0, -1.0]), 100.0, hit(5.0, [0, 0, 5], [0, 0, 1], 2)),
                        // (3, 3): past the long edge x + y = 4.
                        (up(3.0, 3.0), 100.0, None),
                        // (2, 0): on the edge y = 0, edges included.
                        (up(2.0, 0.0), 100.0, hit(5.0, [0, 0, 5], [0, 0, -1], 2)),
                        // (0, 0): the corner a.
                        (up(0.0, 0.0), 100.0, hit(5.0, [0, 0, 5], [0, 0, -1], 2)),
                        // Along +x in the plane z = 5 itself (n . d = 0): edge-on, no hit.
                        (ray([-1.0, 1.0, 5.0], [1.0, 0.0, 0.0]), 100.0, None),
                        // tmax 4.5 stops short of t = 5; tmax 5 reaches it (included).
                        (up(1.0, 1.0), 4.5, None),
                        (up(1.0, 1.0), 5.0, hit(5.0, [0, 0, 5], [0, 0, -1], 2)),
                        // From z = 6 along +z: the plane is behind (t = -1).
                        (ray([1.0, 1.0, 6.0], [0.0, 0.0, 1.0]), 100.0, None),
                        // A direction of length 2: t = 16 * 5 / 32 = 2.5.
                        (ray([1.0, 1.0, 0.0], [0.0, 0.0, 2.0]), 100.0, hit(2.5, [0, 0, 5], [0, 0, -1], 2)),
                    ],
                ),
                // The next frame's mesh: T moved to z = 7, its cell [0,0,7]; nothing kept.
                frame(vec![t(2.0, 2)], vec![(up(1.0, 1.0), 100.0, hit(7.0, [0, 0, 7], [0, 0, -1], 2))]),
                // No triangles: nothing hit.
                frame(vec![], vec![(up(1.0, 1.0), 100.0, None)]),
            ],
        },
        Known {
            name: "the nearer of two; of equally near ones the first listed",
            // T (material 2) at z = 5, U (3) at z = 3, W (4) the same as T.
            frames: vec![frame(
                vec![t(0.0, 2), t(-2.0, 3), t(0.0, 4)],
                vec![
                    // From z = 0: U at t = 3 before T at 5.
                    (up(1.0, 1.0), 100.0, hit(3.0, [0, 0, 3], [0, 0, -1], 3)),
                    // From z = 10 down: T and W at t = 5, T listed first; U at 7 behind them.
                    (ray([1.0, 1.0, 10.0], [0.0, 0.0, -1.0]), 100.0, hit(5.0, [0, 0, 5], [0, 0, 1], 2)),
                ],
            )],
        },
        Known {
            name: "a slanted triangle: the normal's largest axis",
            // a (5,0,0), b (5,4,1), c (6,0,4): n = (0,4,1) x (1,0,4) = (16, 1, -4), axis x. The
            // ray from (0, 1, 1.25) along +x: n . d = 16, t = (16*5 + 1*(-1) + (-4)*(-1.25)) / 16
            // = 84 / 16 = 5.25 at (5.25, 1, 1.25) = a + 0.25 (b - a) + 0.25 (c - a), inside;
            // met from behind n: normal -x; cell [5,0,0].
            frames: vec![frame(
                vec![tri([5.0, 0.0, 0.0], [5.0, 4.0, 1.0], [6.0, 0.0, 4.0], 7)],
                vec![
                    (ray([0.0, 1.0, 1.25], [1.0, 0.0, 0.0]), 100.0, hit(5.25, [5, 0, 0], [-1, 0, 0], 7)),
                    // From (10, 1, 1.25) along -x: n . d = -16, t = (80 - 160 - 1 + 5) / -16 = 4.75;
                    // met from n's side: normal +x.
                    (ray([10.0, 1.0, 1.25], [-1.0, 0.0, 0.0]), 100.0, hit(4.75, [5, 0, 0], [1, 0, 0], 7)),
                ],
            )],
        },
    ]
}
