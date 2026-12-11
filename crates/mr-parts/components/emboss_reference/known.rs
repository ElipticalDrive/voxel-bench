//! Known answers, derived by hand at the default knobs (strength 256, the upper left less the
//! lower right). A flat frame gives the grey 1/2. A step in one row, 0 0 1 1: each pixel its
//! left neighbour less its right (the ends their own): 1/2, -1/2, -1/2, 1/2. A dot, 1 in the
//! middle of 3x3 zeros: the lower right corner reads 1 - 0 (its upper left is the dot) and the
//! upper left 0 - 1 (its lower right is the dot), the rest 0 - 0. Every one is exact in f32.
use crate::edges::camera_data::View;
use crate::edges::field;
use crate::image::Rgb;
use mr_core::known::Known;

fn case(
    name: &'static str, w: u32, h: u32, colours: Vec<impl Into<Rgb>>, out: Vec<impl Into<Rgb>>,
) -> Known {
    field::map::case::<Rgb, Rgb, _>(name, View { w, h, ..View::EMPTY }, colours, out)
}

pub fn answers() -> Vec<Known> {
    let row = |v: &[f32]| v.iter().map(|&v| [v; 3]).collect::<Vec<_>>();
    let (z, g) = ([0.0; 3], [0.5; 3]);
    vec![
        case("a flat frame", 3, 3, vec![[0.25, 0.5, 2.0]; 9], vec![g; 9]),
        case("a step", 4, 1, row(&[0.0, 0.0, 1.0, 1.0]), row(&[0.5, -0.5, -0.5, 0.5])),
        case(
            "a dot",
            3,
            3,
            vec![z, z, z, z, [1.0; 3], z, z, z, z],
            vec![[-0.5; 3], g, g, g, g, g, g, g, [1.5; 3]],
        ),
    ]
}
