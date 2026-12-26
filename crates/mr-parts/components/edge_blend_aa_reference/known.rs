//! Known answers, derived by hand at the default knobs (threshold 1/16, strength 1/2: the pair
//! along the edge 1/4 each, the pixel 1/2). A flat field stays: its gradient is 0. A straight
//! vertical step (columns 0 0 k k, two rows; k = (1/2, 1, 1/4), luma L about 0.73) stays: at
//! the step's pixels the east-west component is L and the south-north one 0, so the pair is
//! north and south, the pixel's own colour, and their mean is the pixel's. A one-pixel stair:
//! rows 0 0 k k over 0 k k k. The dark corner (pixel 1 of the top row): north is itself (the
//! border), south k, west 0, east k: both components L, so the pair is west and east, 0 and k:
//! 1/2 0 + 1/4 0 + 1/4 k = k/4. The lit corner (pixel 1 of the lower row): north 0, south
//! itself, west 0, east k: both L, the pair west and east again: 1/2 k + 1/4 0 + 1/4 k = 3k/4.
//! The other pixels have a gradient along one axis only, and their pair along the other axis
//! is their own colour (or the frame's border), so they stay. A tie of greys: the middle pixel 0,
//! west 0, east 5/8, north 1, south 3/8: both components are 5/8 in size, so the pair is west and
//! east, 1/4 5/8 = 5/32 (north and south would give 11/32). Every value is exact in f32.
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
    let (k, z) = ([0.5, 1.0, 0.25], [0.0; 3]);
    let (dark, lit) = ([0.125, 0.25, 0.0625], [0.375, 0.75, 0.1875]);
    let g = [0.3, 0.6, 0.9];
    vec![
        case("a flat field", 3, 2, vec![g; 6], vec![g; 6]),
        case("a straight vertical step", 4, 2, vec![z, z, k, k, z, z, k, k], vec![z, z, k, k, z, z, k, k]),
        case("a one-pixel stair", 4, 2, vec![z, z, k, k, z, k, k, k], vec![z, dark, k, k, z, lit, k, k]),
        field::map::greys("a tie of its row and its column", View { w: 3, h: 3, ..View::EMPTY }, &[0.0, 1.0, 0.0, 0.0, 0.0, 0.625, 0.0, 0.375, 0.0], 4, 0.15625),
    ]
}
