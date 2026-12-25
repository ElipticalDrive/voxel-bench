//! Known answers, derived by hand. A ray meets a triangle's plane at
//! `t = n . (a - o) / n . d` (`n = (b - a) x (c - a)`); the hit's orientation is `n / |n|`,
//! turned back towards the ray's side; its cell is the cell holding the point 1/1024 past the
//! hit along the ray. Each pixel holds the nearest triangle its camera ray meets, up to t =
//! 1000, a miss where none.
//! A hit's place on the face: from it and its ray (`ray_query::placed_along`), as produced.
//! Its weights `[w1, w2]` are those of corners b and c at the point met: on the right triangle
//! (0, 0), (4, 0), (0, 4) the point (x, y) weighs `[x / 4, y / 4]`; its id is the index of the
//! triangle met in the list plus one.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Rays},
    camera_data::View,
    ray_query::{self, Full, Hit},
    triangles::{self, Triangle},
};
use mr_core::Ray;
use mr_core::known::{Expect, Frame, Known, given};

fn case(name: &'static str, screen: View, rays: Vec<Ray>, set: Vec<Triangle>, hits: Vec<Hit<Full>>) -> Known {
    let hits = ray_query::placed_along(hits, &rays);
    let cam: camera::Value = Arc::new(Rays(rays));
    let set: triangles::Value = set.into();
    let want: Vec<Hit<Full>> = hits;
    let want = crate::edges::ray_query::laid::of(&want);
    Known { name, at: vec![], frames: vec![Frame { inputs: vec![given(set), given(cam), given(screen)], expect: vec![Some(Expect::stored(want))] }] }
}

/// The right triangle (0,0), (4,0), (0,4) in the plane z: n = (4,0,0) x (0,4,0) = (0,0,16).
fn flat(z: f32, material: u16) -> Triangle {
    Triangle { corners: [[0.0, 0.0, z], [4.0, 0.0, z], [0.0, 4.0, z]], material, parts: crate::edges::triangles::none() }
}

fn up(x: f32, y: f32) -> Ray {
    Ray { origin: [x, y, 0.0], dir: [0.0, 0.0, 1.0] }
}

/// Met from z below going up: n . d = 16 > 0, from behind n, so the orientation is -z; the
/// point 1/1024 past z names the cell [x, y, z]. The orientation (0, 0, 16) / -16: its zeros
/// negative. Met at the whole point (x, y) of the cell, weighing `[x / 4, y / 4]`; `id` the
/// triangle's index plus one.
fn hit(t: f32, cell: [i32; 3], material: u16, id: u32) -> Hit<Full> {
    let w = [cell[0] as f32 / 4.0, cell[1] as f32 / 4.0];
    Hit::new(t, cell, material).orientation(|| [-0.0, -0.0, -1.0]).with::<ray_query::Weights>(|| (w, id).into())
}

/// One pixel's ray up through `at`, met with `set` where the case is in the mode `set_to`.
fn one(name: &'static str, set_to: (&'static str, &'static str), at: (f32, f32), set: Vec<Triangle>, want: Hit<Full>) -> Known {
    let view = View { w: 1, h: 1, ..View::EMPTY };
    Known { at: vec![set_to], ..case(name, view, vec![up(at.0, at.1)], set, vec![want]) }
}

pub fn answers() -> Vec<Known> {
    vec![
        // T at z = 5. Pixel 0 up through (1, 1): t = 16 * 5 / 16 = 5. Pixel 1 through (3, 3):
        // past the long edge x + y = 4, a miss. Pixel 2 through (2, 0): on the edge y = 0,
        // edges included. Pixel 3 along +x in the plane z = 5 (n . d = 0): no hit.
        case(
            "a hit, a miss, an edge, a ray in the plane",
            View { w: 4, h: 1, ..View::EMPTY },
            vec![up(1.0, 1.0), up(3.0, 3.0), up(2.0, 0.0), Ray { origin: [-1.0, 1.0, 5.0], dir: [1.0, 0.0, 0.0] }],
            vec![flat(5.0, 2)],
            vec![hit(5.0, [1, 1, 5], 2, 1), Hit::MISS, hit(5.0, [2, 0, 5], 2, 1), Hit::MISS],
        ),
        // Listed: T at z = 7 (material 4), T at z = 3 (material 2), T at z = 3 again (material
        // 3). Top pixel up through (1, 1): the nearer plane z = 3 at t = 3, of the two there
        // the first listed (material 2). Bottom pixel up through (1, 1) from z = 1500: all
        // behind, a miss; from z = -1000.5 the nearest lies at t = 1003.5 > 1000.
        case(
            "the nearest, of equally near the first listed; behind and beyond t = 1000",
            View { w: 1, h: 3, ..View::EMPTY },
            vec![up(1.0, 1.0), Ray { origin: [1.0, 1.0, 1500.0], dir: [0.0, 0.0, 1.0] }, Ray { origin: [1.0, 1.0, -1000.5], dir: [0.0, 0.0, 1.0] }],
            vec![flat(7.0, 4), flat(3.0, 2), flat(3.0, 3)],
            vec![hit(3.0, [1, 1, 3], 2, 2), Hit::MISS, Hit::MISS],
        ),
        // T at z = 20000, where f32 places are 1/512 apart. From z = 19990 up: t = 10, the cell
        // above the plane. From z = 20010 down: t = 10 and the cell below it, though 20000 - 1/1024
        // rounds to 20000; met from n's side, so the orientation is (0, 0, 16) / 16.
        case(
            "far from the origin: the cell behind the triangle from either side",
            View { w: 2, h: 1, ..View::EMPTY },
            vec![Ray { origin: [1.0, 1.0, 19990.0], dir: [0.0, 0.0, 1.0] }, Ray { origin: [1.0, 1.0, 20010.0], dir: [0.0, 0.0, -1.0] }],
            vec![flat(20000.0, 2)],
            vec![hit(10.0, [1, 1, 20000], 2, 1), hit(10.0, [1, 1, 19999], 2, 1).orientation(|| [0.0, 0.0, 1.0])],
        ),
        // Up through (2, 0), on the edge y = 0 of T: T's where edges are its own, no triangle's
        // where not.
        one("a point on an edge", ("edge", "closed"), (2.0, 0.0), vec![flat(5.0, 2)], hit(5.0, [2, 0, 5], 2, 1)),
        one("a point on an edge", ("edge", "open"), (2.0, 0.0), vec![flat(5.0, 2)], Hit::MISS),
        // Up through (1, 1), inside two triangles in one place, materials 2 and 3 as listed.
        one("two in one place", ("tie", "first"), (1.0, 1.0), vec![flat(5.0, 2), flat(5.0, 3)], hit(5.0, [1, 1, 5], 2, 1)),
        one("two in one place", ("tie", "last"), (1.0, 1.0), vec![flat(5.0, 2), flat(5.0, 3)], hit(5.0, [1, 1, 5], 3, 2)),
        // Along +x in the plane z = 5 of T, through T: n . d = 0, met nowhere.
        Known {
            at: vec![("plane", "miss")],
            ..case(
                "a ray in the plane",
                View { w: 1, h: 1, ..View::EMPTY },
                vec![Ray { origin: [-1.0, 1.0, 5.0], dir: [1.0, 0.0, 0.0] }],
                vec![flat(5.0, 2)],
                vec![Hit::MISS],
            )
        },
    ]
}
