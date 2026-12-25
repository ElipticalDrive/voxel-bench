//! Known answers, derived by hand at the default weight 1/4: last + (c - last) / 4 is 1/4 for
//! colour 1 over a black last frame (the first frame), 3/4 for colour 0 over a last 1, the
//! colour itself where both agree, 1.75 for colour 1 over a last 2, -0.25 for colour -1 over
//! black (negative colours blended as they are). Every one is exact in f32.
use std::sync::Arc;

use crate::edges::camera_data::View;
use crate::edges::field::{self, Field};
use crate::image::Rgb;
use mr_core::known::{Expect, Frame, Known, given};

fn case(name: &'static str, w: u32, h: u32, colours: Vec<impl Into<Rgb>>, last: Vec<impl Into<Rgb>>, blended: Vec<impl Into<Rgb>>) -> Known {
    let colours: Vec<Rgb> = colours.into_iter().map(Into::into).collect();
    let last: Vec<Rgb> = last.into_iter().map(Into::into).collect();
    let blended: Vec<Rgb> = blended.into_iter().map(Into::into).collect();
    let colours: field::Value<Rgb> = Arc::new(Field { values: colours });
    let last: field::Value<Rgb> = Arc::new(Field { values: last });
    let want: field::Value<Rgb> = Arc::new(Field { values: blended });
    let view = View { w, h, ..View::EMPTY };
    Known { name, at: vec![], frames: vec![Frame { inputs: vec![given(colours), given(last), given(view)], expect: vec![Some(Expect::stored(want))] }] }
}

pub fn answers() -> Vec<Known> {
    vec![
        case(
            "black last frame, equal, brighter and darker last, negative",
            2,
            2,
            vec![[1.0, 0.0, 0.5], [1.0, 2.0, -1.0], [0.0, 0.0, 0.0], [4.0, 1.0, 0.25]],
            vec![[0.0, 1.0, 0.5], [2.0, 2.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.25]],
            vec![[0.25, 0.75, 0.5], [1.75, 2.0, -0.25], [0.0, 0.0, 0.0], [1.0, 0.25, 0.25]],
        ),
        case("one pixel", 1, 1, vec![[1.0, 0.0, 3.0]], vec![[1.0, 1.0, 1.0]], vec![[1.0, 0.75, 1.5]]),
    ]
}
