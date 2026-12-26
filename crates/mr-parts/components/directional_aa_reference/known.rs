//! Known answers, derived by hand at the default knobs (threshold 1/16, reach 2, strength 1: the
//! output is the mean of the five pixels along the edge, clamped at the frame's border). Here
//! k = (5/8, 5/4, 5/16), luma L about 0.96. A flat field stays: both second differences are 0.
//! A straight horizontal step (a row of 0 over a row of k) stays: at each pixel the column's
//! second difference is L and the row's 0, so the line is the pixel's own row, of its own colour
//! throughout: blurred along itself. A one-pixel stair: rows 0 0 k k over 0 k k k. The dark
//! corner (pixel 1 of the top row): north itself (the border), south k, west 0, east k: both
//! second differences L, so the line is its row, x = -1 ..= 3 clamped: 0 0 0 k k, mean 2k/5.
//! The lit corner (pixel 1 of the lower row): north 0, south itself, west 0, east k: both
//! |0 + k - 2k| = L, its row again, 0 0 k k k: 3k/5. Pixel 2 of the top row (west 0, east,
//! north and south k): the row's L, the column's 0, so the line is its column, k throughout.
//! Pixel 0 of the lower row: the row's L (east k), the column's 0, its column, 0 throughout.
//! The others are flat around. A tie of greys: the middle pixel 1, west 0, east and north 1, south
//! 2; both second differences, 0 + 1 - 2 and 1 + 2 - 2, are 1 in size, so the line is its row, 0 0
//! 1 1 1: 3/5 (its column, 1 1 1 2 2, would give 7/5). Only the middle pixel is asked. 2k/5 =
//! (1/4, 1/2, 1/8) and 3k/5 = (3/8, 3/4, 3/16), exact in f32. A short edge at a reach of 4: beside
//! a column of 0, a column of 0 0 1 1 1 1 1 0 0; its middle pixel, west 0, east itself, north and
//! south 1: the row's second difference 1, the column's 0, so the line is its column, the five
//! pixels 1 of the edge, as the reach is held to 2: 1 (nine pixels would give 5/9).
use crate::edges::camera_data::View;
use crate::edges::field;
use crate::image::Rgb;
use mr_core::known::Known;

fn case(
    name: &'static str, w: u32, h: u32, colours: Vec<impl Into<Rgb>>, out: Vec<impl Into<Rgb>>,
) -> Known {
    field::map::case::<Rgb, Rgb, _>(name, View { w, h, ..View::EMPTY }, colours, out)
}

pub fn answers() -> Vec<Known> {
    let (k, z) = ([0.625, 1.25, 0.3125], [0.0; 3]);
    let (dark, lit) = ([0.25, 0.5, 0.125], [0.375, 0.75, 0.1875]);
    let g = [0.3, 0.6, 0.9];
    let edge: Vec<f32> = [0, 0, 1, 1, 1, 1, 1, 0, 0].iter().flat_map(|&v| [0.0, v as f32]).collect();
    let short = field::map::greys("a short edge at a long reach", View { w: 2, h: 9, ..View::EMPTY }, &edge, 9, 1.0);
    vec![
        case("a flat field", 3, 2, vec![g; 6], vec![g; 6]),
        case("a straight horizontal step", 4, 2, vec![z, z, z, z, k, k, k, k], vec![z, z, z, z, k, k, k, k]),
        case("a one-pixel stair", 4, 2, vec![z, z, k, k, z, k, k, k], vec![z, dark, k, k, z, lit, k, k]),
        field::map::greys("a tie of its row and its column", View { w: 3, h: 3, ..View::EMPTY }, &[1.0, 1.0, 1.0, 0.0, 1.0, 1.0, 1.0, 2.0, 1.0], 4, 0.6),
        Known { at: vec![("reach", "4")], ..short },
    ]
}
