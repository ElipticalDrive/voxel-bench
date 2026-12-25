//! Known answers, derived by hand at the default knobs (focus 16, range 8, reach 2): every hit at
//! the focus gives the input (r 0); a flat colour stays flat at any distance (every window's
//! mean is the colour); one bright pixel k = (9/8, 9/4, 9/16) in the middle of a black 5 x 5
//! frame, every hit at t 24 (|24 - 16| / 8 = 1, r 1 everywhere): each pixel whose 3 x 3 window
//! holds the bright one (the middle 3 x 3) gives k/9 = (1/8, 1/4, 1/16), exact in f32, the
//! border ring stays black.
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
    Known { name, at: vec![], frames: vec![Frame { inputs: vec![given(colours), given(hits), given(view)], expect: vec![Some(Expect::stored(want))] }] }
}

pub fn answers() -> Vec<Known> {
    let (a, b, c) = ([0.3, 0.6, 0.9], [0.0, 1.0, 0.5], [2.0, 0.25, 0.125]);
    let g = [0.3, 0.6, 0.9];
    let (k, z, s) = ([1.125, 2.25, 0.5625], [0.0; 3], [0.125, 0.25, 0.0625]);
    let mut dot = vec![z; 25];
    dot[12] = k;
    let patch: Vec<Rgb> = (0..25).map(|i| if (1..4).contains(&(i % 5)) && (1..4).contains(&(i / 5)) { Rgb(s) } else { Rgb(z) }).collect();
    vec![
        case("every hit at the focus", 3, 2, vec![a, b, c, c, b, a], vec![16.0; 6], vec![a, b, c, c, b, a]),
        case("a flat colour at any distance", 3, 2, vec![g; 6], vec![0.0, 16.0, 30.0, 47.5, 100.0, 1e6], vec![g; 6]),
        case("one bright pixel at reach 1", 5, 5, dot, vec![24.0; 25], patch),
    ]
}
