//! Known answers, derived by hand at the default strength 1/2: a single pixel is the centre
//! (scale 1); in a 2x2 frame every centre is at u, v = ±1/2, d² = 1/4, scale 7/8; in a 4x1 row
//! u = -3/4, -1/4, 1/4, 3/4 and v = 0, d² = 9/32 or 1/32, scale 55/64 or 63/64. Every one is
//! exact in f32.
use std::sync::Arc;

use crate::edges::camera_data::View;
use crate::edges::field::{self, Field};
use crate::image::Rgb;
use mr_core::known::{Expect, Frame, Known, given};

fn case(
    name: &'static str, w: u32, h: u32, colours: Vec<impl Into<Rgb>>, out: Vec<impl Into<Rgb>>,
) -> Known {
    let colours: Vec<Rgb> = colours.into_iter().map(Into::into).collect();
    let out: Vec<Rgb> = out.into_iter().map(Into::into).collect();
    let colours: field::Value<Rgb> = Arc::new(Field { values: colours });
    let want: field::Value<Rgb> = Arc::new(Field { values: out });
    Known { name, at: vec![], frames: vec![Frame { inputs: vec![given(colours), given(View { w, h, ..View::EMPTY })], expect: vec![Some(Expect::stored(want))] }] }
}

pub fn answers() -> Vec<Known> {
    let (a, b) = (55.0 / 64.0, 63.0 / 64.0);
    vec![
        case("one pixel", 1, 1, vec![[1.0, 2.0, -1.0]], vec![[1.0, 2.0, -1.0]]),
        case("2x2", 2, 2, vec![[1.0, 2.0, 0.0]; 4], vec![[0.875, 1.75, 0.0]; 4]),
        case("a row", 4, 1, vec![[1.0, 1.0, 1.0]; 4], vec![[a, a, a], [b, b, b], [b, b, b], [a, a, a]]),
    ]
}
