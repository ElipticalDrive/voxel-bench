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
//!
//! A peak: greys (luma the grey) 0.875 0.25 0.875 over 0.5 0.625 0.5 over 0.375 0.25 0.375. The
//! middle pixel (range 0.375 against 0.109) is a peak over both pairs and the window's outer
//! lines all bend upward (0.25, 1.25, 0.25, 0.25 over their middles' doubles), so the rows' and
//! the columns' measures tie (both 2) and the edge runs along the rows: side north, mean
//! 0.4375, step 0.09375; both ways the sides' mean is 0.6875 at 1, an end, so the blend is
//! 1/2 - 1/2 = 0 and the pixel stays. Along the columns (the tie broken the other way) it would
//! be blended toward the west by 7/18. Only the middle pixel is asked.
use std::sync::Arc;

use crate::edges::camera_data::View;
use crate::edges::field::{self, Field};
use crate::image::Rgb;
use mr_core::known::{Expect, Frame, Known, given};

fn case(
    name: &'static str, w: u32, h: u32, colours: Vec<impl Into<Rgb>>, out: Vec<impl Into<Rgb>>,
) -> Known {
    let colours: Vec<Rgb> = colours.into_iter().map(Into::into).collect();
    let out: Vec<Rgb> = out.into_iter().map(Into::into).collect();
    field::map::case(name, View { w, h, ..View::EMPTY }, colours, out)
}

pub fn answers() -> Vec<Known> {
    let (k, z, q) = ([0.5, 1.0, 0.25], [0.0; 3], [0.375, 0.75, 0.1875]);
    vec![
        case("one pixel", 1, 1, vec![[3.0, 0.5, 1.0]], vec![[3.0, 0.5, 1.0]]),
        case("a straight edge", 3, 2, vec![z, z, z, k, k, k], vec![z, z, z, k, k, k]),
        case("a step", 6, 2, vec![z, z, z, z, z, z, z, z, k, k, k, z], vec![z, z, z, z, z, z, z, z, q, k, q, z]),
        peak(),
    ]
}

/// A peak whose rows' and columns' measures tie: its middle pixel stays.
fn peak() -> Known {
    let colours: Vec<Rgb> =
        [0.875, 0.25, 0.875, 0.5, 0.625, 0.5, 0.375, 0.25, 0.375].map(|v| Rgb([v; 3])).to_vec();
    let middle = |out: &field::Value<Rgb>| match out.values.get(4) {
        Some(&c) if c == Rgb([0.625; 3]) => vec![],
        got => vec![format!("the middle pixel is {got:?}, expected [0.625; 3]")],
    };
    let input: field::Value<Rgb> = Arc::new(Field { values: colours });
    let grid = View { w: 3, h: 3, ..View::EMPTY };
    let expect = vec![Some(Expect::asked(middle))];
    let frame = Frame { inputs: vec![given(input), given(grid)], expect };
    Known { name: "a peak whose measures tie", frames: vec![frame] }
}
