//! Known answers, derived by hand at the default knob (the 3x3 window). A single pixel stays:
//! its window is nine copies of itself. A bright dot on black (3x3) goes: one of nine in every
//! window. An edge, a dark row above two bright ones (3x3), stays: the top row's windows hold
//! three bright values of nine (the border repeats the dark row), the others six. A spike in a
//! row, 1/4 3 1/2 3/4: each window holds three copies of each of its column's neighbours, so the
//! first is 1/4 (six of nine), the spike's pixel 1/2, the third 3/4, the last 3/4.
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
    let (z, b) = ([0.0; 3], [1.0; 3]);
    let row = |v: &[f32]| v.iter().map(|&v| Rgb([v; 3])).collect::<Vec<Rgb>>();
    vec![
        case("one pixel", 1, 1, vec![[3.0, 0.5, 1.0]], vec![[3.0, 0.5, 1.0]]),
        case("a dot", 3, 3, vec![z, z, z, z, b, z, z, z, z], vec![z; 9]),
        case("an edge", 3, 3, vec![z, z, z, b, b, b, b, b, b], vec![z, z, z, b, b, b, b, b, b]),
        case("a spike in a row", 4, 1, row(&[0.25, 3.0, 0.5, 0.75]), row(&[0.25, 0.5, 0.75, 0.75])),
    ]
}
