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
//! code and WGSL give the same words; they differ from the reference's f64, rounded once, by
//! rounding steps.
use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Component, DynNode, Io};

/// The colour `c` times `exposure`, tone mapped.
#[inline]
fn neutral(c: Rgb, exposure: f32) -> Rgb {
    let c = c.map(|v| if v > 0.0 { v } else { 0.0 } * exposure);
    let x = c[0].min(c[1].min(c[2]));
    let offset = if x < 0.08 { x - 6.25 * x * x } else { 0.04 };
    let c = c.map(|v| v - offset);
    let peak = c[0].max(c[1].max(c[2]));
    if peak < 0.76 {
        return c;
    }
    let top = 1.0 - 0.0576 / (peak + 0.24 - 0.76);
    let s = top / peak;
    let g = 1.0 - 1.0 / (0.15 * (peak - top) + 1.0);
    let (keep, grey) = (1.0 - g, top * g);
    c.map(|v| v * s * keep + grey)
}

const WGSL: &str = concat!(
    field::mean::exact_wgsl!(),
    field::divide::divide_wgsl!(),
    "
fn $self.toned(px: vec2<u32>, screen: vec2<u32>, c0: Rgb) -> Rgb {
    let e = f32($knob.exposure);
    var c = vec3<f32>(select(0.0, c0.x, c0.x > 0.0) * e, select(0.0, c0.y, c0.y > 0.0) * e,
        select(0.0, c0.z, c0.z > 0.0) * e);
    let x = min(c.x, min(c.y, c.z));
    var offset = 0.04;
    if x < 0.08 {
        offset = $self.exact_sum2(x, -(6.25 * x * x));
    }
    c = vec3<f32>($self.exact_sum2(c.x, -offset), $self.exact_sum2(c.y, -offset),
        $self.exact_sum2(c.z, -offset));
    let peak = max(c.x, max(c.y, c.z));
    if peak < 0.76 {
        return Rgb(c.x, c.y, c.z);
    }
    let top = $self.exact_sum2(1.0, -$self.divide(0.0576,
        $self.exact_sum2($self.exact_sum2(peak, 0.24), -0.76)));
    let s = $self.divide(top, peak);
    let g = $self.exact_sum2(1.0, -$self.divide(1.0,
        $self.exact_sum2(0.15 * $self.exact_sum2(peak, -top), 1.0)));
    let keep = $self.exact_sum2(1.0, -g);
    let grey = top * g;
    return Rgb($self.exact_sum2(c.x * s * keep, grey), $self.exact_sum2(c.y * s * keep, grey),
        $self.exact_sum2(c.z * s * keep, grey));
}
"
);

pub struct Node {
    exposure: f32,
}

/// `toned` per pixel, for scalar code built together.
#[inline]
pub fn toned(node: &Node, _: [u32; 2], _: [u32; 2], c: &Rgb) -> Rgb {
    neutral(*c, node.exposure)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        field::map::run(io, |_, c: &Rgb| neutral(*c, self.exposure));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("toned").carries("colour")],
        knobs: field::exposure::NEUTRAL.to_vec(),
        functions: vec![field::map::function("toned", camera_data::pixels)],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{toned}"))],
        meta: &[("is", "technique"), ("effect", "neutral")],
        loss: mr_core::Loss::Rounding,
        ..Component::new(
            "Khronos PBR Neutral: the smallest channel's offset taken off; a peak past 0.76 compressed towards 1 and the colour desaturated towards it.",
            mr_core::node_maker(|k| Box::new(Node { exposure: k.get("exposure") as f32 })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::neutral;

    /// Black stays black; a very bright colour of any hue tends to white; a grey ramp rises;
    /// the WGSL literals, read as f64 and then as f32, are the f32 values Rust reads.
    #[test]
    fn black_bright_ramp_and_literals() {
        assert_eq!(neutral([0.0; 3], 1.0), [0.0; 3]);
        assert_eq!(neutral([-1.0, -2.0, -3.0], 1.0), [0.0; 3]);
        for c in [[1e4, 0.0, 0.0], [0.0, 1e4, 3.0], [1e4; 3]] {
            let t = neutral(c, 1.0);
            assert!(t.iter().all(|&v| (0.999..=1.0).contains(&v)), "{c:?}: {t:?}");
        }
        let greys: Vec<f32> = (0..4096).map(|i| neutral([i as f32 / 256.0; 3], 1.0)[1]).collect();
        assert!(greys.windows(2).all(|w| w[0] <= w[1]), "not rising");
        for (d, s) in [(0.08, 0.08_f32), (6.25, 6.25), (0.04, 0.04), (0.76, 0.76), (0.0576, 0.0576)] {
            assert_eq!((d as f32).to_bits(), s.to_bits());
        }
        for (d, s) in [(0.24, 0.24_f32), (0.15, 0.15)] {
            assert_eq!((d as f32).to_bits(), s.to_bits());
        }
    }
}
