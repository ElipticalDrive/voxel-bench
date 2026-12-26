//! Known answers, derived by hand on a frame of 3 x 2 pixels, one call per frame (each frame of
//! a case given the last one's children, as the rounds of an iterated edge give them). What
//! the camera sees of the volume's bounds cuts every tile: nothing of an empty volume, the whole
//! frame where the camera bounds nothing, else the pixels its bounds give. A single pixel holds
//! what the query answers along its ray (up to t = 1000, a miss where nothing); a larger tile
//! is split at its middle rounded up, x halves outer, y halves inner, empty quarters dropped.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera, Rays},
    camera_data::View,
    ray_query::{self, Hit, Full, RayQuery},
    tiles::{self, Tile},
    voxel_volume::{self, Given},
};
use mr_core::known::{Expect, Frame, Known, given};
use mr_core::{Ray, Vec3};

/// A query knowing one thing: along +z a cell at t = 4; nothing else.
struct Ahead;

const NEAR: Hit<Full> = ray_query::axis_hit(4.0, [0, 0, 4], [0, 0, -1], 1);
const M: Hit<Full> = Hit::MISS;

impl RayQuery<Full> for Ahead {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<Full>> {
        (ray.dir == [0.0, 0.0, 1.0] && NEAR.t <= tmax).then_some(NEAR)
    }
}

const SIZE: View = View { w: 3, h: 2, ..View::EMPTY };

/// The pixels' rays, row by row: +z, -z, +z, -z, +z, -z; so a pixel cast holds NEAR where its
/// index is even, else a miss.
fn rays() -> Rays {
    let dir = |k: usize| if k.is_multiple_of(2) { [0.0, 0.0, 1.0] } else { [0.0, 0.0, -1.0] };
    Rays((0..6).map(|k| Ray { origin: [0.5, 0.5, 0.0], dir: dir(k) }).collect())
}

/// The same rays, the camera seeing every box within the pixels `[x0, y0, x1, y1)` it holds.
struct Seeing([u32; 4]);

impl Camera for Seeing {
    fn ray(&self, px: [u32; 2], screen: [u32; 2]) -> camera::Cast {
        rays().ray(px, screen)
    }
    fn bounds(&self, _: &[Vec3], _: [u32; 2]) -> [u32; 4] {
        self.0
    }
}

fn t(x0: u32, y0: u32, x1: u32, y1: u32) -> Tile {
    Tile { x0, y0, x1, y1 }
}

/// A volume with bounds `[lo, hi)` (empty where not `lo < hi`) holding no cell.
fn volume(lo: i32, hi: i32) -> voxel_volume::Value {
    Arc::new(Given { bounds: ([lo; 3], [hi; 3]), cells: vec![] })
}

/// One call on `tiles`: `children` and `hits` expected.
fn frame(cam: camera::Value, volume: voxel_volume::Value, tiles: Vec<Tile>, children: Vec<Tile>, hits: [Hit<Full>; 6]) -> Frame {
    let query: ray_query::Value = Arc::new(ray_query::Kept(Ahead));
    let tiles: tiles::Value = Arc::new(tiles);
    let children: tiles::Value = Arc::new(children);
    // A hit holds the place where its ray met the face: NEAR at (0.5, 0.5, 4) on its -z side,
    // u = 1 - x, v = 1 - y; its ray along +z.
    let placed = |h: Hit<Full>| {
        if h == NEAR { h.with::<ray_query::Place>(|| [0.5, 0.5]).with::<ray_query::Direction>(|| [0.0, 0.0, 1.0]) } else { h }
    };
    let hits: Vec<Hit<Full>> = hits.map(placed).to_vec();
    let hits = crate::edges::ray_query::laid::of(&hits);
    Frame {
        inputs: vec![given(cam), given(volume), given(query), given(tiles), given(SIZE), None],
        expect: vec![Some(Expect::stored(children)), Some(Expect::stored(hits))],
    }
}

pub fn answers() -> Vec<Known> {
    let whole = || -> camera::Value { Arc::new(rays()) };
    let seeing = |r| -> camera::Value { Arc::new(Seeing(r)) };
    vec![
        Known {
            name: "an empty volume: nothing split, nothing cast",
            at: vec![],
            frames: vec![frame(whole(), volume(0, 0), vec![t(0, 0, 3, 2), t(1, 1, 2, 2)], vec![], [M; 6])],
        },
        Known {
            name: "the whole frame in sight, round by round",
            at: vec![],
            frames: vec![
                // [0,2) x [0,1): middle x = 1, y = 1 (rounded up) leaves the lower halves empty:
                // two pixels. (2,1) a single pixel: cast, index 5, a miss.
                frame(whole(), volume(-1, 1), vec![t(0, 0, 2, 1), t(2, 1, 3, 2)], vec![t(0, 0, 1, 1), t(1, 0, 2, 1)], [M; 6]),
                // The two pixels cast: (0,0) NEAR, (1,0) a miss; no children.
                frame(whole(), volume(-1, 1), vec![t(0, 0, 1, 1), t(1, 0, 2, 1)], vec![], [NEAR, M, M, M, M, M]),
            ],
        },
        Known {
            name: "tiles cut to what the camera sees of the volume",
            at: vec![],
            frames: vec![
                // Seen [1,3) x [0,1): the frame cut to it is [1,3) x [0,1), middle x = 2: two
                // pixels; (0,1) lies outside it: dropped.
                frame(seeing([1, 0, 3, 1]), volume(-1, 1), vec![t(0, 0, 3, 2), t(0, 1, 1, 2)], vec![t(1, 0, 2, 1), t(2, 0, 3, 1)], [M; 6]),
                // Seen [2,3) x [0,2): (2,0) and (2,1) cast (indices 2 and 5: NEAR, a miss);
                // (1,0) outside: dropped.
                frame(seeing([2, 0, 3, 2]), volume(-1, 1), vec![t(1, 0, 2, 1), t(2, 0, 3, 1), t(2, 1, 3, 2)], vec![], [M, M, NEAR, M, M, M]),
            ],
        },
    ]
}
