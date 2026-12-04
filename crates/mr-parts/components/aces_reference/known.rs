//! Known answers, derived by hand: at 0 the numerator is 0; at 1, 2.54 / 3.16 = 127/158; at
//! 1/2, 0.6425 / 1.0425 = 257/417; at 10, 251.3 / 249.04 is over 1, taken as 1; a negative
//! channel is taken as 0.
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
    let one = (127.0_f64 / 158.0) as f32;
    let half = (257.0_f64 / 417.0) as f32;
    vec![
        case(
            "black, one, half, past white, negative",
            2,
            1,
            vec![[0.0, 1.0, 0.5], [10.0, -1.0, 1.0]],
            vec![[0.0, one, half], [1.0, 0.0, one]],
        ),
        case("one pixel", 1, 1, vec![[0.5, 0.5, 10.0]], vec![[half, half, 1.0]]),
    ]
}
