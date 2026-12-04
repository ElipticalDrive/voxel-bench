//! Post-processing: ordered dithering to 8 bits per channel. Each channel `c`, taken into
//! [0, 1], becomes the level `floor(255 c + t)`, `t` = (M + 1/2) / 16 with M the pixel's entry
//! of the 4x4 Bayer matrix (by its column and row modulo 4), so flat areas between two levels
//! become a fixed pattern of both whose mean is the colour. M is found from the bits of the
//! column x and row y (bits of x ^ y and of y interleaved, low bits highest) instead of the
//! table. Worked in f32 (255 c rounded, then the sum): where 255 c + t falls within a rounding
//! of a whole number the level may differ from the f64 reference's by one. A NaN channel is
//! outside the accepted inputs.
use std::sync::Arc;

use crate::edges::{
    camera_data,
    colour8::Rgb8,
    field::{self, Field},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

/// The 4x4 Bayer matrix's entry at pixel `px`, from the bits of x ^ y and y.
#[inline]
fn bayer(px: [u32; 2]) -> u32 {
    let (v, y) = (px[0] ^ px[1], px[1]);
    (v & 1) << 3 | (y & 1) << 2 | (v & 2) | (y >> 1 & 1)
}

/// The colour `c` at pixel `px` dithered to 8 bits per channel.
#[inline]
fn level(px: [u32; 2], c: &Rgb) -> Rgb8 {
    let t = (bayer(px) as f32 + 0.5) / 16.0;
    let l = c.map(|c| (c.clamp(0.0, 1.0) * 255.0 + t).floor().min(255.0) as u8);
    Rgb8::of(l)
}

const WGSL: &str = "
fn $self.bayer(px: vec2<u32>) -> u32 {
    let v = px.x ^ px.y;
    let y = px.y;
    return ((v & 1u) << 3u) | ((y & 1u) << 2u) | (v & 2u) | ((y >> 1u) & 1u);
}
fn $self.channel(c: f32, t: f32) -> u32 {
    return u32(min(floor(clamp(c, 0.0, 1.0) * 255.0 + t), 255.0));
}
fn $self.dithered(px: vec2<u32>, screen: vec2<u32>, c: Rgb) -> u32 {
    let t = (f32($self.bayer(px)) + 0.5) / 16.0;
    return $self.channel(c.x, t) | ($self.channel(c.y, t) << 8u) | ($self.channel(c.z, t) << 16u);
}
";

pub struct Node;

/// `dithered` per pixel, for scalar code built together.
#[inline]
pub fn dithered(_: &Node, px: [u32; 2], _: [u32; 2], c: &Rgb) -> Rgb8 {
    level(px, c)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let colours: &field::Value<Rgb> = io.input(0);
        let (w, rows) = (io.extent[0], io.rows);
        let out = Field::from_fn(io.extent, rows, |px| level(px, &colours.values[(px[1] * w + px[0]) as usize]));
        io.put::<field::Value<Rgb8>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb8>("dithered")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtOwn }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("dithered", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{dithered}"))],
        meta: &[("is", "technique")],
        ..Component::new(
            "Ordered dithering: each channel in [0, 1] to the level floor(255 c + (M + 1/2) / 16), M of the 4x4 Bayer matrix.",
            mr_core::node_maker(|_| Box::new(Node)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{bayer, level};

    const TABLE: [[u32; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

    /// The bits give the table at every pixel of a 9x9 area; over a few thousand colours
    /// (levels, halves between levels, out of range) at every entry the level is the f64
    /// one's, or one apart where 255 c + t lies within 1e-4 of a whole number.
    #[test]
    fn levels_of_the_plain_table_in_f64() {
        for y in 0..9 {
            for x in 0..9 {
                assert_eq!(bayer([x, y]), TABLE[y as usize % 4][x as usize % 4], "at {x}, {y}");
            }
        }
        let mut s = 0x1234_5678_u32;
        let mut cs: Vec<f32> = vec![0.0, 1.0, -1.0, 2.0, 0.5, 127.5 / 255.0, 1.0 / 255.0];
        for k in 0..4000 {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            let r = s as f32 / u32::MAX as f32;
            cs.push(if k % 2 == 0 { r * 1.2 - 0.1 } else { (r * 255.0).floor() / 255.0 });
        }
        for &c in &cs {
            for (y, row) in TABLE.iter().enumerate() {
                for (x, &m) in row.iter().enumerate() {
                    let v = (c as f64).clamp(0.0, 1.0) * 255.0 + (m as f64 + 0.5) / 16.0;
                    let want = v.floor().min(255.0) as u8;
                    let got = level([x as u32, y as u32], &[c, c, c]).levels()[0];
                    let near = (v - v.round()).abs() < 1e-4;
                    assert!(got == want || near && got.abs_diff(want) == 1, "c {c} M {m}: {got} against {want}");
                }
            }
        }
    }
}
