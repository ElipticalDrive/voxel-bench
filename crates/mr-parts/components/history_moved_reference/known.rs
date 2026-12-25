//! Known answers, derived by hand: a camera looking along +z, its rays parallel, one cell apart,
//! the view 4 cells high on a 4 x 4 frame, so pixel (x, y) starts at (eye + x - 3/2, 3/2 - y, 0)
//! and a point is seen at x = p.x - eye + 3/2, y = 3/2 - p.y, exact in f32. What a pixel hits is
//! the cell of its world column and row.
use std::sync::Arc;

use crate::edges::camera::{self, Camera, Cast, Cone};
use crate::edges::camera_data::View;
use crate::edges::field::{Field, Value};
use crate::edges::ray_query::{Hit, Plain, laid};
use crate::image::Rgb;
use mr_core::known::{Expect, Frame, Known, given};
use mr_core::{Ray, Vec3};

/// The camera, its eye moved `eye` cells to the right.
struct Parallel {
    eye: f32,
}

impl Camera for Parallel {
    fn ray(&self, px: [u32; 2], _: [u32; 2]) -> Cast {
        let origin = [self.eye + px[0] as f32 - 1.5, 1.5 - px[1] as f32, 0.0];
        Cast { ray: Ray { origin, dir: [0.0, 0.0, 1.0] }, cone: Cone { width: 1.0, spread: 0.0 } }
    }
    fn pixel(&self, p: Vec3, _: [u32; 2]) -> Option<[f32; 2]> {
        (p[2] >= 0.0).then(|| [p[0] - self.eye + 1.5, 1.5 - p[1]])
    }
}

fn camera(eye: f32) -> camera::Value {
    Arc::new(Parallel { eye })
}

/// The hits of the 16 pixels, seen with the eye `eye` cells to the right.
fn seen(eye: i32) -> Vec<Hit<Plain>> {
    (0..16).map(|i| Hit::new(2.0, [i % 4 + eye, i / 4, 0], 1)).collect()
}

/// Pixel `i` of this frame's colours and of the last's, told apart by their red.
fn colour(i: usize) -> [f32; 3] {
    [100.0 + i as f32, 0.5, 0.0]
}
fn last(i: usize) -> [f32; 3] {
    [200.0 + i as f32, 0.0, 0.25]
}

/// One frame of 4 x 4 pixels, the last camera at the middle and this one `eye` cells right of
/// it, `of` the last colours given.
fn case(name: &'static str, eye: f32, hits: Vec<Hit<Plain>>, then: Vec<Hit<Plain>>, of: usize, moved: impl Fn(usize) -> [f32; 3]) -> Known {
    let field = |n: usize, f: &dyn Fn(usize) -> [f32; 3]| -> Value<Rgb> { Arc::new(Field { values: (0..n).map(|i| Rgb(f(i))).collect() }) };
    let view = View { w: 4, h: 4, ..View::EMPTY };
    let inputs = vec![
        given(field(16, &colour)),
        given(field(of, &last)),
        given(laid::of(&hits)),
        given(laid::of(&then)),
        given(camera(eye)),
        given(camera(0.0)),
        given(view),
    ];
    Known { name, at: vec![], frames: vec![Frame { inputs, expect: vec![Some(Expect::stored(field(16, &moved)))] }] }
}

pub fn answers() -> Vec<Known> {
    // Pixel 5's last pixel showed another cell, pixel 6 hits nothing, pixel 9's last pixel hit
    // nothing.
    let (mut hits, mut then) = (seen(0), seen(0));
    then[5] = Hit::new(2.0, [1, 1, 7], 1);
    hits[6] = Hit::new(0.0, [2, 1, 0], 0);
    then[9] = Hit::new(0.0, [1, 2, 0], 0);
    vec![
        case("the same camera takes every last colour", 0.0, seen(0), seen(0), 16, last),
        // Pixel i sees what pixel i + 1 saw; the right column saw nothing of it (off screen).
        case("the eye one cell right", 1.0, seen(1), seen(0), 16, |i| if i % 4 == 3 { colour(i) } else { last(i + 1) }),
        case("another cell and misses", 0.0, hits, then, 16, |i| if [5, 6, 9].contains(&i) { colour(i) } else { last(i) }),
        case("no last frame", 0.0, seen(0), Vec::new(), 0, colour),
    ]
}
