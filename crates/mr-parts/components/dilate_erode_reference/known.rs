//! Known answers, derived by hand at the default knob (dilation). A single pixel stays: its
//! window is nine copies of itself. A bright dot in the middle of black (5x5) grows to the 3x3
//! square around it. A row 1/4 3 1/2 3/4 (4x1): each pixel's window holds its own and its two
//! neighbours' values (the ends repeating): 3 3 3 3/4. Channels apart: a pixel red, its
//! neighbour green (2x1): both become red and green at once.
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
    let mut dot = vec![[0.0; 3]; 25];
    dot[12] = [1.0; 3];
    let square = (0..25u32).map(|i| [((i % 5).abs_diff(2) <= 1 && (i / 5).abs_diff(2) <= 1) as u32 as f32; 3]);
    let row = |v: &[f32]| v.iter().map(|&v| Rgb([v; 3])).collect::<Vec<Rgb>>();
    vec![
        case("one pixel", 1, 1, vec![[3.0, 0.5, 1.0]], vec![[3.0, 0.5, 1.0]]),
        case("a dot", 5, 5, dot, square.collect()),
        case("a row", 4, 1, row(&[0.25, 3.0, 0.5, 0.75]), row(&[3.0, 3.0, 3.0, 0.75])),
        case("channels apart", 2, 1, vec![[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], vec![[1.0, 1.0, 0.0]; 2]),
    ]
}
