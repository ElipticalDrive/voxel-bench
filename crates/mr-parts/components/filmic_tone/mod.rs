//! Post-processing: Hable's filmic curve (the Uncharted 2 operator) over a field of colour, each
//! channel `c` (negative ones taken as 0) times the knob `exposure` mapped by
//! f(x) = (x (A x + C B) + D E) / (x (A x + B) + D F) - E / F and divided by f(`white`); the
//! constants fixed as published, A 0.15, B 0.50, C 0.10, D 0.20, E 0.02, F 0.30, the defaults
//! Hable's exposure bias 2 and white 11.2. The curve is written as the one fraction it is,
//! f(x) = x (0.042 x + 0.005) / (x (0.045 x + 0.15) + 0.018) (its numerator A (F - E) x² +
//! B (C F - E) x, its denominator F times the first's), so 0 gives 0 exactly and nothing
//! cancels; white gives 1, and the curve rises towards 0.042 / 0.045 / f(white). In f32 in
//! this order, each product, sum and quotient one correctly rounded operation: the sums by
//! `exact_sum2` and the quotients by `divide` in WGSL, which no compiler fuses or reorders, so
//! scalar code and WGSL give the same words; they differ from the reference's f64, rounded
//! once, by rounding steps.
use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Component, DynNode, Io};

/// The curve f at `x >= 0`.
#[inline]
fn curve(x: f32) -> f32 {
    (x * (0.042 * x + 0.005)) / (x * (0.045 * x + 0.15) + 0.018)
}

/// One channel through the curve, exposed by `exposure`, over `top` = f(white).
#[inline]
fn channel(c: f32, exposure: f32, top: f32) -> f32 {
    let c = if c > 0.0 { c } else { 0.0 };
    curve(c * exposure) / top
}

const WGSL: &str = concat!(
    field::mean::exact_wgsl!(),
    field::divide::divide_wgsl!(),
    "
fn $self.curve(x: f32) -> f32 {
    let n = x * $self.exact_sum2(0.042 * x, 0.005);
    let d = $self.exact_sum2(x * $self.exact_sum2(0.045 * x, 0.15), 0.018);
    return $self.divide(n, d);
}
fn $self.channel(c: f32) -> f32 {
    let x = select(0.0, c, c > 0.0) * f32($knob.exposure);
    return $self.divide($self.curve(x), $self.curve(f32($knob.white)));
}
",
    field::map::channels!("toned")
);

pub struct Node {
    exposure: f32,
    /// f(white).
    top: f32,
}

/// `toned` per pixel, for scalar code built together.
#[inline]
pub fn toned(node: &Node, _: [u32; 2], _: [u32; 2], c: &Rgb) -> Rgb {
    c.map(|c| channel(c, node.exposure, node.top))
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        field::map::run(io, |_, c: &Rgb| c.map(|c| channel(c, self.exposure, self.top)));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("toned").carries("colour")],
        knobs: field::exposure::FILMIC.to_vec(),
        functions: vec![field::map::function("toned", camera_data::pixels)],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{toned}"))],
        meta: &[("is", "technique"), ("effect", "filmic")],
        loss: mr_core::Loss::Rounding,
        ..Component::new(
            "Hable's filmic curve: each channel c >= 0 times exposure to f(x) / f(white), f(x) = x (0.042 x + 0.005) / (x (0.045 x + 0.15) + 0.018), the published constants' fraction.",
            mr_core::node_maker(|k| {
                let white = k.get("white") as f32;
                Box::new(Node { exposure: k.get("exposure") as f32, top: curve(white) })
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{channel, curve};

    /// 0 and negatives give 0, white gives 1, a ramp rises; over a few thousand inputs within
    /// 4 rounding steps of the curve in f64 rounded once (the constants are read as decimals
    /// in both: as f32 here, as f64 there).
    #[test]
    fn zero_white_ramp_and_rounding() {
        let top = curve(11.2);
        assert_eq!(channel(0.0, 2.0, top).to_bits(), 0);
        assert_eq!(channel(-3.0, 2.0, top).to_bits(), 0);
        assert_eq!(channel(5.6, 2.0, top), 1.0);
        let ramp: Vec<f32> = (0..4096).map(|i| channel(i as f32 / 64.0, 2.0, top)).collect();
        assert!(ramp.windows(2).all(|w| w[0] < w[1]), "not rising");
        let f = |x: f64| x * (0.042 * x + 0.005) / (x * (0.045 * x + 0.15) + 0.018);
        let mut s = 0x7f4a_7c15_u32;
        for _ in 0..5000 {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            let c = (s as f32 / u32::MAX as f32) * 40.0;
            let b = (f(c as f64 * 2.0) / f(11.2_f32 as f64)) as f32;
            let a = channel(c, 2.0, top);
            assert!((a.to_bits() as i64 - b.to_bits() as i64).abs() <= 4, "c {c}: {a} against {b}");
        }
    }

    /// The WGSL literals, read as f64 and then as f32, are the f32 values Rust reads.
    #[test]
    fn literals_round_once() {
        for (d, s) in [(0.042, 0.042_f32), (0.005, 0.005), (0.045, 0.045), (0.15, 0.15), (0.018, 0.018)] {
            assert_eq!((d as f32).to_bits(), s.to_bits());
        }
    }
}
