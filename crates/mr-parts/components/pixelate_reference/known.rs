//! Known answers, derived by hand at the default knob (blocks of side 4). A single pixel stays.
//! A row 0 1 2 3 4 5 (6x1): the blocks are the first four pixels and the last two: 0 0 0 0 4 4.
//! A 5x5 frame numbered row by row: the block at the top left is 4x4 (pixel 0), the rest are
//! cut by the edges: column 4 takes pixel 4 above row 4, row 4 takes pixel 20 left of column 4,
//! and the corner its own, 24. Channels stay apart.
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
    let grey = |v: &[u32]| v.iter().map(|&v| Rgb([v as f32; 3])).collect::<Vec<Rgb>>();
    let numbered: Vec<u32> = (0..25).collect();
    let mosaic: Vec<u32> = (0..25u32).map(|i| [i % 5 / 4 * 4, i / 5 / 4 * 20].iter().sum()).collect();
    vec![
        case("one pixel", 1, 1, vec![[3.0, 0.5, 1.0]], vec![[3.0, 0.5, 1.0]]),
        case("a row", 6, 1, grey(&[0, 1, 2, 3, 4, 5]), grey(&[0, 0, 0, 0, 4, 4])),
        case("a frame cut by its edges", 5, 5, grey(&numbered), grey(&mosaic)),
        case("channels apart", 2, 1, vec![[1.0, 0.0, 0.5], [0.0, 1.0, 0.0]], vec![[1.0, 0.0, 0.5]; 2]),
    ]
}
