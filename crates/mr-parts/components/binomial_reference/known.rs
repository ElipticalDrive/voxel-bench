//! Known answers, derived by hand at the default knob (the blur alone). A single pixel stays:
//! its window is nine copies of itself. A dot of 16 in the middle of black (5x5) spreads as the
//! weights: 4 at the middle, 2 beside it, 1 at its corners, 0 beyond. A row 0 16 0 (3x1): each
//! window's rows are alike (the edges repeating), so the middle is (0 + 32 + 0) 4 / 16 = 8 and
//! each end (0 + 0 + 16) 4 / 16 = 4. Channels apart.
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
    dot[12] = [16.0; 3];
    let spread = (0..25u32).map(|i| {
        let (dx, dy) = ((i % 5).abs_diff(2), (i / 5).abs_diff(2));
        [if dx > 1 || dy > 1 { 0.0 } else { (4 >> (dx + dy)) as f32 }; 3]
    });
    let row = |v: &[f32]| v.iter().map(|&v| Rgb([v; 3])).collect::<Vec<Rgb>>();
    vec![
        case("one pixel", 1, 1, vec![[3.0, 0.5, 1.0]], vec![[3.0, 0.5, 1.0]]),
        case("a dot", 5, 5, dot, spread.collect()),
        case("a row", 3, 1, row(&[0.0, 16.0, 0.0]), row(&[4.0, 8.0, 4.0])),
        case("channels apart", 1, 2, vec![[16.0, 0.0, 0.0], [0.0, 16.0, 0.0]], vec![[12.0, 4.0, 0.0], [4.0, 12.0, 0.0]]),
    ]
}
