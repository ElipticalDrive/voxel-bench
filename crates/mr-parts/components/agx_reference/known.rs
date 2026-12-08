//! Known answers, derived by hand. Black: each inset channel is 0, below the encoding's floor,
//! so x = 0 and the sigmoid gives -0.00232 everywhere; back out, every channel is negative
//! (each outset row sums to about 1), taken as 0: black. A negative colour likewise. Past the
//! ceiling (every inset channel at least 2^4.026069, about 16.3): x = 1 and the sigmoid gives
//! the coefficients' sum 0.99858 everywhere; channel i is then (0.99858 · the outset's row i
//! sum)^2.2. A bright red, 1000 0 0, has every inset channel above the ceiling too (the inset
//! matrix's first column is at least 0.042): the same white.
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
    let rows: [f64; 3] = [
        1.19687900512017 - 0.0980208811401368 - 0.0990297440797205,
        -0.0528968517574562 + 1.15190312990417 - 0.0989611768448433,
        -0.0529716355144438 - 0.0980434501171241 + 1.15107367264116,
    ];
    let white = rows.map(|r| (0.99858 * r).powf(2.2) as f32);
    let (black, negative, red) = ([0.0; 3], [-1.0, -0.5, -2.0], [1000.0, 0.0, 0.0]);
    vec![
        case("black and a negative colour", 2, 1, vec![black, negative], vec![black; 2]),
        case("past white, a bright red", 2, 1, vec![[1000.0; 3], red], vec![white; 2]),
    ]
}
