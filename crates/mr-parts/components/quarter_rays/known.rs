//! Known answers, derived by hand on a frame of 3 x 2 pixels: one call per frame, each frame of
//! the first case given the last one's children, as the rounds of an iterated edge give them.
//! A tile is cut to the frame; a single pixel holds what the query answers along its ray (up to
//! t = 1000, a miss where nothing); a larger one is split at its middle rounded up, x halves
//! outer, y halves inner, empty quarters dropped.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Rays},
    camera_data::View,
    ray_query::{self, Hit, Full, RayQuery},
    tiles::{self, Tile},
};
use mr_core::Ray;
use mr_core::known::{Expect, Frame, Known, given};

/// A query knowing three things: along +z a cell at t = 4, along +y one at t = 2, along +x one
/// at t = 2000 (beyond 1000); nothing else.
struct Three;

const NEAR: Hit<Full> = ray_query::axis_hit(4.0, [0, 0, 4], [0, 0, -1], 1);
const UP: Hit<Full> = ray_query::axis_hit(2.0, [0, 2, 0], [0, -1, 0], 3);
const FAR: Hit<Full> = ray_query::axis_hit(2000.0, [2000, 0, 0], [-1, 0, 0], 2);
const M: Hit<Full> = Hit::MISS;

impl RayQuery<Full> for Three {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<Full>> {
        [([0.0, 0.0, 1.0], NEAR), ([0.0, 1.0, 0.0], UP), ([1.0, 0.0, 0.0], FAR)].into_iter().find(|(d, h)| ray.dir == *d && h.t <= tmax).map(|(_, h)| h)
    }
}

const SIZE: View = View { w: 3, h: 2, ..View::EMPTY };

/// The pixels' rays, row by row: (0,0) +z, (1,0) +y, (2,0) +x, (0,1) -z, (1,1) +y, (2,1) +z;
/// so each pixel, once cast, holds NEAR, UP, miss (FAR lies beyond 1000), miss, UP, NEAR.
fn camera() -> camera::Value {
    let dirs = [[0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    Arc::new(Rays(dirs.into_iter().map(|dir| Ray { origin: [0.5, 0.5, 0.0], dir }).collect()))
}

fn t(x0: u32, y0: u32, x1: u32, y1: u32) -> Tile {
    Tile { x0, y0, x1, y1 }
}

/// One call on `tiles`: `children` and `hits` expected.
fn frame(tiles: Vec<Tile>, children: Vec<Tile>, hits: [Hit<Full>; 6]) -> Frame {
    let query: ray_query::Value = Arc::new(ray_query::Kept(Three));
    let tiles: tiles::Value = Arc::new(tiles);
    let children: tiles::Value = Arc::new(children);
    // A hit holds the place where its ray met the face, the point within its cell (clamped):
    // NEAR (0.5, 0.5, 0) of the -z side, u = 1 - x, v = 1 - y; UP (0.5, 0.5, 0) of the -y side,
    // u = x, v = 1 - z; and its ray's direction, NEAR's +z, UP's +y.
    let cast = [(NEAR, [0.5, 0.5], [0.0, 0.0, 1.0]), (UP, [0.5, 1.0], [0.0, 1.0, 0.0])];
    let of = |h: Hit<Full>| cast.into_iter().find(|(k, ..)| *k == h).map(|(_, p, d)| (p, d));
    let placed = |h: Hit<Full>| of(h).map_or(h, |(p, d)| h.with::<ray_query::Place>(|| p).with::<ray_query::Direction>(|| d));
    let hits: Vec<Hit<Full>> = hits.map(placed).to_vec();
    let hits = crate::edges::ray_query::laid::of(&hits);
    Frame { inputs: vec![given(camera()), None, given(query), given(tiles), given(SIZE), None], expect: vec![Some(Expect::stored(children)), Some(Expect::stored(hits))] }
}

pub fn answers() -> Vec<Known> {
    let rounds = vec![
        Known {
            name: "the whole frame, round by round",
            at: vec![],
            frames: vec![
                // [0,3) x [0,2): middle x = 2, y = 1: four quarters, nothing cast.
                frame(vec![t(0, 0, 3, 2)], vec![t(0, 0, 2, 1), t(0, 1, 2, 2), t(2, 0, 3, 1), t(2, 1, 3, 2)], [M; 6]),
                // [0,2) x [0,1): middle x = 1, y = 1 (rounded up) leaves the lower halves empty:
                // two pixels. [0,2) x [1,2): middle y = 2, likewise two. (2,0) and (2,1) are
                // single pixels: cast, a miss (FAR beyond 1000) and NEAR.
                frame(
                    vec![t(0, 0, 2, 1), t(0, 1, 2, 2), t(2, 0, 3, 1), t(2, 1, 3, 2)],
                    vec![t(0, 0, 1, 1), t(1, 0, 2, 1), t(0, 1, 1, 2), t(1, 1, 2, 2)],
                    [M, M, M, M, M, NEAR],
                ),
                // The last four pixels cast: (0,0) NEAR, (1,0) UP, (0,1) a miss, (1,1) UP; no
                // children, so the rounds end. Over the three rounds every pixel was cast once:
                // NEAR, UP, miss, miss, UP, NEAR.
                frame(vec![t(0, 0, 1, 1), t(1, 0, 2, 1), t(0, 1, 1, 2), t(1, 1, 2, 2)], vec![], [NEAR, UP, M, M, UP, M]),
            ],
        },
        Known {
            name: "tiles cut to the frame",
            at: vec![],
            frames: vec![
                // [1,5) x [1,5) cut to [1,3) x [1,2): middle x = 2, y = 2: two halves.
                // [3,4) x [0,1) lies right of the frame: dropped. (1,0) cast: UP.
                frame(vec![t(1, 1, 5, 5), t(3, 0, 4, 1), t(1, 0, 2, 1)], vec![t(1, 1, 2, 2), t(2, 1, 3, 2)], [M, UP, M, M, M, M]),
                // No tiles: nothing given back, nothing cast.
                frame(vec![], vec![], [M; 6]),
            ],
        },
    ];
    // One pixel, one tile.
    let edges = ray_query::beside::worked::edges().into_iter().map(|a| {
        let camera: camera::Value = Arc::new(Rays(vec![a.ray]));
        let tiles: tiles::Value = Arc::new(vec![t(0, 0, 1, 1)]);
        let inputs = vec![given(camera), None, given(a.query), given(tiles), given(View { w: 1, h: 1, ..View::EMPTY }), None];
        let none: tiles::Value = Arc::new(vec![]);
        let expect = vec![Some(Expect::stored(none)), Some(Expect::stored(ray_query::laid::of(&[a.hit])))];
        Known { name: a.name, at: a.at, frames: vec![Frame { inputs, expect }] }
    });
    rounds.into_iter().chain(edges).collect()
}
