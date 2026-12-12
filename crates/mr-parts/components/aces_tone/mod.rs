//! Post-processing: the fitted ACES curve (Narkowicz's fit of the ACES filmic tone mapping) over
//! a field of colour, each channel `c` (negative ones taken as 0) mapped to
//! `c (2.51 c + 0.03) / (c (2.43 c + 0.59) + 0.14)` and taken into [0, 1]: 0 stays 0, the curve
//! reaches 1 near c = 10.4 and stays there. Worked in f32 in this order, each product, sum and
//! quotient one correctly rounded operation; the WGSL adds by `exact_sum2` (no product and sum
//! contracted into one fused operation) and divides by `field::divide`, so both give the
//! reference's words.
use crate::edges::{
    camera_data,
    field,
};
use crate::image::Rgb;
use mr_core::{Component, DynNode, Io};

/// One channel through the curve.
#[inline]
fn channel(c: f32) -> f32 {
    let c = if c > 0.0 { c } else { 0.0 };
    (c * (2.51 * c + 0.03) / (c * (2.43 * c + 0.59) + 0.14)).clamp(0.0, 1.0)
}

const WGSL: &str = concat!(
    field::mean::exact_wgsl!(),
    field::divide::divide_wgsl!(),
    "
fn $self.channel(c0: f32) -> f32 {
    let c = select(0.0, c0, c0 > 0.0);
    let n = c * $self.exact_sum2(2.51 * c, 0.03);
    let d = $self.exact_sum2(c * $self.exact_sum2(2.43 * c, 0.59), 0.14);
    return clamp($self.divide(n, d), 0.0, 1.0);
}
",
    field::map::channels!("toned")
);

pub struct Node<const H: u32>;

/// `toned` per pixel, for scalar code built together.
impl<const H: u32> Node<H> {
    #[inline]
    pub fn toned(_: &Self, _: [u32; 2], _: [u32; 2], c: &Rgb) -> Rgb {
        Rgb::at::<H>(c.map(channel))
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
        functions: vec![field::map::function("toned", camera_data::pixels)],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{Node::<$knob.headroom>::toned}"))],
        meta: &[("is", "technique"), ("effect", "aces")],
        ..Component::new(
            "The fitted ACES curve: each channel c >= 0 to c (2.51 c + 0.03) / (c (2.43 c + 0.59) + 0.14), at most 1.",
            mr_core::node_maker(|k| crate::image::formed!(k, H => Box::new(Node::<H>))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::channel;

    /// Over a few thousand inputs up to 16 (zero, negatives, the clamp), within 4 rounding steps
    /// of the once-rounded f64 curve.
    #[test]
    fn within_rounding_of_the_plain_curve() {
        let mut s = 0x7f4a_7c15_u32;
        let mut inputs = vec![0.0, -1.0, 1.0, 0.5, 10.0, 1e-30, 1e6];
        for _ in 0..5000 {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            inputs.push((s as f32 / u32::MAX as f32) * 17.0 - 1.0);
        }
        for &c in &inputs {
            let x = (c as f64).max(0.0);
            let b = (x * (2.51 * x + 0.03) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0) as f32;
            let a = channel(c);
            assert!((a.to_bits() as i64 - b.to_bits() as i64).abs() <= 4, "c {c}: {a} against {b}");
        }
    }
}
