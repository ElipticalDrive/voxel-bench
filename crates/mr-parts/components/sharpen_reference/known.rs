//! Known answers, derived by hand at the default knobs (strength 1/2, adapt 1). A single pixel
//! stays: its cross is itself. A dot, 1/2 on a field of 1/4 (3x3): the middle's push (contrast
//! 1/3, weight 1/3, its distance from the mean 1/4) lands above 1/2, held at 1/2; the edge
//! pixels' pushes land below 1/4, held at 1/4; the corners' crosses are flat. A ramp in one row,
//! 1/4 3/8 3/4: the first pixel lies below its neighbours' mean, pushed below 1/4, held there;
//! the middle's cross reaches 1/4 and 3/4 (contrast 1/2, weight 1/4), its distance from the mean
//! 7/16 is -1/16: 3/8 - 1/64; the last pushed above 3/4, held there. Black between lit pixels
//! (0.7, 0, 1.3): the middle's cross reaches 0, a contrast of 1, its weight 0: it stays 0, and the
//! lit ones (their crosses reaching 0 too) stay. Every one is exact in f32.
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
    let (g, b) = ([0.25; 3], [0.5; 3]);
    let ramp = |v: [f32; 3]| v.map(|v| [v; 3]).to_vec();
    vec![
        case("one pixel", 1, 1, vec![[3.0, 0.5, 1.0]], vec![[3.0, 0.5, 1.0]]),
        case("a dot", 3, 3, vec![g, g, g, g, b, g, g, g, g], vec![g, g, g, g, b, g, g, g, g]),
        case("a ramp", 3, 1, ramp([0.25, 0.375, 0.75]), ramp([0.25, 0.375 - 1.0 / 64.0, 0.75])),
        case("black between lit pixels", 3, 1, ramp([0.7, 0.0, 1.3]), ramp([0.7, 0.0, 1.3])),
    ]
}
