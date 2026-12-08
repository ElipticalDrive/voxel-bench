//! Known answers, derived by hand at the default knobs (8 samples, strength 1/4 = 64/256, the
//! centre in the middle: pixel floor(w / 2) of a frame w wide; offsets round(|d| i / 28)). A flat
//! frame stays flat. A row of 5, 1 2 3 4 5 (centre pixel 2): pixel 2 stays (all its samples on
//! itself); pixel 0 (d = 2) has its last sample one step in (7/14 a half, towards the centre):
//! (7 + 2) / 8; pixel 1 (d = 1) none; pixel 4 (d = -2): (7 5 + 4) / 8. One bright pixel, 8 at 12 of
//! a row of 17 (centre 8): pixel 12 reaches itself with 4 samples (offsets 0 0 0 0 1 1 1 1), 13
//! reaches it with 5 (round(5 i / 28): 0 0 0 1 1 1 1 1), 14 with 1 (round(6 i / 28): last 2), 15
//! (round(7 i / 28) at most 2) and the rest not at all: 4 5 1. Every one is exact in f32.
use crate::edges::camera_data::View;
use crate::edges::field;
use crate::image::Rgb;
use mr_core::known::Known;

fn case(
    name: &'static str, w: u32, h: u32, colours: Vec<impl Into<Rgb>>, out: Vec<impl Into<Rgb>>,
) -> Known {
    let colours: Vec<Rgb> = colours.into_iter().map(Into::into).collect();
    let out: Vec<Rgb> = out.into_iter().map(Into::into).collect();
    field::map::case(name, View { w, h, ..View::EMPTY }, colours, out)
}

pub fn answers() -> Vec<Known> {
    let row = |v: &[f32]| v.iter().map(|&v| Rgb([v; 3])).collect::<Vec<Rgb>>();
    let mut dot = vec![0.0; 17];
    dot[12] = 8.0;
    let mut smear = vec![0.0; 17];
    (smear[12], smear[13], smear[14]) = (4.0, 5.0, 1.0);
    vec![
        case("a flat frame", 3, 3, vec![[0.25, 0.5, 2.0]; 9], vec![[0.25, 0.5, 2.0]; 9]),
        case("a ramp around the centre", 5, 1, row(&[1.0, 2.0, 3.0, 4.0, 5.0]), row(&[1.125, 2.0, 3.0, 4.0, 4.875])),
        case("a bright pixel", 17, 1, row(&dot), row(&smear)),
    ]
}
