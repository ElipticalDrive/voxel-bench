//! Known answers, derived by hand at the default knob (strength 1). A single pixel stays: its
//! window is flat. A flat grey row stays. Greys g a power of two have the luma g exactly in f32
//! (that of 1 is 1). A row 0 0 1/2 1/2: the columns either side of the second and third pixels
//! differ by 4 lumas, 2, past 1: both black (the second was already); the first and last see no
//! step and stay. A step of 1/8 (a measure of 4 · 1/8 = 1/2) keeps half of the pixel at it.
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
    let grey = |v: &[f32]| v.iter().map(|&v| Rgb([v; 3])).collect::<Vec<Rgb>>();
    let small = grey(&[0.0, 0.0, 0.125, 0.125]);
    vec![
        case("one pixel", 1, 1, vec![[3.0, 0.5, 1.0]], vec![[3.0, 0.5, 1.0]]),
        case("a flat row", 3, 1, grey(&[0.25; 3]), grey(&[0.25; 3])),
        case("a step", 4, 1, grey(&[0.0, 0.0, 0.5, 0.5]), grey(&[0.0, 0.0, 0.0, 0.5])),
        case("a small step", 4, 1, small, grey(&[0.0, 0.0, 0.0625, 0.125])),
    ]
}
