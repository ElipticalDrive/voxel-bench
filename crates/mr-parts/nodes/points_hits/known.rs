//! Known answers, derived by hand: each pixel holds the nearest point whose cube (side `size`
//! about the centre) holds the closest approach of the pixel's ray to the centre, with `t` the
//! distance along the ray (of unit direction) to that approach, up to t = 1000, a miss where
//! none. For a ray of unit direction along an axis the approach to a centre is at the
//! centre's coordinate along that axis, `t` = that minus the origin's, and the ray is within the
//! cube when its other two coordinates are within `size / 2` of the centre's. The normal is the
//! face the largest direction component runs against.
//! A hit's place on the face: from it and its ray (`ray_query::placed_along`), as produced.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Rays},
    camera_data::View,
    points::{self, Point},
    ray_query::{self, Full, Hit},
};
use mr_core::Ray;
use mr_core::known::{Expect, Frame, Known, given};

fn case(name: &'static str, screen: View, rays: Vec<Ray>, set: Vec<Point>, hits: Vec<Hit<Full>>) -> Known {
    let hits = ray_query::placed_along(hits, &rays);
    let cam: camera::Value = Arc::new(Rays(rays));
    let set: points::Value = Arc::new(set);
    let want: Vec<Hit<Full>> = hits;
    let want = crate::edges::ray_query::laid::of(&want);
    Known { name, at: vec![], frames: vec![Frame { inputs: vec![given(cam), given(set), given(screen)], expect: vec![Some(Expect::stored(want))] }] }
}

/// One ray, asked at the settings `at` of the component's knobs.
pub(crate) fn one(name: &'static str, at: Vec<(&'static str, &'static str)>, ray: Ray, set: Vec<Point>, hit: Hit<Full>) -> Known {
    Known { at, ..case(name, View { w: 1, h: 1, ..View::EMPTY }, vec![ray], set, vec![hit]) }
}

pub(crate) fn answers() -> Vec<Known> {
    let point = |centre, size, material| Point { centre, size, material };
    let ray = |origin, dir| Ray { origin, dir };
    vec![
        // P1 centre (0.5, 0.5, 2.5) size 1 (cell [0,0,2], material 1); P2 centre (0.5, 0.5, 5.5)
        // (cell [0,0,5], 2); P3 centre (3.5, 0.5, 2.5) size 2 (cell [3,0,2], 3).
        case(
            "the nearer of two; behind the origin and beside are misses; a bigger size reaches wider",
            View { w: 5, h: 1, ..View::EMPTY },
            vec![
                // From z = -1 along +z at x = 0.5: approaches at z = 2.5 (t = 3.5) and 5.5 (t = 6.5).
                ray([0.5, 0.5, -1.0], [0.0, 0.0, 1.0]),
                // From z = 10 along -z: P2 at t = 4.5 first.
                ray([0.5, 0.5, 10.0], [0.0, 0.0, -1.0]),
                // From z = 4 along +z: P1's approach is behind (t = -1.5); P2 at t = 1.5.
                ray([0.5, 0.5, 4.0], [0.0, 0.0, 1.0]),
                // 0.7 beside P1 in x (> 0.5), 2.3 from P3's (> 1) and beside P2: a miss.
                ray([1.2, 0.5, -1.0], [0.0, 0.0, 1.0]),
                // At x = 4.4 (0.9 from P3's centre 3.5, within size 2 / 2 = 1): P3 at t = 3.5.
                ray([4.4, 0.5, -1.0], [0.0, 0.0, 1.0]),
            ],
            vec![point([0.5, 0.5, 2.5], 1.0, 1), point([0.5, 0.5, 5.5], 1.0, 2), point([3.5, 0.5, 2.5], 2.0, 3)],
            vec![
                ray_query::axis_hit(3.5, [0, 0, 2], [0, 0, -1], 1),
                ray_query::axis_hit(4.5, [0, 0, 5], [0, 0, 1], 2),
                ray_query::axis_hit(1.5, [0, 0, 5], [0, 0, -1], 2),
                Hit::MISS,
                ray_query::axis_hit(3.5, [3, 0, 2], [0, 0, -1], 3),
            ],
        ),
        // Q1 centre (0.5, 0.5, 0.5) (cell [0,0,0], 1); Q2 centre (0.5, 0.5, 3.5) (cell [0,0,3], 2).
        case(
            "along x; beside; beyond t = 1000",
            View { w: 3, h: 1, ..View::EMPTY },
            vec![
                // From x = -2 along +x at y = z = 0.5: Q1's approach at x = 0.5, t = 2.5.
                ray([-2.0, 0.5, 0.5], [1.0, 0.0, 0.0]),
                // From (-2, 0.5, 2): along +x z = 2 is 1.5 off Q1 and Q2 alike: a miss.
                ray([-2.0, 0.5, 2.0], [1.0, 0.0, 0.0]),
                // From z = 2000 along -z: Q2 at t = 1996.5 > 1000: a miss.
                ray([0.5, 0.5, 2000.0], [0.0, 0.0, -1.0]),
            ],
            vec![point([0.5, 0.5, 3.5], 1.0, 2), point([0.5, 0.5, 0.5], 1.0, 1)],
            vec![ray_query::axis_hit(2.5, [0, 0, 0], [-1, 0, 0], 1), Hit::MISS, Hit::MISS],
        ),
    ]
}
