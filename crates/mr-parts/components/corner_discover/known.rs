//! Known answers, derived by hand on a frame of 3 x 3 pixels whose rays run parallel along +z
//! from (x + 0.5, y + 0.5) times a step, onto a wall of cells at z = 4 (x and y 0 and 1,
//! material 1), one call per frame (each frame given the last one's children, as the rounds of
//! an iterated edge give them). The camera bounds nothing, so the whole frame is in sight. A ray
//! meets the wall at t = 4 in the cell under its origin, through the side facing -z: its hit
//! holds normal (0, 0, -1).
//! A hit's place on the face: from it and its ray (`ray_query::placed_along`), as produced.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data::View,
    ray_query::{self, Full, Hit, RayQuery, Set},
    tiles::{self, Tile},
    voxel_volume::{self, Given},
};
use mr_core::Ray;
use mr_core::known::{Expect, Frame, Known, given};

const WALL: [([i32; 3], u16); 4] = [([0, 0, 4], 1), ([1, 0, 4], 1), ([0, 1, 4], 1), ([1, 1, 4], 1)];

/// The nearest cell of the wall.
struct Wall;

impl RayQuery<Full> for Wall {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<Full>> {
        ray_query::nearest_cell(&WALL, ray, tmax, Full::NONE)
    }
}

/// Rays along `dir` from (x + 0.5, y + 0.5) times `step`.
struct Parallel {
    step: f32,
    dir: [f32; 3],
}

impl Camera for Parallel {
    fn ray(&self, px: [u32; 2], _: [u32; 2]) -> camera::Cast {
        camera::Cast::point(Ray { origin: [(px[0] as f32 + 0.5) * self.step, (px[1] as f32 + 0.5) * self.step, 0.0], dir: self.dir })
    }
}

const SIZE: View = View { w: 3, h: 3, ..View::EMPTY };
const M: Hit<Full> = Hit::MISS;

/// The wall met in `cell`.
fn on(cx: i32, cy: i32) -> Hit<Full> {
    ray_query::axis_hit(4.0, [cx, cy, 4], [0, 0, -1], 1)
}

fn t(x0: u32, y0: u32, x1: u32, y1: u32) -> Tile {
    Tile { x0, y0, x1, y1 }
}

/// One call on `tiles` through the camera of `step` along `dir`: `children` and `hits` expected.
fn frame(step: f32, dir: [f32; 3], tiles: Vec<Tile>, children: Vec<Tile>, hits: [Hit<Full>; 9]) -> Frame {
    let rays: Vec<Ray> = (0..9).map(|i| Parallel { step, dir }.ray([i % 3, i / 3], [3, 3]).ray).collect();
    let cam: camera::Value = Arc::new(Parallel { step, dir });
    let volume: voxel_volume::Value = Arc::new(Given { bounds: ([0, 0, 4], [2, 2, 5]), cells: WALL.to_vec() });
    let query: ray_query::Value = Arc::new(ray_query::Kept(Wall));
    let tiles: tiles::Value = Arc::new(tiles);
    let children: tiles::Value = Arc::new(children);
    let hits: Vec<Hit<Full>> = ray_query::placed_along(hits.to_vec(), &rays);
    let hits = crate::edges::ray_query::laid::of(&hits);
    Frame {
        inputs: vec![given(cam), given(volume), given(query), given(tiles), given(SIZE), None],
        expect: vec![Some(Expect::stored(children)), Some(Expect::stored(hits))],
    }
}

pub fn answers() -> Vec<Known> {
    let ahead = [0.0, 0.0, 1.0];
    vec![
        Known {
            name: "corners on one face accept the tile",
            at: vec![],
            // Step 0.1: every ray in cell (0, 0): the corners agree, every pixel on its face.
            frames: vec![frame(0.1, ahead, vec![t(0, 0, 3, 3)], vec![], [on(0, 0); 9])],
        },
        Known {
            name: "corners on two cells split, tiles of two pixels a side cast",
            at: vec![],
            frames: vec![
                // Step 0.5: x and y 0.25, 0.75, 1.25: corner (2, 0) in cell (1, 0), the others
                // not alike: split at 2 (the middle rounded up), nothing written.
                frame(0.5, ahead, vec![t(0, 0, 3, 3)], vec![t(0, 0, 2, 2), t(0, 2, 2, 3), t(2, 0, 3, 2), t(2, 2, 3, 3)], [M; 9]),
                // The four quarters are all corners: each pixel cast, in the cell under it.
                frame(
                    0.5,
                    ahead,
                    vec![t(0, 0, 2, 2), t(0, 2, 2, 3), t(2, 0, 3, 2), t(2, 2, 3, 3)],
                    vec![],
                    [on(0, 0), on(0, 0), on(1, 0), on(0, 0), on(0, 0), on(1, 0), on(0, 1), on(0, 1), on(1, 1)],
                ),
            ],
        },
        Known {
            name: "corners all missing accept a tile up to sky pixels a side",
            at: vec![],
            frames: vec![
                // Rays along -z miss: the 3 x 3 tile (sky 4) accepted empty.
                frame(0.1, [0.0, 0.0, -1.0], vec![t(0, 0, 3, 3)], vec![], [M; 9]),
            ],
        },
    ]
}
