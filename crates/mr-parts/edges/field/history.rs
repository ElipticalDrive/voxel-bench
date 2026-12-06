//! The run of a technique blending each pixel of a colour field with the same pixel of the
//! last frame's: written once for the histories (their functions read the colours at any
//! index and the last colour per pixel).
use std::sync::Arc;

use super::{Field, Value};
use crate::image::Rgb;
use mr_core::Io;

/// The run of such a function: output 0 the field of `f` of each pixel, given the colours at
/// input 0, the frame's size and the pixel's colour of the last frame at input 1, over the
/// rows the node is given.
pub fn run(io: &mut Io, mut f: impl FnMut([u32; 2], &[Rgb], [u32; 2], &Rgb) -> Rgb) {
    let colours: &Value<Rgb> = io.input(0);
    let last: &Value<Rgb> = io.input(1);
    let (size, rows) = (io.extent, io.rows);
    let lasts = last.rows(size[0], rows);
    let mut at = 0;
    let out = Field::from_fn(size, rows, |px| {
        at += 1;
        f(px, &colours.values, size, &lasts[at - 1])
    });
    io.put::<Value<Rgb>>(0, Arc::new(out));
}
