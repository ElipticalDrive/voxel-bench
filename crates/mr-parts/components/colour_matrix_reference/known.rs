//! Known answers, derived by hand at the default knobs (saturation 1/2, no turn, no sepia):
//! the matrix 1/2 I + 1/2 G, G's rows the luma weights 0.299, 0.587, 0.114, in 2048ths
//! rounded: rows (1330, 601, 117), (306, 1625, 117), (306, 601, 1141), each adding up to 2048.
//! White stays white; pure red becomes 1330/2048, 306/2048, 306/2048; half green 300.5/2048,
//! 812.5/2048, 300.5/2048 (all exact in f32).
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
    let n = |v: f32| v / 2048.0;
    vec![
        case("white stays", 1, 1, vec![[1.0, 1.0, 1.0]], vec![[1.0, 1.0, 1.0]]),
        case("red halfway to grey", 1, 1, vec![[1.0, 0.0, 0.0]], vec![[n(1330.0), n(306.0), n(306.0)]]),
        case("two pixels", 2, 1, vec![[0.0, 0.5, 0.0], [0.0, 0.0, 0.0]],
            vec![[n(300.5), n(812.5), n(300.5)], [0.0, 0.0, 0.0]]),
    ]
}
