//! Known answers, derived by hand at the default knobs (threshold 1/16, reach 4). Here
//! k = (1, 1/2, 1/4), luma 0.621, every other pixel 0.
//!
//! A flat field stays: no edges. A vertical straight edge (columns 0 0 k k, three rows) stays:
//! the run of each pixel's edge holds the whole column and ends at the frame's border, where
//! no edge crosses it, so both ends have height 0 and the line lies on the edge: no coverage.
//!
//! A one-pixel stair step of run length 4: rows 0 0 0 0 0 k k k over 0 k k k k k k k. The
//! horizontal edge runs under x = 1 ..= 4 (n = 4, every end found within reach 4); at its left
//! end the crossing edge lies in the lower row, at its right end in the upper: a Z. For a lower
//! pixel the line rises from 1/2 into its row at the run's start to 0 at the middle: its area
//! over x = 1 is 1 * 3/8 (the height at 1/2 is 3/8), over x = 2 1/8, then nothing; an upper
//! pixel the mirror, 3/8 at x = 4 and 1/8 at x = 3. The vertical edges at the stair's ends are
//! runs of one pixel (n = 1) whose one found end meets the horizontal edge: an L, its line from
//! 1/2 to 0 across the pixel, area 1/4, less than 3/8, so the pixels at x = 1 (lower) and
//! x = 4 (upper) take their neighbour above or below. So the lower row 0 5/8k 7/8k k k k k k,
//! the upper row 0 0 0 1/8k 3/8k k k k; every other pixel has no coverage on its side.
//!
//! An isolated pixel (k amid 0, 3 x 3): each of its four edges is a run of one with crossing
//! edges on its own side at both ends: a U, its line from 1/2 at each end to 0 at the middle,
//! area 1/8 + 1/8 = 1/4 on every side; the first side (left) takes it: 3/4 k. Its neighbours'
//! shapes lie on the far side of their edges (the centre's), so they stay.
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
    let (k, z) = ([1.0, 0.5, 0.25], [0.0; 3]);
    let part = |e: f32| k.map(|v| v * e / 8.0);
    let g = [0.3, 0.6, 0.9];
    let column = vec![z, z, k, k, z, z, k, k, z, z, k, k];
    let mut stair = [z, z, z, z, z, k, k, k].to_vec();
    stair.extend([z, k, k, k, k, k, k, k]);
    let mut smoothed = [z, z, z, part(1.0), part(3.0), k, k, k].to_vec();
    smoothed.extend([z, part(5.0), part(7.0), k, k, k, k, k]);
    let mut lone = vec![z; 9];
    lone[4] = k;
    let mut lone_out = vec![z; 9];
    lone_out[4] = part(6.0);
    vec![
        case("a flat field", 3, 2, vec![g; 6], vec![g; 6]),
        case("a vertical straight edge", 4, 3, column.clone(), column),
        case("a one-pixel stair step of run length 4", 8, 2, stair, smoothed),
        case("an isolated pixel", 3, 3, lone, lone_out),
    ]
}
