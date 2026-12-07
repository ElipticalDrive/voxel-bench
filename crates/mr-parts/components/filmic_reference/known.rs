//! Known answers, derived by hand at the defaults (exposure 2, white 11.2 as an f32, w):
//! f(x) = x (0.042 x + 0.005) / (x (0.045 x + 0.15) + 0.018). Black and a negative channel
//! give f(0) / f(w) = 0. 5.6 (an f32 whose double is w exactly) gives f(w) / f(w) = 1. 1
//! gives f(2) / f(w), f(2) = 2 · 0.089 / (2 · 0.24 + 0.018) = 0.178 / 0.498. 1/2 gives f(1) /
//! f(w), f(1) = 0.047 / 0.213.
use crate::edges::camera_data::View;
use crate::edges::field;
use crate::image::Rgb;
use mr_core::known::Known;

fn case(name: &'static str, w: u32, h: u32, colours: Vec<Rgb>, toned: Vec<Rgb>) -> Known {
    field::map::case(name, View { w, h, ..View::EMPTY }, colours, toned)
}

pub fn answers() -> Vec<Known> {
    let w = 11.2_f32 as f64;
    let top = w * (0.042 * w + 0.005) / (w * (0.045 * w + 0.15) + 0.018);
    let one = (0.178 / 0.498 / top) as f32;
    let half = (0.047 / 0.213 / top) as f32;
    vec![
        case(
            "black, white, one, half, negative",
            2,
            1,
            vec![[0.0, 5.6, 1.0], [0.5, -1.0, 5.6]],
            vec![[0.0, 1.0, one], [half, 0.0, 1.0]],
        ),
        case("one pixel", 1, 1, vec![[1.0, 0.5, 0.0]], vec![[one, half, 0.0]]),
    ]
}
