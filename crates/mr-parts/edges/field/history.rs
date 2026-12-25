//! The run of a technique blending each pixel of a colour field with the same pixel of the
//! last frame's: written once for the histories (their functions read the colours at any
//! index and the last colour per pixel).
use std::sync::Arc;

use super::{Field, Value};
use crate::image::Rgb;
use mr_core::Io;

/// The run of such a function: output 0 the field of `f`, its element function, of each pixel,
/// given the frame's size, the colours at input 0 and the pixel's colour of the last frame at
/// input 1, over the cells the node is given.
pub fn run<N>(node: &N, io: &mut Io, f: impl Fn(&N, [u32; 2], [u32; 2], &Value<Rgb>, &Rgb) -> Rgb) {
    let colours: &Value<Rgb> = io.input(0);
    let last: &Value<Rgb> = io.input(1);
    let size = io.extent;
    let out = Field::from_fn(io, |px| f(node, px, size, colours, &last.values[(px[1] * size[0] + px[0]) as usize]));
    io.put::<Value<Rgb>>(0, Arc::new(out));
}
