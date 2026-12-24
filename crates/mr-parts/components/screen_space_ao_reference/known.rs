//! Known answers, derived by hand at the default knobs (reach 2, so m = 25; bias 0.25; range 4;
//! strength 64, of 128ths: 1/2), every colour white: a flat distance image gives the input; one pixel at t 8 in
//! the middle of a 7 x 7 frame at t 10 (2 nearer: an occluder) darkens each pixel of its 5 x 5
//! window but itself to 1 - 0.5 / 25 = 0.98, the outer ring and itself stay 1; a step in an 8 x 3
//! frame, columns 0 to 3 at t 8 and 4 to 7 at t 10: the far column 4 holds near columns 2 and 3
//! in its window, five rows each (the rows clamped), n 10, 1 - 0.5 10 / 25 = 0.8; column 5 holds
//! column 3, n 5, 0.9; columns 6 and 7 and the near side stay 1; the same step 6 high (t 4
//! against 10), more than range: nothing.
use std::sync::Arc;

use crate::edges::camera_data::View;
use crate::edges::field::{Field, Value};
use crate::edges::ray_query::{Full, Hit};
use crate::image::Rgb;
use mr_core::known::{Expect, Frame, Known, given};

fn case(name: &'static str, w: u32, h: u32, colours: Vec<impl Into<Rgb>>, t: Vec<f32>, out: Vec<impl Into<Rgb>>) -> Known {
    let colours: Vec<Rgb> = colours.into_iter().map(Into::into).collect();
    let out: Vec<Rgb> = out.into_iter().map(Into::into).collect();
    let colours: Value<Rgb> = Arc::new(Field { values: colours });
    let hits: Vec<Hit<Full>> = t.into_iter().map(|t| Hit::new(t, [0; 3], 1).orientation(|| [0.0, 0.0, 1.0])).collect();
    let hits = crate::edges::ray_query::laid::of(&hits);
    let want: Value<Rgb> = Arc::new(Field { values: out });
    let view = View { w, h, ..View::EMPTY };
    Known { name, frames: vec![Frame { inputs: vec![given(colours), given(hits), given(view)], expect: vec![Some(Expect::stored(want))] }] }
}

/// White, or grey `v`.
fn grey(v: f32) -> Rgb {
    Rgb([v; 3])
}

pub fn answers() -> Vec<Known> {
    let (a, b, c) = ([0.3, 0.6, 0.9], [0.0, 1.0, 0.5], [2.0, 0.25, 0.125]);
    let one = grey(1.0);
    let dot_t: Vec<f32> = (0..49).map(|i| if i == 24 { 8.0 } else { 10.0 }).collect();
    let dot: Vec<Rgb> = (0..49)
        .map(|i: i32| {
            let (x, y) = (i % 7, i / 7);
            if i == 24 || (x - 3).abs() > 2 || (y - 3).abs() > 2 { one } else { grey(0.98) }
        })
        .collect();
    let step = |near: f32| (0..24).map(|i| if i % 8 < 4 { near } else { 10.0 }).collect::<Vec<f32>>();
    let stepped: Vec<Rgb> = (0..24).map(|i| [one, one, one, one, grey(0.8), grey(0.9), one, one][i % 8]).collect();
    vec![
        case("a flat distance image", 3, 2, vec![a, b, c, c, b, a], vec![10.0; 6], vec![a, b, c, c, b, a]),
        case("one near pixel in a far flat image", 7, 7, vec![one; 49], dot_t, dot),
        case("a step: the far side darkened", 8, 3, vec![one; 24], step(8.0), stepped),
        case("a step higher than range", 8, 3, vec![one; 24], step(4.0), vec![one; 24]),
    ]
}
