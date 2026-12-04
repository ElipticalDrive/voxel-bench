//! Known answers, derived by hand: 0 stays level 0 and 1 level 255 at every entry (the offset
//! (M + 1/2) / 16 is below 1), out of range is taken into [0, 1]; 1/2 is 127.5 levels, so it
//! becomes 128 where the offset is at least 1/2 (M >= 8) and 127 elsewhere. The first row's
//! entries are 0, 8, 2, 10; the first column's are 0, 12, 3, 15.
use std::sync::Arc;

use crate::edges::camera_data::View;
use crate::edges::colour8::Rgb8;
use crate::edges::field::{self, Field};
use crate::image::Rgb;
use mr_core::known::{Expect, Frame, Known, given};

fn case(name: &'static str, w: u32, h: u32, colours: Vec<Rgb>, levels: Vec<[u8; 3]>) -> Known {
    let colours: field::Value<Rgb> = Arc::new(Field { values: colours });
    let want: field::Value<Rgb8> = Arc::new(Field { values: levels.into_iter().map(Rgb8::of).collect() });
    Known { name, frames: vec![Frame { inputs: vec![given(colours), given(View { w, h, ..View::EMPTY })], expect: vec![Some(Expect::stored(want))] }] }
}

pub fn answers() -> Vec<Known> {
    vec![
        case(
            "a row: black, white, half, out of range",
            4,
            1,
            vec![[0.5, 0.0, 1.0], [0.5, 2.0, -1.0], [0.5, 0.5, 0.5], [0.5, 1.0, 0.0]],
            vec![[127, 0, 255], [128, 255, 0], [127, 127, 127], [128, 255, 0]],
        ),
        case(
            "a column: half",
            1,
            4,
            vec![[0.5, 0.5, 0.5]; 4],
            vec![[127, 127, 127], [128, 128, 128], [127, 127, 127], [128, 128, 128]],
        ),
    ]
}
