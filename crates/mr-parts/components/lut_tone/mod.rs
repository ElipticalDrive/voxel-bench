//! Post-processing: a tone curve by a 1D lookup table with linear interpolation (as pipelines
//! apply costly curves: Unreal Engine's tonemapping LUT, OpenColorIO's baked LUTs). The curve
//! `c (1 + c / w²) / (1 + c)` (`w` the knob `white`) is evaluated in f64 at `size` points over
//! [0, `range`] once when the node is made and rounded to f32; each channel (negative ones
//! taken as 0) then takes two reads and a lerp, and one at or above `range` the formula itself
//! in f32. Lossy by design: interpolation between table points.
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Write};

/// The curve whose white is `w2` squared, in f32 (for channels at or above the table's range).
#[inline]
fn formula(c: f32, w2: f32) -> f32 {
    c * (1.0 + c / w2) / (1.0 + c)
}

/// One channel through the table `t` over [0, `range`].
#[inline]
fn channel(c: f32, t: &[f32], range: f32, w2: f32) -> f32 {
    let c = c.max(0.0);
    if c >= range {
        return formula(c, w2);
    }
    let x = c * (t.len() - 1) as f32 / range;
    let i = (x.floor() as usize).min(t.len() - 2);
    let f = x - i as f32;
    t[i] + f * (t[i + 1] - t[i])
}

/// The table: the curve at `size` points over [0, `range`], in f64 rounded to f32.
fn table(white: f64, size: usize, range: f64) -> Vec<f32> {
    (0..size)
        .map(|i| {
            let c = i as f64 * range / (size - 1) as f64;
            (c * (1.0 + c / (white * white)) / (1.0 + c)) as f32
        })
        .collect()
}

pub struct Node {
    /// The knob `white`, squared.
    w2: f32,
    /// The knob `range`.
    range: f32,
    /// The curve at `size` points over [0, `range`].
    t: Vec<f32>,
}

/// `toned` per pixel, for scalar code built together.
#[inline]
pub fn toned(node: &Node, _: [u32; 2], _: [u32; 2], c: &Rgb) -> Rgb {
    c.map(|c| channel(c, &node.t, node.range, node.w2))
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let colours: &field::Value<Rgb> = io.input(0);
        let rows = colours.rows(io.extent[0], io.rows);
        let out = Field { values: rows.iter().map(|c| c.map(|c| channel(c, &self.t, self.range, self.w2))).collect() };
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("toned").carries("colour")],
        knobs: vec![
            KnobDecl { name: "white", default: 2.0, doc: "the brightness the curve maps to 1", ..Default::default() },
            KnobDecl { name: "size", default: 256.0, doc: "the table's points (2 to 4096)", ..Default::default() },
            KnobDecl { name: "range", default: 16.0, doc: "the brightness the table reaches", ..Default::default() },
        ],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtOwn }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("toned", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        code: vec![("scalar", concat!(module_path!(), "::{toned}"))],
        meta: &[("is", "technique"), ("effect", "curve")],
        ..Component::new(
            "A tone curve by a lookup table: c (1 + c / white²) / (1 + c) at `size` points over [0, range], each channel interpolated linearly (lossy: interpolation between table points).",
            mr_core::node_maker(|k| {
                let (w, size, range) = (k.get("white"), (k.get("size") as usize).clamp(2, 4096), k.get("range"));
                Box::new(Node { w2: (w * w) as f32, range: range as f32, t: table(w, size, range) })
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{channel, formula, table};

    fn curve(c: f64, w: f64) -> f64 {
        c * (1.0 + c / (w * w)) / (1.0 + c)
    }

    /// Over 4000 inputs in [0, 20) the table's answer is within 1e-3 of the f64 curve
    /// (relative, plus 1e-3: near 0 the curve bends most, 7e-4 off between points); at and above the range it is the f32 formula; 0 gives 0, table
    /// points give their entries, white gives 1 within 1e-3.
    #[test]
    fn within_the_interpolation_of_the_curve() {
        let (w, range) = (2.0_f64, 16.0_f32);
        let t = table(w, 256, range as f64);
        let w2 = (w * w) as f32;
        let mut s = 0x2545_f491_u32;
        for k in 0..4000 {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            let r = s as f32 / u32::MAX as f32;
            let c = if k % 2 == 0 { r * 20.0 } else { (r * 255.0).floor() * range / 255.0 };
            let (got, want) = (channel(c, &t, range, w2) as f64, curve(c as f64, w));
            assert!((got - want).abs() <= 1e-3 * want + 1e-3, "c {c}: {got} against {want}");
            if c >= range {
                assert_eq!(got as f32, formula(c, w2));
            }
        }
        assert_eq!(channel(0.0, &t, range, w2), 0.0);
        assert_eq!(channel(-1.0, &t, range, w2), 0.0);
        for i in [1, 17, 100, 254] {
            assert_eq!(channel(i as f32 * range / 255.0, &t, range, w2), t[i], "point {i}");
        }
        assert!((channel(2.0, &t, range, w2) - 1.0).abs() < 1e-3);
    }
}
