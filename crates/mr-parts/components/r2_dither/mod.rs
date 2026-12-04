//! Post-processing: dithering to 8 bits per channel by the R2 low-discrepancy sequence
//! (Roberts, "The Unreasonable Effectiveness of Quasirandom Sequences", 2018): each channel `c`,
//! taken into [0, 1], becomes the level `floor(255 c + n)`, `n` = fract(0.5 + x a1 + y a2) from
//! the pixel's column x and row y, a1 = 1/g, a2 = 1/g^2, g the plastic number: a blue-noise-like
//! threshold from one formula, no table. Lossy: another threshold pattern than the reference's
//! Bayer table, a level differs by at most one. A NaN channel is outside the accepted inputs.
use std::sync::Arc;

use crate::edges::{
    camera_data,
    colour8::Rgb8,
    field::{self, Field},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

/// The threshold at pixel `px`.
#[inline]
fn noise(px: [u32; 2]) -> f32 {
    let v = 0.5_f32 + px[0] as f32 * 0.754_877_7_f32 + px[1] as f32 * 0.569_840_3_f32;
    v - v.floor()
}

/// The colour `c` at pixel `px` dithered to 8 bits per channel.
#[inline]
fn level(px: [u32; 2], c: &Rgb) -> Rgb8 {
    let n = noise(px);
    let l = c.map(|c| (c.clamp(0.0, 1.0) * 255.0 + n).floor().min(255.0) as u8);
    Rgb8::of(l)
}

const WGSL: &str = "
fn $self.noise(px: vec2<u32>) -> f32 {
    return fract(0.5 + f32(px.x) * 0.7548776662 + f32(px.y) * 0.5698402910);
}
fn $self.channel(c: f32, n: f32) -> u32 {
    return u32(min(floor(clamp(c, 0.0, 1.0) * 255.0 + n), 255.0));
}
fn $self.dithered(px: vec2<u32>, screen: vec2<u32>, c: Rgb) -> u32 {
    let n = $self.noise(px);
    return $self.channel(c.x, n) | ($self.channel(c.y, n) << 8u) | ($self.channel(c.z, n) << 16u);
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
            "Dithering by the R2 sequence: each channel in [0, 1] to the level floor(255 c + n), n = fract(0.5 + 0.7549 x + 0.5698 y) (lossy: the reference thresholds by the Bayer table).",
            mr_core::node_maker(|_| Box::new(Node)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{level, noise};

    /// The thresholds at four pixels; over 4000 pixel and colour inputs every level is floor(255 c)
    /// or one above; over a flat 64x64 block of 0.5 the mean level is 127.5 within 0.01.
    #[test]
    fn levels_within_one_with_the_mean_kept() {
        for (px, want) in [([0, 0], 0.5), ([1, 0], 0.2548777), ([0, 1], 0.06984031), ([3, 2], 0.9043138)] {
            assert!((noise(px) - want).abs() < 1e-6, "{px:?}: {}", noise(px));
        }
        let mut s = 0x1234_5678_u32;
        let mut next = || {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            s
        };
        for k in 0..4000 {
            let px = [next() % 64, next() % 64];
            let r = next() as f32 / u32::MAX as f32;
            let c = if k % 2 == 0 { r } else { (r * 255.0).floor() / 255.0 };
            let got = level(px, &[c, c, c]).levels()[0] as i32;
            let base = (c * 255.0).floor() as i32;
            assert!(got == base || got == base + 1, "c {c} at {px:?}: {got} against {base}");
        }
        let (mut sum, mut mean) = (0.0, 0.0);
        for y in 0..64 {
            for x in 0..64 {
                sum += level([x, y], &[0.5, 0.5, 0.5]).levels()[0] as f64;
                mean += noise([x, y]) as f64;
            }
        }
        assert!((mean / 4096.0 - 0.49937).abs() < 0.001, "n mean {}", mean / 4096.0);
        assert!((sum / 4096.0 - 127.5).abs() < 0.01, "mean {}", sum / 4096.0);
    }
}
