//! Known answers, derived by hand at the default knobs (radius 2, falloff 8). A single pixel
//! stays. Black and grey side by side stay apart: their levels differ by 127, so each counts
//! nothing in the other's window. A row 0 x 0 with x = 9/512 (level 4, so every weight is the
//! tent's alone, 1 2 3 2 1 across, the rows alike): the middle is 3 x / 9 = 3/512, each end
//! 2 x / 9 = 1/256.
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
    let (black, grey, x) = ([0.0; 3], [0.5; 3], 9.0 / 512.0);
    vec![
        case("one pixel", 1, 1, vec![[3.0, 0.5, 1.0]], vec![[3.0, 0.5, 1.0]]),
        case("an edge", 2, 1, vec![black, grey], vec![black, grey]),
        case("a faint line", 3, 1, vec![black, [x; 3], black], vec![[1.0 / 256.0; 3], [3.0 / 512.0; 3], [1.0 / 256.0; 3]]),
    ]
}
