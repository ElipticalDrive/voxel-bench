//! Known answers, derived by hand at the default weight 1/4 (`h + (c - h) / 4`, `h` the last
//! colour held within the range of the pixel's row neighbours and itself, the rows above and
//! below being the edge's own). A row of three, channel 0: 0 1 1/2 over last 1/2 2 3/4: the first's
//! range is 0..1, 1/2 inside, giving 3/8; the middle's 0..1 holds 2 at 1, giving 1; the last's
//! 1/2..1 holds 3/4, giving 11/16. Channel 1: 1 0 0 over last -1 1/2 1/4: -1 held at 0, giving 1/4;
//! 1/2 inside 0..1, giving 3/8; the last's range is 0..0, 1/4 held at 0, giving 0. Channel 2: 1/2
//! everywhere over 1/2: 1/2. One pixel of 1/2 over a last of 1: its range is itself, 1/2.
//! Every one is exact in f32.
//!
//! In YCoCg (the mode `ycocg` of the knob `space`), asked of the middle pixel of a 3x3 frame,
//! whose neighbours are the whole frame: black in the middle and at the corners, white
//! elsewhere. Their YCoCg are (0, 0, 0) and (1, 0, 0): the box is Y 0..1, Co and Cg 0..0. A last
//! colour of (1, 0, 0), YCoCg (1/4, 1/2, -1/4), is held at (1/4, 0, 0), the grey of 1/4, blended
//! with the middle's black to 1/4 - 1/16 = 3/16 (in RGB its red would be kept). A last grey of
//! 1/2, YCoCg (1/2, 0, 0), lies inside: kept, 1/2 - 1/8 = 3/8. Every one is exact in f32.
//!
//! The node is made with its knobs' defaults ([`mr_core::known`]): [`answers`] are those of the
//! default space; the test below runs each space's on a node made in it.
use std::sync::Arc;

use crate::edges::camera_data::View;
use crate::edges::field::space::Space;
use crate::edges::field::{self, Field};
use crate::image::Rgb;
use mr_core::known::{Expect, Frame, Known, given};

fn case(name: &'static str, w: u32, h: u32, colours: Vec<[f32; 3]>, last: Vec<[f32; 3]>, blended: Vec<[f32; 3]>) -> Known {
    let field = |v: Vec<[f32; 3]>| -> field::Value<Rgb> { Arc::new(Field { values: v.into_iter().map(Rgb).collect() }) };
    let view = View { w, h, ..View::EMPTY };
    let inputs = vec![given(field(colours)), given(field(last)), given(view)];
    Known { name, frames: vec![Frame { inputs, expect: vec![Some(Expect::stored(field(blended)))] }] }
}

/// A case asked of the middle pixel of the 3x3 frame of black and white above, its last colour
/// `last`.
fn middle(name: &'static str, last: [f32; 3], middle: [f32; 3]) -> Known {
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

/// The answers of the default space.
pub fn answers() -> Vec<Known> {
    answers_in(Space::Rgb)
}

/// The answers in `space`.
fn answers_in(space: Space) -> Vec<Known> {
    match space {
        Space::Rgb => rgb(),
        Space::YCoCg => vec![
            middle("outside the box: held, taken back", [1.0, 0.0, 0.0], [0.1875; 3]),
            middle("inside the box: kept", [0.5; 3], [0.375; 3]),
        ],
    }
}

fn rgb() -> Vec<Known> {
    vec![
        case(
            "a row: held below, inside, above, within a flat range",
            3,
            1,
            vec![[0.0, 1.0, 0.5], [1.0, 0.0, 0.5], [0.5, 0.0, 0.5]],
            vec![[0.5, -1.0, 0.5], [2.0, 0.5, 0.5], [0.75, 0.25, 0.5]],
            vec![[0.375, 0.25, 0.5], [1.0, 0.375, 0.5], [0.6875, 0.0, 0.5]],
        ),
        case("one pixel", 1, 1, vec![[0.5; 3]], vec![[1.0; 3]], vec![[0.5; 3]]),
    ]
}

#[cfg(test)]
mod tests {
    use super::{Space, answers_in};
    use mr_core::known::run;

    /// Every mode of the knob `space` gives its answers, on a node made in it.
    #[test]
    fn every_space_gives_its_answers() {
        let c = super::super::component();
        let k = c.knobs.iter().position(|k| k.name == "space").expect("a knob `space`");
        for m in c.knobs[k].modes {
            let mut set = c.clone();
            set.knobs[k].default = m.value;
            for known in answers_in(Space::of(m.value)) {
                run(&set, &known).unwrap_or_else(|e| panic!("space {}: {e}", m.name));
            }
        }
    }
}
