//! Post-processing: Reinhard's operator on luminance (Reinhard, Stark, Shirley, Ferwerda,
//! "Photographic Tone Reproduction for Digital Images", SIGGRAPH 2002, eq. 4 with `L_white`)
//! over a field of colour: the channels (negative ones taken as 0) give the luminance `L` =
//! 0.2126 r + 0.7152 g + 0.0722 b (Rec. 709), the curve `L (1 + L / w²) / (1 + L)` (`w` the knob
//! `white`) maps it to `Ld`, and the colour is scaled by `Ld / L`, so hues keep their
//! proportions where the per-channel curve desaturates bright colours. Black stays black.
//! Lossy: equal to the per-channel reference only for grey pixels, and then to rounding.
use crate::edges::{
    camera_data,
    field,
};
use crate::image::Rgb;
use mr_core::{Component, DynNode, Io, KnobDecl};

/// One colour through the operator whose white is `w2` squared.
#[inline]
fn pixel(c: &Rgb, w2: f32) -> mr_core::Vec3 {
    let (r, g, b) = (c[0].max(0.0), c[1].max(0.0), c[2].max(0.0));
    let l = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    if l <= 0.0 {
        return [0.0; 3];
    }
    let s = l * (1.0 + l / w2) / (1.0 + l) / l;
    [r * s, g * s, b * s]
}

const WGSL: &str = concat!(
    field::mean::exact_wgsl!(),
    field::divide::divide_wgsl!(),
    crate::image::at_wgsl!(),
    "
fn $self.toned(px: vec2<u32>, screen: vec2<u32>, c: Rgb) -> Rgb {
    let w = f32($knob.white);
    let w2 = w * w;
    let r = max(c.x, 0.0);
    let g = max(c.y, 0.0);
    let b = max(c.z, 0.0);
    let l = $self.exact_sum2($self.exact_sum2(0.2126 * r, 0.7152 * g), 0.0722 * b);
    if (l <= 0.0) {
        return $self.at(vec3<f32>(0.0));
    }
    let s = $self.divide($self.divide(l * (1.0 + $self.divide(l, w2)), 1.0 + l), l);
    return $self.at(vec3<f32>(r * s, g * s, b * s));
}
"
);

pub struct Node<const H: u32> {
    /// The knob `white`, squared.
    w2: f32,
}

/// `toned` per pixel, for scalar code built together.
impl<const H: u32> Node<H> {
    #[inline]
    pub fn toned(node: &Self, _: [u32; 2], _: [u32; 2], c: &Rgb) -> Rgb {
        Rgb::at::<H>(pixel(c, node.w2))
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
        knobs: vec![KnobDecl { name: "white", default: 2.0, doc: "the luminance mapped to 1", ..Default::default() }],
        functions: vec![field::map::function("toned", camera_data::pixels)],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{Node::<$knob.headroom>::toned}"))],
        meta: &[("is", "technique"), ("effect", "curve")],
        loss: mr_core::Loss::Design,
        ..Component::new(
            "Reinhard's operator on luminance: L = 0.2126 r + 0.7152 g + 0.0722 b to L (1 + L / white²) / (1 + L), the colour scaled by the ratio (lossy: the reference tones each channel, equal only for grey).",
            mr_core::node_maker(|k| {
                let w = k.get("white") as f32;
                crate::image::formed!(k, H => Box::new(Node::<H> { w2: w * w }))
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::image::Rgb;
    use super::pixel;

    /// The per-channel curve of the tone type's reference, in f64 rounded once.
    fn plain(c: f32, w: f64) -> f32 {
        let c = (c as f64).max(0.0);
        (c * (1.0 + c / (w * w)) / (1.0 + c)) as f32
    }

    /// Grey pixels over a few thousand inputs come within 8 rounding steps of the reference
    /// (and some equal it); coloured pixels keep their channel ratios; (1, 1, 1) with white 2
    /// gives 0.625.
    #[test]
    fn grey_as_the_reference_and_hues_kept() {
        let mut s = 0x2545_f491_u32;
        let mut next = || {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            s as f32 / u32::MAX as f32
        };
        let (mut same, n) = (0, 4000);
        for _ in 0..n {
            let c = next() * 8.0;
            let got = pixel(&Rgb([c, c, c]), 4.0);
            let want = plain(c, 2.0);
            let steps = (got[0].to_bits() as i64 - want.to_bits() as i64).abs();
            assert!(steps <= 8 && got[0] == got[1] && got[1] == got[2], "c {c}: {got:?} against {want}");
            same += (got[0] == want) as usize;
        }
        eprintln!("equal: {same} of {n}");
        assert!(same * 10 >= n, "only {same} of {n} equal");
        for _ in 0..n {
            let c = [next() * 8.0 + 0.01, next() * 8.0 + 0.01, next() * 8.0 + 0.01];
            let o = pixel(&Rgb(c), 4.0);
            assert!((o[0] / o[1] / (c[0] / c[1]) - 1.0).abs() < 1e-5, "{c:?} to {o:?}");
        }
        assert_eq!(pixel(&Rgb([1.0, 1.0, 1.0]), 4.0)[0], 0.625);
        assert_eq!(pixel(&Rgb([0.0, -1.0, 0.0]), 4.0)[1], 0.0);
    }
}
