//! Known answers, derived by hand at the default weight 1/4 and gamma 1, asked of the middle
//! pixel of a 3x3 frame, whose neighbours are the whole frame. Channel 0 holds 1 0 5/8 5/8 1/2
//! 3/8 3/8 1/2 1/2: mean 1/2, the squared distances 1/4 1/4 and four of 1/64 summing to 9/16,
//! so sigma is 1/4; channels 1 and 2 are 1/2 throughout (sigma 0). A last colour of
//! (1, 1/2, 1/2) is 2 sigma off on channel 0 and on the mean elsewhere: halved towards the mean,
//! (3/4, 1/2, 1/2), blended with the middle's 1/2 to 3/4 - 1/16 = 11/16 on channel 0, 1/2
//! elsewhere. A last colour of (5/8, 1/2, 1/2) lies inside: kept, 5/8 - 1/32 = 19/32. A last
//! colour of (1/2, 1, 1/2) is off the mean where sigma is 0: put on the mean, 1/2 throughout.
//! Every one is exact in f32.
//!
//! In YCoCg (the mode `ycocg` of the knob `space`), on two frames. Greys of the values of
//! channel 0 above: Y as channel 0 there (mean 1/2, sigma 1/4), Co and Cg 0 throughout (sigma
//! 0). A last colour of (1, 0, 0), YCoCg (1/4, 1/2, -1/4), is off the mean where sigma is 0: put
//! on the mean, the grey of 1/2 (in RGB, 2 sigma off on each channel, it would be halved
//! towards the mean). Colours (1/2 + co, 1/2, 1/2 - co), YCoCg (1/2, co, 0), co 1/4 -1/4 1/16
//! 1/16 0 -1/16 -1/16 0 0: mean 0, the squared distances summing to 9/64, so sigma is 1/8. A
//! last colour of (1, 1/2, 0), YCoCg (1/2, 1/2, 0), is 4 sigma off on Co and on the mean
//! elsewhere: quartered, Co 1/8, the colour (5/8, 1/2, 3/8), blended with the middle's grey of
//! 1/2 to (5/8 - 1/32, 1/2, 3/8 + 1/32) = (19/32, 1/2, 13/32). Every one is exact in f32.
use std::sync::Arc;

use crate::edges::camera_data::View;
use crate::edges::field::{self, Field};
use crate::image::Rgb;
use mr_core::known::{Expect, Frame, Known, given};

/// Channel 0 of the frame of the first cases.
const SPREAD: [f32; 9] = [1.0, 0.0, 0.625, 0.625, 0.5, 0.375, 0.375, 0.5, 0.5];

fn case(name: &'static str, last: [f32; 3], middle: [f32; 3]) -> Known {
    in_frame(name, SPREAD.map(|c| [c, 0.5, 0.5]), last, middle)
}

/// A case asked of the middle pixel of the 3x3 frame `colours`, its last colour `last`.
fn in_frame(name: &'static str, colours: [[f32; 3]; 9], last: [f32; 3], middle: [f32; 3]) -> Known {
    let field = |v: Vec<[f32; 3]>| -> field::Value<Rgb> { Arc::new(Field { values: v.into_iter().map(Rgb).collect() }) };
    let colours = colours.to_vec();
    let mut lasts = vec![[0.0; 3]; 9];
    lasts[4] = last;
    let view = View { w: 3, h: 3, ..View::EMPTY };
    let inputs = vec![given(field(colours)), given(field(lasts)), given(view)];
    let expect = Expect::asked(move |v: &field::Value<Rgb>| {
        let got = v.values.get(4).map(|c| c.0);
        if got == Some(middle) { vec![] } else { vec![format!("the middle pixel is {got:?}, not {middle:?}")] }
    });
    Known { name, at: vec![], frames: vec![Frame { inputs, expect: vec![Some(expect)] }] }
}

/// The answers in either space.
pub fn answers() -> Vec<Known> {
    rgb().into_iter().chain(ycocg()).collect()
}

/// The answers in YCoCg.
fn ycocg() -> Vec<Known> {
    let co = [0.25, -0.25, 0.0625, 0.0625, 0.0, -0.0625, -0.0625, 0.0, 0.0].map(|co| [0.5 + co, 0.5, 0.5 - co]);
    [
        in_frame("off where sigma is 0: on the mean", SPREAD.map(|c| [c; 3]), [1.0, 0.0, 0.0], [0.5; 3]),
        in_frame("four sigma off: quartered towards the mean", co, [1.0, 0.5, 0.0], [0.59375, 0.5, 0.40625]),
    ]
    .map(|known| Known { at: vec![("space", "ycocg")], ..known })
    .into()
}

/// The answers in the default space, RGB.
fn rgb() -> Vec<Known> {
    vec![
        case("two sigma off: halved towards the mean", [1.0, 0.5, 0.5], [0.6875, 0.5, 0.5]),
        case("inside the box: kept", [0.625, 0.5, 0.5], [0.59375, 0.5, 0.5]),
        case("off where sigma is 0: on the mean", [0.5, 1.0, 0.5], [0.5, 0.5, 0.5]),
    ]
}
