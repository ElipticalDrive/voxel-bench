//! Known answers, derived by hand. Four samples brought to one pixel are their mean, (1 + 2 + 3 +
//! 6) / 4 = 3. Three pixels brought to two: each new one covers one and a half, so 3 6 9 gives (3 +
//! 6/2) / 1.5 = 4 and (6/2 + 9) / 1.5 = 8, along a row and down a column alike. Two brought to
//! three: each new one covers two thirds, the middle one a third of each, so 2 6 gives 2 4 6. One
//! pixel is itself however large the new picture; a picture at its own size too. Four by one
//! brought to two by two is halved along and doubled down. Channels apart.
use std::sync::Arc;

use crate::edges::camera_data::View;
use crate::edges::field::{Field, Value};
use crate::image::Rgb;
use mr_core::known::{Expect, Frame, Known, given};

fn case(name: &'static str, from: [u32; 2], to: [u32; 2], colours: &[[f32; 3]], want: &[[f32; 3]]) -> Known {
    let field = |c: &[[f32; 3]]| -> Value<Rgb> { Arc::new(Field { values: c.iter().map(|&c| Rgb(c)).collect() }) };
    let view = |[w, h]: [u32; 2]| given(View { w, h, ..View::EMPTY });
    let inputs = vec![given(field(colours)), view(from), view(to)];
    Known { name, at: vec![], frames: vec![Frame { inputs, expect: vec![Some(Expect::stored(field(want)))] }] }
}

pub fn answers() -> Vec<Known> {
    let grey = |v: &[f32]| v.iter().map(|&v| [v; 3]).collect::<Vec<_>>();
    let greys = |name, from, to, colours: &[f32], want: &[f32]| case(name, from, to, &grey(colours), &grey(want));
    vec![
        greys("four samples to a pixel", [2, 2], [1, 1], &[1.0, 2.0, 3.0, 6.0], &[3.0]),
        greys("a row of three to two", [3, 1], [2, 1], &[3.0, 6.0, 9.0], &[4.0, 8.0]),
        greys("a column of three to two", [1, 3], [1, 2], &[3.0, 6.0, 9.0], &[4.0, 8.0]),
        greys("two to three", [2, 1], [3, 1], &[2.0, 6.0], &[2.0, 4.0, 6.0]),
        greys("one pixel to six", [1, 1], [3, 2], &[0.7], &[0.7; 6]),
        greys("its own size", [2, 2], [2, 2], &[0.1, 0.2, 0.3, 0.4], &[0.1, 0.2, 0.3, 0.4]),
        greys("halved along, doubled down", [4, 1], [2, 2], &[1.0, 3.0, 5.0, 9.0], &[2.0, 7.0, 2.0, 7.0]),
        case("channels apart", [2, 1], [1, 1], &[[2.0, 0.0, 1.0], [0.0, 4.0, 1.0]], &[[1.0, 2.0, 1.0]]),
        greys("no pixels", [0, 0], [2, 1], &[], &[0.0, 0.0]),
    ]
}
