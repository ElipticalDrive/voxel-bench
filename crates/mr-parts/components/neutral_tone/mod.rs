//! Post-processing: the Khronos PBR Neutral tone mapper as published over a field of colour,
//! each channel (negative ones taken as 0) times the knob `exposure`. The smallest channel x
//! gives an offset, x - 6.25 x² below 0.08 and 0.04 from there, taken from every channel; if
//! the largest channel, the peak, is below the start of the compression 0.76 (0.8 - 0.04) the
//! colour is that; else the new peak is 1 - d² / (peak + d - 0.76), d = 0.24, the colour is
//! scaled by new peak / peak and mixed towards the grey of the new peak by
//! g = 1 - 1 / (0.15 (peak - new peak) + 1) (0.15 the published desaturation), as
//! c (1 - g) + new peak g. In f32 in this order, each product, sum and quotient one correctly
//! rounded operation (the sums by `exact_sum2` and the quotients by `divide` in WGSL, which no
//! compiler fuses or reorders) and the branches comparisons of those same values, so scalar
//! code and WGSL give the same words, those of its reference's f32 contract (here in
//! `field::exposure::neutral`, the arithmetic the mapper promises). No product has three factors: a GPU compiler took
//! (6.25 x) x as 6.25 (x x) (an offset one step off on NVIDIA), so the order is written as the
//! compilers keep it, 6.25 (x x), and the scale new peak / peak times 1 - g taken once.
use crate::edges::field::exposure::neutral;
use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Component, DynNode, Io};

const WGSL: &str = concat!(
    field::mean::exact_wgsl!(),
    field::divide::divide_wgsl!(),
    crate::image::at_wgsl!(),
    "
fn $self.toned(px: vec2<u32>, screen: vec2<u32>, c0: Rgb) -> Rgb {
    let e = f32($knob.exposure);
    var c = vec3<f32>(select(0.0, c0.x, c0.x > 0.0) * e, select(0.0, c0.y, c0.y > 0.0) * e,
        select(0.0, c0.z, c0.z > 0.0) * e);
    let x = min(c.x, min(c.y, c.z));
    var offset = 0.04;
    if x < 0.08 {
        offset = $self.exact_sum2(x, -(6.25 * (x * x)));
    }
    c = vec3<f32>($self.exact_sum2(c.x, -offset), $self.exact_sum2(c.y, -offset),
        $self.exact_sum2(c.z, -offset));
    let peak = max(c.x, max(c.y, c.z));
    if peak < 0.76 {
        return $self.at(c);
    }
    let top = $self.exact_sum2(1.0, -$self.divide(0.0576,
        $self.exact_sum2($self.exact_sum2(peak, 0.24), -0.76)));
    let s = $self.divide(top, peak);
    let g = $self.exact_sum2(1.0, -$self.divide(1.0,
        $self.exact_sum2(0.15 * $self.exact_sum2(peak, -top), 1.0)));
    let keep = $self.exact_sum2(1.0, -g);
    let grey = top * g;
    let scale = s * keep;
    return $self.at(vec3<f32>($self.exact_sum2(c.x * scale, grey),
        $self.exact_sum2(c.y * scale, grey), $self.exact_sum2(c.z * scale, grey)));
}
"
);

pub struct Node<const H: u32> {
    exposure: f32,
}

/// `toned` per pixel, for scalar code built together.
impl<const H: u32> Node<H> {
    #[inline]
    pub fn toned(node: &Self, _: [u32; 2], _: [u32; 2], c: &Rgb) -> Rgb {
        Rgb::at::<H>(neutral(*c, node.exposure))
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
        knobs: field::exposure::NEUTRAL.to_vec(),
        functions: vec![field::map::function("toned", camera_data::pixels)],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{Node::<$knob.headroom>::toned}"))],
        meta: &[("is", "technique"), ("effect", "neutral")],
        ..Component::new(
            "Khronos PBR Neutral: the smallest channel's offset taken off; a peak past 0.76 compressed towards 1 and the colour desaturated towards it.",
            mr_core::node_maker(|k| {
                crate::image::formed!(k, H => Box::new(Node::<H> { exposure: k.get("exposure") as f32 }))
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::image::Rgb;
    use super::neutral;

    /// Black stays black; a very bright colour of any hue tends to white; a grey ramp rises;
    /// the WGSL literals, read as f64 and then as f32, are the f32 values Rust reads.
    #[test]
    fn black_bright_ramp_and_literals() {
        assert_eq!(neutral(Rgb([0.0; 3]), 1.0), [0.0; 3]);
        assert_eq!(neutral(Rgb([-1.0, -2.0, -3.0]), 1.0), [0.0; 3]);
        for c in [[1e4, 0.0, 0.0], [0.0, 1e4, 3.0], [1e4; 3]] {
            let t = neutral(Rgb(c), 1.0);
            assert!(t.iter().all(|&v| (0.999..=1.0).contains(&v)), "{c:?}: {t:?}");
        }
        let greys: Vec<f32> =
            (0..4096).map(|i| neutral(Rgb([i as f32 / 256.0; 3]), 1.0)[1]).collect();
        assert!(greys.windows(2).all(|w| w[0] <= w[1]), "not rising");
        for (d, s) in [(0.08, 0.08_f32), (6.25, 6.25), (0.04, 0.04), (0.76, 0.76), (0.0576, 0.0576)] {
            assert_eq!((d as f32).to_bits(), s.to_bits());
        }
        for (d, s) in [(0.24, 0.24_f32), (0.15, 0.15)] {
            assert_eq!((d as f32).to_bits(), s.to_bits());
        }
    }
}
