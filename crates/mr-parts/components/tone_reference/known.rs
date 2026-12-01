//! Known answers, derived by hand at the default white 2 (w² = 4): c (1 + c / 4) / (1 + c) is
//! 0 at 0, 1 · 1.25 / 2 = 0.625 at 1, 2 · 1.5 / 3 = 1 at 2 (white becomes 1), 3 · 1.75 / 4 =
//! 1.3125 at 3, 0.5 · 1.125 / 1.5 = 0.375 at 0.5; a negative channel is taken as 0. Every one
//! is exact in f32.
use std::sync::Arc;

use crate::edges::camera_data::View;
use crate::edges::field::{self, Field};
use crate::image::Rgb;
use mr_core::known::{Expect, Frame, Known, given};

fn case(name: &'static str, w: u32, h: u32, colours: Vec<Rgb>, toned: Vec<Rgb>) -> Known {
    let colours: field::Value<Rgb> = Arc::new(Field { values: colours });
    let want: field::Value<Rgb> = Arc::new(Field { values: toned });
    Known { name, frames: vec![Frame { inputs: vec![given(colours), given(View { w, h, ..View::EMPTY })], expect: vec![Some(Expect::stored(want))] }] }
}

pub fn answers() -> Vec<Known> {
    vec![
        case(
            "black, white, below and above white, negative",
            2,
            2,
            vec![[0.0, 1.0, 2.0], [3.0, 0.5, -1.0], [2.0, 2.0, 2.0], [-0.5, 0.0, 1.0]],
            vec![[0.0, 0.625, 1.0], [1.3125, 0.375, 0.0], [1.0, 1.0, 1.0], [0.0, 0.0, 0.625]],
        ),
        case("one pixel", 1, 1, vec![[1.0, 3.0, 0.5]], vec![[0.625, 1.3125, 0.375]]),
    ]
}
