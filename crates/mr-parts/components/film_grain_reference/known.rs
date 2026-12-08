//! Known answers, derived from the hash at the default knobs (strength 409/4096, seed 0): the
//! upper 12 bits of the hash less 2048 are -2048, -1472, -643 at pixels (0, 0), (1, 0), (2, 0)
//! (at (0, 0) the hash of 0 is 0), so 1/2 becomes 1/2 + 409 e / 2^24, exact in f32; at (0, 0)
//! every channel loses 409 / 8192, black is held at 0.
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
    let grey = |e: i32| [(8_388_608 + 409 * e) as f32 / 16_777_216.0; 3];
    vec![
        case("a row of grey", 3, 1, vec![[0.5; 3]; 3], vec![grey(-2048), grey(-1472), grey(-643)]),
        case("channels and black", 1, 1, vec![[0.25, 0.0, 2.0]], 
            vec![[0.200_073_24, 0.0, 1.950_073_2]]),
    ]
}
