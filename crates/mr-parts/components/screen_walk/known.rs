//! Known answers, derived by hand, at the default thickness: slabs one cell deep.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Pinhole, Rays},
    camera_data::View,
    ray_query::{self, Full, Hit, laid},
};
use mr_core::Ray;
use mr_core::known::{Frame, Known, given};

type Asked = Vec<(Ray, f32, Option<Hit<Full>>)>;

fn frame(hits: &[Hit<Full>], camera: camera::Value, [w, h]: [u32; 2], asked: Asked) -> Frame {
    let hits: laid::Value = Arc::new(laid::HitField::of(0, hits));
    Frame {
        inputs: vec![given(hits), given(camera), given(View { w, h, ..View::EMPTY })],
        expect: vec![Some(ray_query::answers(asked))],
    }
}

fn ray(origin: [f32; 3], dir: [f32; 3]) -> Ray {
    Ray { origin, dir }
}

fn hit(t: f32, cell: [i32; 3]) -> Option<Hit<Full>> {
    Some(Hit::new(t, cell, 7))
}

/// A frame of 3 by 3 from the origin along +z, 90 degrees high: its middle pixel's ray is +z and
/// holds the points with |x|, |y| < z / 3. It saw a wall at z = 4 there, so its slab is
/// 4 <= z <= 5; the other pixels saw nothing, or the wall too (`all`: their t is 4 times the
/// length of their direction of depth 1, (2/3, 0, 1), (2/3, 2/3, 1)).
fn wall(all: bool, asked: Asked) -> Frame {
    let t = |x: i32, y: i32| (4.0 * (1.0 + f64::from(x * x + y * y) * 4.0 / 9.0).sqrt()) as f32;
    let seen = (0..9).map(|i| [i % 3 - 1, i / 3 - 1]);
    let saw = |[x, y]: [i32; 2]| match all || [x, y] == [0, 0] {
        true => Hit::new(t(x, y), [0, 0, 4], 7),
        false => Hit::MISS,
    };
    let camera = Pinhole::looking([0.0; 3], [0.0, 0.0, 1.0], 90.0, 0.0);
    frame(&seen.map(saw).collect::<Vec<_>>(), Arc::new(camera), [3, 3], asked)
}

pub fn answers() -> Vec<Known> {
    const ON: [f32; 3] = [0.0, 0.0, 1.0];
    const BACK: [f32; 3] = [0.0, 0.0, -1.0];
    const ASIDE: [f32; 3] = [1.0, 0.0, 0.0];
    let from = |z: f32, dir| ray([0.25, 0.25, z], dir);
    vec![
        Known {
            name: "a pinhole over a wall: met from either side, both ends included, inside, past",
            at: vec![],
            frames: vec![wall(
                false,
                vec![
                    // Into the wall: z = 1 + s reaches 4 at 3; at half the t of a ray twice as long.
                    (from(1.0, ON), 100.0, hit(3.0, [0, 0, 4])),
                    (from(1.0, [0.0, 0.0, 2.0]), 100.0, hit(1.5, [0, 0, 4])),
                    // From behind the eye, unseen at first: z = -3 + s.
                    (from(-3.0, ON), 100.0, hit(7.0, [0, 0, 4])),
                    // From behind the wall: z = 8 - s reaches the slab's far side, 5, at 3.
                    (from(8.0, BACK), 100.0, hit(3.0, [0, 0, 4])),
                    // A ray ending exactly at either side meets it, one ending before does not.
                    (from(1.0, ON), 3.0, hit(3.0, [0, 0, 4])),
                    (from(1.0, ON), 2.75, None),
                    (from(8.0, BACK), 3.0, hit(3.0, [0, 0, 4])),
                    (from(8.0, BACK), 2.75, None),
                    // Along the far side, and away from it: in the slab at 0. Just past it: never.
                    (from(5.0, ASIDE), 100.0, hit(0.0, [0, 0, 5])),
                    (from(5.0, ON), 100.0, hit(0.0, [0, 0, 5])),
                    (from(5.25, ON), 100.0, None),
                    // Starting inside, whichever way, also with no way to go.
                    (from(4.5, ASIDE), 100.0, hit(0.0, [0, 0, 4])),
                    (from(4.5, BACK), 0.0, hit(0.0, [0, 0, 4])),
                    // In front of the eye's plane never: z = -1 - s.
                    (from(-1.0, BACK), 100.0, None),
                ],
            )],
        },
        Known {
            name: "a ray in front of the wall leaving the frame",
            at: vec![],
            frames: vec![wall(
                true,
                vec![
                    // At z = 2 it is seen in the middle pixel to x = 2/3 and in the one beside it to
                    // x = 2, whose slab lies beyond z = 2 there; then beyond the frame.
                    (ray([0.0, 0.25, 2.0], ASIDE), 100.0, None),
                    (from(1.0, ON), 100.0, hit(3.0, [0, 0, 4])),
                ],
            )],
        },
        Known {
            // One pixel, its ray (3, 0, 4) of length 5 from the origin, met at t = 1: its slab
            // holds q with 25 <= 3 x + 4 z <= 50 (t from 1 to 2, in the ray's own length).
            name: "depth is measured along the pixel's own ray, in its length",
            at: vec![],
            frames: vec![frame(
                &[Hit::new(1.0, [3, 0, 4], 7)],
                Arc::new(Rays(vec![ray([0.0; 3], [3.0, 0.0, 4.0])])),
                [1, 1],
                vec![
                    // 9 + 4 s = 25.
                    (ray([3.0, 0.5, 0.0], ON), 100.0, hit(4.0, [3, 0, 4])),
                    // 9 + 4 (16 - s) = 50: z = 10.25.
                    (ray([3.0, 0.5, 16.0], BACK), 100.0, hit(5.75, [3, 0, 10])),
                ],
            )],
        },
    ]
}
