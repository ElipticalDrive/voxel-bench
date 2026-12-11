//! Known answers, derived by hand at the default weight 1/4, asked of the middle pixel of a 3x3
//! frame, whose neighbours are the whole frame: black in the middle and at the corners, white
//! elsewhere. Their YCoCg are (0, 0, 0) and (1, 0, 0): the box is Y 0..1, Co and Cg 0..0. A last
//! colour of (1, 0, 0), YCoCg (1/4, 1/2, -1/4), is held at (1/4, 0, 0), the grey of 1/4, blended
//! with the middle's black to 1/4 - 1/16 = 3/16. A last grey of 1/2, YCoCg (1/2, 0, 0), lies
//! inside: kept, 1/2 - 1/8 = 3/8. Every one is exact in f32.
use std::sync::Arc;

use crate::edges::camera_data::View;
use crate::edges::field::{self, Field};
use crate::image::Rgb;
use mr_core::known::{Expect, Frame, Known, given};

fn case(name: &'static str, last: [f32; 3], middle: [f32; 3]) -> Known {
    let field = |v: Vec<[f32; 3]>| -> field::Value<Rgb> { Arc::new(Field { values: v.into_iter().map(Rgb).collect() }) };
    let colours = [0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0].map(|c| [c; 3]).to_vec();
    let mut lasts = vec![[0.0; 3]; 9];
    lasts[4] = last;
    let view = View { w: 3, h: 3, ..View::EMPTY };
    let inputs = vec![given(field(colours)), given(field(lasts)), given(view)];
    let expect = Expect::asked(move |v: &field::Value<Rgb>| {
        let got = v.values.get(4).map(|c| c.0);
        if got == Some(middle) { vec![] } else { vec![format!("the middle pixel is {got:?}, not {middle:?}")] }
    });
    Known { name, frames: vec![Frame { inputs, expect: vec![Some(expect)] }] }
}

pub fn answers() -> Vec<Known> {
    vec![
        case("outside the box: held, taken back", [1.0, 0.0, 0.0], [0.1875; 3]),
        case("inside the box: kept", [0.5; 3], [0.375; 3]),
    ]
}
