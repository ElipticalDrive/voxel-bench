//! Known answers, derived by hand at the default knobs. A single pixel and a straight edge
//! (one row dark, the next lit) stay: the pixel's range is 0; along the straight edge the sides'
//! mean never leaves the pixel's and its side's, so both ends lie at the search's length and the
//! blend is 1/2 - 8 / 16 = 0. A step: a dark row over a row lit at pixels 2 to 4 of 6 (colour k,
//! luma L). Pixel 2 of the lit row: rows' measure 3L against the columns' 3L, so the edge runs
//! along the row, its side the dark pixel above (step L against 0), mean L/2; to the left the
//! sides' mean is 0, L/2 off: an end at 1; to the right it is L/2 at 3 and 4, 0 at 5: an end at
//! 3. The nearer end's difference is negative, the pixel's luma above the mean: blended by
//! 1/2 - 1/4 toward black, 3/4 k. Pixel 4 likewise mirrored; pixel 3 has its ends at 2 and 2
//! (blend 0); the dark pixels' nearer ends lie on their own side (none). Every one is exact in
//! f32.
use crate::edges::camera_data::View;
use crate::edges::field;
use crate::image::Rgb;
use mr_core::known::Known;

fn case(name: &'static str, w: u32, h: u32, colours: Vec<Rgb>, out: Vec<Rgb>) -> Known {
    field::map::case(name, View { w, h, ..View::EMPTY }, colours, out)
}

pub fn answers() -> Vec<Known> {
    let (k, z, q) = ([0.5, 1.0, 0.25], [0.0; 3], [0.375, 0.75, 0.1875]);
    vec![
        case("one pixel", 1, 1, vec![[3.0, 0.5, 1.0]], vec![[3.0, 0.5, 1.0]]),
        case("a straight edge", 3, 2, vec![z, z, z, k, k, k], vec![z, z, z, k, k, k]),
        case("a step", 6, 2, vec![z, z, z, z, z, z, z, z, k, k, k, z], vec![z, z, z, z, z, z, z, z, q, k, q, z]),
    ]
}
