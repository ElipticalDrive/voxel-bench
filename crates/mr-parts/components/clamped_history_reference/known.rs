//! Known answers, derived by hand at the default weight 1/4 (`h + (c - h) / 4`, `h` the last
//! colour held within the range of the pixel's row neighbours and itself, the rows above and
//! below being the edge's own). A row of three, channel 0: 0 1 1/2 over last 1/2 2 3/4: the first's
//! range is 0..1, 1/2 inside, giving 3/8; the middle's 0..1 holds 2 at 1, giving 1; the last's
//! 1/2..1 holds 3/4, giving 11/16. Channel 1: 1 0 0 over last -1 1/2 1/4: -1 held at 0, giving 1/4;
//! 1/2 inside 0..1, giving 3/8; the last's range is 0..0, 1/4 held at 0, giving 0. Channel 2: 1/2
//! everywhere over 1/2: 1/2. One pixel of 1/2 over a last of 1: its range is itself, 1/2.
//! Every one is exact in f32.
use std::sync::Arc;

use crate::edges::camera_data::View;
use crate::edges::field::{self, Field};
use crate::image::Rgb;
use mr_core::known::{Expect, Frame, Known, given};

fn case(name: &'static str, w: u32, h: u32, colours: Vec<[f32; 3]>, last: Vec<[f32; 3]>, blended: Vec<[f32; 3]>) -> Known {
    let field = |v: Vec<[f32; 3]>| -> field::Value<Rgb> { Arc::new(Field { values: v.into_iter().map(Rgb).collect() }) };
    let view = View { w, h, ..View::EMPTY };
    let inputs = vec![given(field(colours)), given(field(last)), given(view)];
    Known { name, frames: vec![Frame { inputs, expect: vec![Some(Expect::stored(field(blended)))] }] }
}

pub fn answers() -> Vec<Known> {
    vec![
        case(
            "a row: held below, inside, above, within a flat range",
            3,
            1,
            vec![[0.0, 1.0, 0.5], [1.0, 0.0, 0.5], [0.5, 0.0, 0.5]],
            vec![[0.5, -1.0, 0.5], [2.0, 0.5, 0.5], [0.75, 0.25, 0.5]],
            vec![[0.375, 0.25, 0.5], [1.0, 0.375, 0.5], [0.6875, 0.0, 0.5]],
        ),
        case("one pixel", 1, 1, vec![[0.5; 3]], vec![[1.0; 3]], vec![[0.5; 3]]),
    ]
}
