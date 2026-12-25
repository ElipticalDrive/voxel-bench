//! Known answers, derived by hand: the hits cast at every pixel of tiny frames, each to be found
//! where it was cast, at the pixels of odd x + y (which a technique may not read) too.
use crate::edges::camera_data::View;
use crate::edges::ray_query::{Full, Hit, laid};
use mr_core::known::{Expect, Frame, Known, given};

/// A hit at `t` in cell `x` of a row, on a face towards `n`, of `material`.
fn hit(t: f32, x: i32, n: [f32; 3], material: u16) -> Hit<Full> {
    Hit::new(t, [x, 0, 0], material).orientation(|| n)
}

fn case(name: &'static str, w: u32, h: u32, hits: Vec<Hit<Full>>, filled: Vec<Hit<Full>>) -> Known {
    let (input, want) = (given(laid::of(&hits)), Expect::stored(laid::of(&filled)));
    Known { name, at: vec![], frames: vec![Frame { inputs: vec![input, given(View { w, h, ..View::EMPTY })], expect: vec![Some(want)] }] }
}

pub fn answers() -> Vec<Known> {
    let up = [0.0, 1.0, 0.0];
    let wall = |x| hit(8.0, x, [0.0, 0.0, 1.0], 1);
    // A post one pixel wide before a wall: nearer, of another cell, face and material than the
    // hits left, above, right and below it.
    let post = hit(2.0, 7, up, 3);
    let (a, b) = (hit(1.0, 1, up, 1), hit(2.0, 2, up, 2));
    vec![
        // w w w
        // w w p     (p at x + y = 3, not cast for a technique)
        // w w w
        case(
            "a hit unlike its neighbours",
            3,
            3,
            vec![wall(0), wall(1), wall(2), wall(0), wall(1), post, wall(0), wall(1), wall(2)],
            vec![wall(0), wall(1), wall(2), wall(0), wall(1), post, wall(0), wall(1), wall(2)],
        ),
        case("a miss between hits", 3, 1, vec![a, Hit::MISS, b], vec![a, Hit::MISS, b]),
        case("a hit between misses", 1, 3, vec![Hit::MISS, b, Hit::MISS], vec![Hit::MISS, b, Hit::MISS]),
        case("one pixel", 1, 1, vec![a], vec![a]),
    ]
}
