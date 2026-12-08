//! Known answers, derived by hand at the default radius (3: windows of 4 x 4 pixels). A single
//! pixel stays (each window is it sixteen times). Black and grey side by side stay apart: each
//! pixel's own side has a flat window. A grey pixel between two black ones: at the middle,
//! the two windows of either side hold three black columns and the grey one alike, so the first
//! (left and up) is taken, its mean a quarter of the grey; black beside it keeps a flat window.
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
    let (black, grey) = ([0.0; 3], [0.5; 3]);
    vec![
        case("one pixel", 1, 1, vec![[3.0, 0.5, 1.0]], vec![[3.0, 0.5, 1.0]]),
        case("an edge", 2, 1, vec![black, grey], vec![black, grey]),
        case("a thin line", 3, 1, vec![black, grey, black], vec![black, [0.125; 3], black]),
    ]
}
