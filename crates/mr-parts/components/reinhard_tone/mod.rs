//! Post-processing: Reinhard's operator over a field of colour with a white point, each channel
//! `c` (negative ones taken as 0) mapped to `c / (1 + c)` and that scaled by `1 + c / w²`, `w`
//! the knob `white`: 0 stays 0, `w` becomes 1. The plain operator `c / (1 + c)` is its limit as
//! the white point grows. The same curve as the tone type's reference, worked in another order
//! (quotient first) in f32, each operation correctly rounded (the WGSL divides by
//! `field::divide`): scalar and WGSL give the same words, a few rounding steps from the
//! reference's once-rounded f64.
use crate::edges::{
    camera_data,
    field,
};
use crate::image::Rgb;
use mr_core::{Component, DynNode, Io, KnobDecl};

/// One channel through the operator whose white is `w2` squared.
#[inline]
fn channel(c: f32, w2: f32) -> f32 {
    let c = if c > 0.0 { c } else { 0.0 };
    c / (1.0 + c) * (1.0 + c / w2)
}

const WGSL: &str = concat!(
    field::divide::divide_wgsl!(),
    "
fn $self.channel(c0: f32) -> f32 {
    let w = f32($knob.white);
    let w2 = w * w;
    let c = select(0.0, c0, c0 > 0.0);
    return $self.divide(c, 1.0 + c) * (1.0 + $self.divide(c, w2));
}
",
    field::map::channels!("toned")
);

pub struct Node<const H: u32> {
    /// The knob `white`, squared.
    w2: f32,
}

/// `toned` per pixel, for scalar code built together.
impl<const H: u32> Node<H> {
    #[inline]
    pub fn toned(node: &Self, _: [u32; 2], _: [u32; 2], c: &Rgb) -> Rgb {
        Rgb::at::<H>(c.map(|c| channel(c, node.w2)))
    }
}

impl<const H: u32> DynNode for Node<H> {
    fn call(&mut self, _: usize, io: &mut Io) {
        field::map::run(io, |px, c: &Rgb| Self::toned(self, px, px, c));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("toned").carries("colour")],
        knobs: vec![KnobDecl { name: "white", default: 2.0, doc: "the white point: the brightness mapped to 1", ..Default::default() }],
        functions: vec![field::map::function("toned", camera_data::pixels)],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{Node::<$knob.headroom>::toned}"))],
        meta: &[("is", "technique"), ("effect", "curve")],
        loss: mr_core::Loss::Rounding(&[("cpu", 2), ("gpu", 2)]),
        ..Component::new(
            "Reinhard's operator with a white point: each channel c >= 0 to c / (1 + c) · (1 + c / white²).",
            mr_core::node_maker(|k| {
                let w = k.get("white") as f32;
                crate::image::formed!(k, H => Box::new(Node::<H> { w2: w * w }))
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::channel;

    /// The curve in f64, rounded once (as the tone type's reference works it).
    fn plain(c: f32, w: f64) -> f32 {
        let c = (c as f64).max(0.0);
        (c * (1.0 + c / (w * w)) / (1.0 + c)) as f32
    }

    /// Over a few thousand inputs (zero, negatives, white itself and random ones up to 64), the
    /// f32 order of work stays within 3 rounding steps of the once-rounded f64 curve.
    #[test]
    fn within_rounding_of_the_plain_curve() {
        let mut s = 0x2545_f491_u32;
        let mut inputs = vec![0.0, -0.0, -1.0, 2.0, 1.0, 0.5, 3.0, 1e-30, 1e6];
        for _ in 0..5000 {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            inputs.push((s as f32 / u32::MAX as f32) * 64.0 - 1.0);
        }
        for w in [2.0_f32, 1.0, 5.5] {
            for &c in &inputs {
                let (a, b) = (channel(c, w * w), plain(c, w as f64));
                let steps = (a.to_bits() as i64 - b.to_bits() as i64).abs();
                assert!(steps <= 3, "c {c} white {w}: {a} against {b}");
            }
        }
        assert_eq!(channel(2.0, 4.0), 1.0);
        assert_eq!(channel(-3.0, 4.0), 0.0);
    }
}
