//! Known answers, derived by hand at the default knobs (strength 3, a period of 24, phase 0):
//! the ripple is 3 at coordinate 0 (3 (2 * 24 - 24) / 24) and 2 at 1 (60 / 24 truncated). A
//! single pixel stays. A row of six, pixel i coloured i, 10 + i, 20 + i, reads three to the
//! right (pixels 3 4 5 5 5 5); a column of six likewise three down. In a square of two every
//! pixel reads the bottom right one.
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
    let rgb = |i: u32| [i as f32, 10.0 + i as f32, 20.0 + i as f32];
    let six: Vec<Rgb> = (0..6).map(|i| Rgb(rgb(i))).collect();
    let read: Vec<Rgb> = [3, 4, 5, 5, 5, 5].map(|i| Rgb(rgb(i))).to_vec();
    vec![
        case("one pixel", 1, 1, vec![[3.0, 0.5, 1.0]], vec![[3.0, 0.5, 1.0]]),
        case("a row", 6, 1, six.clone(), read.clone()),
        case("a column", 1, 6, six, read),
        case("a square of two", 2, 2, (0..4).map(rgb).collect(), vec![rgb(3); 4]),
    ]
}
