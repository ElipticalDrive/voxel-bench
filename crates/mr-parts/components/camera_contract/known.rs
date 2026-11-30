//! Known answers, derived by hand: each pixel holds 0 where its ray keeps the camera's
//! contract, 1 where its origin is not finite, 2 where its direction is not finite or zero,
//! 3 where the camera answers the pixel another way when asked again.
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use crate::edges::{
    camera::{self, Breaches, Camera, Rays},
    contract::Breach,
    field::{self, Field},
};
use mr_core::known::{Expect, Frame, Known, given};
use mr_core::{Ray, Screen};

/// A camera whose rays move a little each time it is asked.
struct Restless(AtomicU32);

impl Camera for Restless {
    fn ray(&self, _: [u32; 2], _: Screen) -> Ray {
        let n = self.0.fetch_add(1, Ordering::Relaxed);
        Ray { origin: [n as f32, 0.0, 0.0], dir: [0.0, 0.0, 1.0] }
    }
}

fn case(name: &'static str, screen: Screen, cam: camera::Value, codes: Vec<u32>) -> Known {
    let want: field::Value<Breach<Breaches>> = Arc::new(Field { screen, values: codes.into_iter().map(Breach::of).collect() });
    Known { name, screen, frames: vec![Frame { inputs: vec![given(cam)], expect: vec![Some(Expect::stored(want))] }] }
}

pub fn answers() -> Vec<Known> {
    let ray = |origin, dir| Ray { origin, dir };
    let nan = f32::NAN;
    vec![
        // Two pixels of finite rays, asked twice alike: both kept.
        case(
            "finite rays kept",
            Screen { w: 2, h: 1 },
            Arc::new(Rays(vec![ray([0.5, 1.0, -3.0], [0.0, 0.0, 1.0]), ray([0.0; 3], [0.6, 0.0, 0.8])])),
            vec![0, 0],
        ),
        // Row by row: a NaN origin (1); an infinite direction (2); a zero direction (2); fine (0).
        case(
            "origins and directions not finite or zero",
            Screen { w: 2, h: 2 },
            Arc::new(Rays(vec![ray([nan, 0.0, 0.0], [0.0, 0.0, 1.0]), ray([0.0; 3], [f32::INFINITY, 0.0, 0.0]), ray([0.0; 3], [0.0; 3]), ray([1.0; 3], [0.0, 1.0, 0.0])])),
            vec![1, 2, 2, 0],
        ),
        // Every ray finite but moved when asked again: 3 at each pixel.
        case("another ray when asked again", Screen { w: 1, h: 2 }, Arc::new(Restless(AtomicU32::new(0))), vec![3, 3]),
    ]
}
