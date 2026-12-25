//! Known answers, derived by hand, on a 4 x 3 frame: the only pixel not cast with all four
//! neighbours inside it is (2, 1), filled along a vertical depth edge (the pair above and
//! below); the others, at the border, take their nearest neighbour.
use crate::edges::camera_data::View;
use crate::edges::ray_query::{Full, Hit, laid};
use mr_core::known::{Expect, Frame, Known, given};

fn hit(t: f32) -> Hit<Full> {
    Hit::new(t, [t as i32, 0, 0], 1).orientation(|| [0.0, 0.0, 1.0])
}

pub fn answers() -> Vec<Known> {
    let (n, f, junk) = (hit(1.0), hit(9.0), hit(0.25));
    // n - f -        n n f f
    // - n - f   ->   n n f f     ((2, 1): left n, right f, above and below f)
    // n - f -        n n f f
    let hits = [n, junk, f, junk, junk, n, junk, f, n, junk, f, junk];
    let filled = [n, n, f, f, n, n, f, f, n, n, f, f];
    let (input, want) = (given(laid::of(&hits)), Expect::stored(laid::of(&filled)));
    let view = given(View { w: 4, h: 3, ..View::EMPTY });
    vec![Known { name: "a vertical depth edge", at: vec![], frames: vec![Frame { inputs: vec![input, view], expect: vec![Some(want)] }] }]
}
