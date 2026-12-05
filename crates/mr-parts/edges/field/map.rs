//! A map per pixel over a field, written once for the techniques that are one (tone curves,
//! dithers) to draw on: its inputs ([`inputs`]), its function ([`function`]), its run in Rust
//! generic over the element function ([`run`]), the known answer of one ([`case`]), and in WGSL
//! a colour mapped channel by channel ([`channels!`]).
use std::any::Any;
use std::sync::Arc;

use super::{Field, Value};
use crate::edges::camera_data::{self, View};
use crate::image::Rgb;
use mr_core::known::{Expect, Frame, Known, given};
use mr_core::{Access, Domain, Extent, FnDecl, Io, Out, Port, Read, Write};

/// The inputs of a map over colours: the field `colour`, and `view`, the grid it is over.
pub fn inputs() -> Vec<Port> {
    vec![super::port::<Rgb>("colour"), camera_data::port("view")]
}

/// The function `name` of a map: per pixel of the view, its own value in, one value out; pure,
/// in scalar code and WGSL.
pub fn function(name: &'static str) -> FnDecl {
    FnDecl {
        reads: vec![Read::Input { input: 0, how: Access::AtOwn }],
        writes: vec![Write::Output { port: 0, how: Out::One }],
        pure: true,
        apis: vec!["scalar", "wgsl"],
        ..FnDecl::new(name, Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
    }
}

/// A map's run: output 0 the field of `f` of each pixel and its value of the field at input 0,
/// over the rows the node is given.
pub fn run<A: Any, B: Any + Send + Sync>(io: &mut Io, mut f: impl FnMut([u32; 2], &A) -> B) {
    let (extent, rows) = (io.extent, io.rows);
    let input: &Value<A> = io.input(0);
    let row = input.rows(extent[0], rows);
    let w = extent[0] as usize;
    let out = Field::from_fn(extent, rows, |px| f(px, &row[(px[1] - rows[0]) as usize * w + px[0] as usize]));
    io.put::<Value<B>>(0, Arc::new(out));
}

/// A known answer of a map: over a `w` by `h` view, the values `input` give `want`.
pub fn case<A: Any + Send + Sync, B: Any + Send + Sync>(name: &'static str, w: u32, h: u32, input: Vec<A>, want: Vec<B>) -> Known {
    let input: Value<A> = Arc::new(Field { values: input });
    let want: Value<B> = Arc::new(Field { values: want });
    Known { name, frames: vec![Frame { inputs: vec![given(input), given(View { w, h, ..View::EMPTY })], expect: vec![Some(Expect::stored(want))] }] }
}

/// The WGSL of a colour map channel by channel: `fn $self.NAME(px, screen, c: Rgb) -> Rgb` of
/// `$self.channel(c)` per channel, `channel` the map's own (reading its knobs as it needs).
macro_rules! channels {
    ($name:literal) => {
        concat!(
            "fn $self.", $name, "(px: vec2<u32>, screen: vec2<u32>, c: Rgb) -> Rgb {\n",
            "    return Rgb($self.channel(c.x), $self.channel(c.y), $self.channel(c.z));\n",
            "}\n"
        )
    };
}
pub(crate) use channels;
