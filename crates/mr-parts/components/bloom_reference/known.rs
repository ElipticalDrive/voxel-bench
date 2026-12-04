//! Known answers, derived by hand at the default threshold 1: a single pixel is its every
//! neighbour, so 3 (brightness 2) becomes 3 + 2 = 5 and 0.5 (none) stays. A row of five with
//! brightness 1 at the middle only (colour 2): one row, so the column pass keeps the row pass's
//! sums; the row pass gives 1/16, 4/16, 6/16, 4/16, 1/16. A row of two, brightness 1 at the
//! left: the left pixel's window holds it three times (x - 2 and x - 1 are the edge's), 1 + 4 +
//! 6 = 11/16; the right one's twice (1 + 4 = 5/16). Every one is exact in f32.
use std::sync::Arc;

use crate::edges::camera_data::View;
use crate::edges::field::{self, Field};
use crate::image::Rgb;
use mr_core::known::{Expect, Frame, Known, given};

fn case(name: &'static str, w: u32, h: u32, colours: Vec<Rgb>, out: Vec<Rgb>) -> Known {
    let colours: field::Value<Rgb> = Arc::new(Field { values: colours });
    let want: field::Value<Rgb> = Arc::new(Field { values: out });
    Known { name, frames: vec![Frame { inputs: vec![given(colours), given(View { w, h, ..View::EMPTY })], expect: vec![Some(Expect::stored(want))] }] }
}

pub fn answers() -> Vec<Known> {
    let g = |b: f32| [b, 0.0, 0.5];
    vec![
        case("one pixel", 1, 1, vec![[3.0, 0.5, 1.0]], vec![[5.0, 0.5, 1.0]]),
        case(
            "a row of five, bright at the middle",
            5,
            1,
            vec![g(0.0), g(0.0), g(2.0), g(0.0), g(0.0)],
            vec![g(0.0625), g(0.25), g(2.375), g(0.25), g(0.0625)],
        ),
        case("a row of two, bright at the edge", 2, 1, vec![g(2.0), g(0.0)], vec![g(2.6875), g(0.3125)]),
    ]
}
