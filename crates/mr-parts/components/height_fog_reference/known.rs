//! Known answers, derived by hand at the default knobs: a miss, a hit at t 0 and a ray of no
//! direction give the colour back (no length through the fog); a colour equal to the sky's stays
//! itself at any distance and slope (c + (sky - c) s = c).
use std::sync::Arc;

use crate::edges::camera_data::View;
use crate::edges::field::{Field, Value};
use crate::edges::the_world::lighting::sky::Lights;
use crate::edges::ray_query::{Direction, Full, Hit};
use crate::image::Rgb;
use mr_core::known::{Expect, Frame, Known, given};

const SKY: Rgb = Rgb([0.5, 0.625, 0.75]);

fn case(name: &'static str, colours: Vec<impl Into<Rgb>>, hits: Vec<Hit<Full>>) -> Known {
    let colours: Vec<Rgb> = colours.into_iter().map(Into::into).collect();
    let w = colours.len() as u32;
    let want: Value<Rgb> = Arc::new(Field { values: colours.clone() });
    let colours: Value<Rgb> = Arc::new(Field { values: colours });
    let hits: Value<Hit<Full>> = Arc::new(Field { values: hits });
    let lights = Lights { sky: *SKY, sides: [1.0; 6] };
    let view = View { w, h: 1, ..View::EMPTY };
    let inputs = vec![given(colours), given(hits), given(lights), given(view)];
    Known { name, frames: vec![Frame { inputs, expect: vec![Some(Expect::stored(want))] }] }
}

pub fn answers() -> Vec<Known> {
    let along = |t: f32, d: [f32; 3]| Hit::<Full>::new(t, [0; 3], 1).with::<Direction>(|| d);
    let (a, b) = ([0.25, 0.5, 1.0], [0.0, 0.75, 2.0]);
    vec![
        case("no length through the fog", vec![a, b, a], vec![Hit::MISS, along(0.0, [0.0, 0.0, 1.0]), along(30.0, [0.0; 3])]),
        case(
            "the sky's colour at any distance",
            vec![SKY; 4],
            vec![along(1.0, [1.0, 0.0, 0.0]), along(50.0, [0.0, 0.6, 0.8]), along(200.0, [0.0, -0.6, 0.8]), along(8.0, [0.0, 1.0, 0.0])],
        ),
    ]
}
