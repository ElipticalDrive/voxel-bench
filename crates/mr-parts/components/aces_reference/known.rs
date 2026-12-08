//! Known answers, derived by hand: at 0 the numerator is 0; at 1, 2.54 / 3.16 = 127/158 but in
//! f32 the sums round (2.51 + 0.03 to 0x1.451eb8p+1, 2.43 + 0.59 + 0.14 to 0x1.947ae2p+1) and
//! the quotient is 0x1.9b8b56p-1, one step under 127/158; at 1/2, 0.6425 / 1.0425 = 257/417,
//! in f32 0x1.48f5c2p-1 / 0x1.0ae148p+0 = 0x1.3b8c94p-1, one step under; at 10, 251.3 / 249.04
//! is over 1, taken as 1; a negative channel is taken as 0.
use crate::edges::camera_data::View;
use crate::edges::field;
use crate::image::Rgb;
use mr_core::known::Known;

fn case(
    name: &'static str, w: u32, h: u32, colours: Vec<impl Into<Rgb>>, toned: Vec<impl Into<Rgb>>,
) -> Known {
    let colours: Vec<Rgb> = colours.into_iter().map(Into::into).collect();
    let toned: Vec<Rgb> = toned.into_iter().map(Into::into).collect();
    field::map::case(name, View { w, h, ..View::EMPTY }, colours, toned)
}

pub fn answers() -> Vec<Known> {
    let under = |x: f64| f32::from_bits((x as f32).to_bits() - 1);
    let (one, half) = (under(127.0 / 158.0), under(257.0 / 417.0));
    vec![
        case(
            "black, one, half, past white, negative",
            2,
            1,
            vec![[0.0, 1.0, 0.5], [10.0, -1.0, 1.0]],
            vec![[0.0, one, half], [1.0, 0.0, one]],
        ),
        case("one pixel", 1, 1, vec![[0.5, 0.5, 10.0]], vec![[half, half, 1.0]]),
    ]
}
