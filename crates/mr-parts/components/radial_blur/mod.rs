//! Post-processing: a radial (zoom) blur of one finished image, the cheap stand-in for light
//! shafts. Per channel, a pixel becomes the mean of `samples` pixels at whole-pixel places on the
//! line from it towards a centre (`x`, `y`), the last `strength` of the way there; the places by
//! integer arithmetic alone (`field::radial`: the knobs in 256ths and 65536ths, each offset
//! `round(d S i / (256 (n - 1)))`, a half towards the centre), all inside the frame. The mean is
//! the exact sum over `samples` rounded once to the nearest f32 (`field::mean`, the same words
//! in scalar code and WGSL), so both agree with the reference bit for bit. `samples` 1 or
//! `strength` 0 puts every sample on the pixel itself: the input back exactly, a -0 as +0 (an
//! exact 0 is +0). One function per pixel reading the colours at any index (`Access::AtAny`).
use crate::edges::{camera_data, field};
use crate::image::Rgb;
use field::radial::Radial;
use mr_core::{Component, DynNode, Io};

/// The blurred colour of pixel `px` of `colours`, a frame `size` large, with the knobs `r`.
#[inline]
fn blur(colours: &[Rgb], px: [u32; 2], size: [u32; 2], r: &Radial) -> Rgb {
    let c = r.centre(size);
    let (s, den) = (r.share as i32, r.den());
    let d = [0, 1].map(|a| c[a] as i32 - px[a] as i32);
    let mut sum = [field::mean::Exact::default(); 3];
    for i in 0..r.samples as i32 {
        let v = field::clamped_at(colours, px, d.map(|d| field::radial::step(d, s, i, den)), size);
        (0..3).for_each(|k| sum[k].add(v[k], 1));
    }
    Rgb(sum.map(|s| s.mean()))
}

const WGSL: &str = concat!(
    "\n",
    field::clamped_wgsl!("colour"),
    field::mean::exact_wgsl!(),
    "fn $self.step(d: i32, s: i32, i: i32, den: i32) -> i32 {
    let q = (2 * abs(d) * s * i + den) / (2 * den);
    return select(q, -q, d < 0);
}

fn $self.blurred(px: vec2<u32>, screen: vec2<u32>) -> Rgb {
    let n = i32(clamp(f32($knob.samples), 1.0, 16.0));
    let s = i32(clamp(f32($knob.strength), 0.0, 1.0) * 256.0);
    let cx = u32(clamp(f32($knob.x), 0.0, 1.0) * 65536.0);
    let cy = u32(clamp(f32($knob.y), 0.0, 1.0) * 65536.0);
    let c = min(vec2<u32>((cx * screen.x) >> 16u, (cy * screen.y) >> 16u), max(screen, vec2<u32>(1u)) - 1u);
    let d = vec2<i32>(c) - vec2<i32>(px);
    let den = max(256 * (n - 1), 1);
    var s0: array<i32, 21>;
    var s1: array<i32, 21>;
    var s2: array<i32, 21>;
    for (var i = 0; i < n; i++) {
        let v = $self.at(px, $self.step(d.x, s, i, den), $self.step(d.y, s, i, den), screen);
        $self.exact_add(&s0, v.x, 1);
        $self.exact_add(&s1, v.y, 1);
        $self.exact_add(&s2, v.z, 1);
    }
    return Rgb($self.exact_mean(&s0), $self.exact_mean(&s1), $self.exact_mean(&s2));
}
"
);

pub struct Node {
    knobs: Radial,
}

/// `blur` per pixel, for scalar code built together.
#[inline]
pub fn blurred(node: &Node, px: [u32; 2], size: [u32; 2], colours: &field::Value<Rgb>) -> Rgb {
    blur(&colours.values, px, size, &node.knobs)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        field::window::run(io, |px, colours, size| blur(colours, px, size, &self.knobs));
    }
}

pub type Is<'s> = crate::nodes::tone::Tone<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("colour").carries("colour")],
        knobs: field::radial::KNOBS.to_vec(),
        functions: vec![field::window::function("blurred", &camera_data::PIXELS, vec!["scalar", "wgsl"])],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{blurred}"))],
        meta: &[("is", "technique"), ("effect", "zooming")],
        ..Component::new(
            "Radial blur: each channel the exact mean of whole-pixel samples on the line from the pixel towards a centre.",
            mr_core::node_maker(|k| Box::new(Node { knobs: Radial::of(k) })),
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::image::Rgb;
    use super::{Radial, blur, field};
    use crate::same_bits::{Made, same_bits};

    /// Random whole knobs, ties among the samples, frames from 1x1 to 40x9.
    fn made(m: &mut Made, _: usize) -> (Radial, [u32; 2], Vec<Rgb>, [u32; 2]) {
        let size = [1 + m.below(40), 1 + m.below(9)];
        let r = Radial {
            samples: 1 + m.below(16),
            share: [0, 64, 128, 256, m.below(257)][m.below(5) as usize],
            centre: [0, 1].map(|_| [0, 32768, 65536, m.below(65537)][m.below(4) as usize]),
        };
        let colours =
            (0..size[0] * size[1]).map(|_| Rgb([0, 1, 2].map(|_| m.tie(-1.0, 3.0)))).collect();
        (r, size, colours, [m.below(size[0]), m.below(size[1])])
    }

    /// Bit for bit the reference: offsets in f64, indices in i64, the mean by expansions.
    #[test]
    fn it_is_its_reference_bit_for_bit() {
        let ours = |(r, size, colours, px): &(Radial, [u32; 2], Vec<Rgb>, [u32; 2])| {
            blur(colours, *px, *size, r).map(f32::to_bits)
        };
        let reference = |(r, size, colours, px): &(Radial, [u32; 2], Vec<Rgb>, [u32; 2])| {
            field::radial::reference(colours, size.map(i64::from), px[0].into(), px[1].into(), r).map(f32::to_bits)
        };
        same_bits(4000, 11, made, ours, reference);
    }

    /// `samples` 1 or `strength` 0: every pixel back bit for bit.
    #[test]
    fn its_off_values_give_the_input_back() {
        let mut m = Made::new(5);
        for _ in 0..300 {
            let (mut r, size, colours, px) = made(&mut m, 0);
            let c = field::clamped_at(&colours, px, [0, 0], size);
            if m.chance(1, 2) { r.samples = 1 } else { r.share = 0 }
            assert_eq!(blur(&colours, px, size, &r).map(f32::to_bits), c.map(|v| (v + 0.0).to_bits()));
        }
    }

    /// One bright pixel, 8 at x 12 of a row of 17 (centre pixel 8), 8 samples a quarter of the
    /// way: pixel 13 reaches it with 5 samples, 12 (itself) with 4, 14 with 1 (offsets
    /// round(6 i / 28): 0 0 0 1 1 1 1 2), the rest not at all.
    #[test]
    fn a_dot_smears_away_from_the_centre() {
        let mut colours = vec![Rgb([0.0; 3]); 17];
        colours[12] = Rgb([8.0; 3]);
        let r = Radial { samples: 8, share: 64, centre: [32768, 32768] };
        let got: Vec<f32> = (0..17).map(|x| blur(&colours, [x, 0], [17, 1], &r)[0]).collect();
        let mut want = vec![0.0; 17];
        (want[12], want[13], want[14]) = (4.0, 5.0, 1.0);
        assert_eq!(got, want);
    }
}
