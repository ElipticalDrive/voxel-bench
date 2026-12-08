//! Known answers, derived by hand at the default knob (an offset of 2). A single pixel stays.
//! A row of six pixels, pixel i coloured i, 10 + i, 20 + i: red is read two to the left (0 0 0
//! 1 2 3), green in place, blue two to the right (22 23 24 25 25 25). A column of three is not
//! touched; a row of two reads both its edges for red and blue alike.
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
    let rgb = |r: u32, g: u32, b: u32| [r as f32, g as f32, b as f32];
    let row: Vec<Rgb> = (0..6).map(|i| Rgb(rgb(i, 10 + i, 20 + i))).collect();
    let red = [0, 0, 0, 1, 2, 3];
    let blue = [22, 23, 24, 25, 25, 25];
    let fringed: Vec<Rgb> = (0..6).map(|i| Rgb(rgb(red[i], 10 + i as u32, blue[i]))).collect();
    let column = vec![rgb(1, 2, 3), rgb(4, 5, 6), rgb(7, 8, 9)];
    vec![
        case("one pixel", 1, 1, vec![[3.0, 0.5, 1.0]], vec![[3.0, 0.5, 1.0]]),
        case("a row", 6, 1, row, fringed),
        case("a column", 1, 3, column.clone(), column),
        case("a short row", 2, 1, vec![rgb(1, 2, 3), rgb(4, 5, 6)], 
            vec![rgb(1, 2, 6), rgb(1, 5, 6)]),
    ]
}
