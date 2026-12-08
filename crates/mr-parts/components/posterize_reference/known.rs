//! Known answers, derived by hand at the default knob (5 levels: 0, 1/4, 1/2, 3/4, 1, all
//! exact). A single pixel 0.3 0.6 0.9 becomes 1/4 1/2 1; halfway values take the upper level
//! (1/8 to 1/4, 5/8 to 3/4); below 0 and above 1 are held at the ends; levels stay.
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
    vec![
        case("one pixel", 1, 1, vec![[0.3, 0.6, 0.9]], vec![[0.25, 0.5, 1.0]]),
        case("halfway takes the upper", 1, 1, vec![[0.125, 0.625, 0.875]], vec![[0.25, 0.75, 1.0]]),
        case("ends held", 2, 1, vec![[-0.5, 3.0, 1.0], [0.0, 0.5, 0.75]], 
            vec![[0.0, 1.0, 1.0], [0.0, 0.5, 0.75]]),
    ]
}
