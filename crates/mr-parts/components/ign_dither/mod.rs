//! Post-processing: dithering to 8 bits per channel by interleaved gradient noise (Jimenez,
//! "Next Generation Post Processing in Call of Duty: Advanced Warfare", SIGGRAPH 2014): each
//! channel `c`, taken into [0, 1], becomes the level `floor(255 c + n)`, `n` =
//! fract(52.9829189 fract(0.06711056 x + 0.00583715 y)) from the pixel's column x and row y,
//! a threshold between ordered and blue-noise dithering in look, from no table. Lossy: another
//! threshold pattern than the reference's Bayer table, a level differs by at most one. A NaN
//! channel is outside the accepted inputs.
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
    let v = 0.067_110_56_f32 * px[0] as f32 + 0.005_837_15_f32 * px[1] as f32;
    let v = v - v.floor();
    let v = 52.982_918_9_f32 * v;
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
    let v = fract(0.06711056 * f32(px.x) + 0.00583715 * f32(px.y));
    return fract(52.9829189 * v);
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
            "Dithering by interleaved gradient noise: each channel in [0, 1] to the level floor(255 c + n), n = fract(52.98 fract(0.0671 x + 0.00584 y)) (lossy: the reference thresholds by the Bayer table).",
            mr_core::node_maker(|_| Box::new(Node)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{level, noise};

    /// Over 4000 pixel and colour inputs every level is floor(255 c) or one above; over a flat
    /// 64x64 block of 0.5 the mean level is 127.5 within 0.05; at pixel (0, 0) n is 0.
    #[test]
    fn levels_within_one_with_the_mean_kept() {
        assert_eq!(noise([0, 0]), 0.0);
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
        assert_eq!(level([0, 0], &[0.3, 0.3, 0.3]).levels()[0], (0.3_f32 * 255.0).floor() as u8);
        let mut sum = 0.0;
        for y in 0..64 {
            for x in 0..64 {
                sum += level([x, y], &[0.5, 0.5, 0.5]).levels()[0] as f64;
            }
        }
        assert!((sum / 4096.0 - 127.5).abs() < 0.05, "mean {}", sum / 4096.0);
    }
}
