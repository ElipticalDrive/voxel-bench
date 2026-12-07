//! Post-processing: film grain on one finished image. Every channel of a pixel is moved by the
//! same offset s (h - 1/2), h in [0, 1) the upper 12 bits of [`random::hash3`] of the knob
//! `seed`, the pixel's column and row and the frame's number read from the view (its part
//! [`camera_data::FRAME`]), over 4096: another grain each frame, the same for the same number; the result below 0 held at 0 (no negative
//! light; above 1 left, as the frame's colours are). The strength s is the knob `strength`, 0 to
//! 1, taken down to a whole number of 4096ths: so s (h - 1/2) is a product of two numbers of 13
//! and 12 bits, exact in f32, and the sum is the only rounding, the same fused or not; scalar
//! code and WGSL give the same words. `strength` 0 gives the input back bit for bit.
use crate::edges::{camera_data::{self, View}, field};
use crate::image::Rgb;
use crate::random;
use mr_core::{Component, DynNode, Io, KnobDecl};

/// The largest seed.
pub const MOST_SEED: u32 = 1 << 24;

/// The knob `strength` within 0 ..= 1, taken down to a whole number of 4096ths (each step exact).
pub fn strength(knob: f64) -> f32 {
    ((knob as f32).clamp(0.0, 1.0) * 4096.0).floor() * (1.0 / 4096.0)
}

/// The offset of pixel `px` at strength `s`, seed `seed` and the frame's number `frame`.
#[inline]
fn offset(px: [u32; 2], s: f32, seed: u32, frame: u32) -> f32 {
    let h = random::hash3(seed, px[0] as i32, px[1] as i32, frame as i32) >> 20;
    s * (h as f32 * (1.0 / 4096.0) - 0.5)
}

/// The colour `c` of pixel `px` with its grain in frame `frame`.
#[inline]
fn grain(px: [u32; 2], c: &Rgb, node: &Node, frame: u32) -> Rgb {
    if node.strength == 0.0 {
        return *c;
    }
    let g = offset(px, node.strength, node.seed, frame);
    c.map(|c| (c + g).max(0.0))
}

const WGSL: &str = concat!(
    "\n",
    crate::random::hash_wgsl!(),
    "fn $self.grained(px: vec2<u32>, screen: vec2<u32>, c: Rgb) -> Rgb {
    let s = floor(clamp(f32($knob.strength), 0.0, 1.0) * 4096.0) * 0.000244140625;
    if s == 0.0 {
        return c;
    }
    let seed = u32(clamp(floor(f32($knob.seed)), 0.0, 16777216.0));
    let h = $self.hash3(seed, i32(px.x), i32(px.y), i32($any.view(0u).frame)) >> 20u;
    let g = s * (f32(h) * 0.000244140625 - 0.5);
    return Rgb(max(c.x + g, 0.0), max(c.y + g, 0.0), max(c.z + g, 0.0));
}
"
);

pub struct Node {
    /// The strength, a whole number of 4096ths from 0 to 1.
    strength: f32,
    /// The seed, 0 ..= [`MOST_SEED`].
    seed: u32,
}

/// `grained` per pixel, for scalar code built together.
#[inline]
pub fn grained(node: &Node, px: [u32; 2], _: [u32; 2], c: &Rgb, view: &View) -> Rgb {
    grain(px, c, node, view.frame)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let frame = io.input::<View>(1).frame;
        field::map::run(io, |px, c: &Rgb| grain(px, c, self, frame));
    }
}

const KNOBS: [KnobDecl; 2] = [
    KnobDecl {
        name: "strength",
        default: 0.1,
        doc: "how far the grain moves a pixel's channels, 0 to 1 (whole 4096ths, taken down): each moved by strength times a number from -1/2 to 1/2; 0 the input given back as it is",
        modes: &[],
        range: None,
    },
    KnobDecl {
        name: "seed",
        default: 0.0,
        doc: "which grain, 0 to 16777216 (its whole part, clamped): the seed of the hash of each pixel's column and row",
        modes: &[],
        range: None,
    },
];

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view").reads(camera_data::FRAME)],
        outputs: vec![field::port::<Rgb>("grained").carries("colour")],
        knobs: KNOBS.to_vec(),
        functions: vec![field::map::also_whole(field::map::function("grained", camera_data::pixels), 1)],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{grained}"))],
        meta: &[("is", "technique"), ("effect", "grain")],
        ..Component::new(
            "Film grain: each pixel's channels moved by strength times a hash of the pixel, a seed and the frame's number, less 1/2.",
            mr_core::node_maker(|k| {
                Box::new(Node {
                    strength: strength(k.get("strength")),
                    seed: field::window::whole(k.get("seed"), 0, MOST_SEED),
                })
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Node, grain, offset, strength};

    /// The strength is taken down to 4096ths within 0 ..= 1.
    #[test]
    fn the_strength_is_taken_down_to_4096ths() {
        let got = [-1.0, 0.0, 0.0001, 0.1, 0.5, 1.0, 3.0].map(strength);
        assert_eq!(got, [0.0, 0.0, 0.0, 409.0 / 4096.0, 0.5, 1.0, 1.0]);
    }

    /// Strength 0 the input bit for bit, a negative zero too; at full strength every offset is
    /// within -1/2 ..= 1/2, exact (the f64 product equals the f32), their mean near 0, a seed
    /// another grain, and black never below 0.
    #[test]
    fn grain_is_bounded_exact_and_0_gives_the_input() {
        let c = [0.3, -0.0, 7.5];
        let off = Node { strength: 0.0, seed: 3 };
        let on = Node { strength: 1.0, seed: 3 };
        let (mut sum, mut differ) = (0.0, 0);
        for y in 0..64 {
            for x in 0..64 {
                assert_eq!(grain([x, y], &c, &off, 0).map(f32::to_bits), c.map(f32::to_bits));
                let g = offset([x, y], 1.0, 3, 0);
                assert!((-0.5..0.5).contains(&g), "{g}");
                let s = strength(0.3);
                assert_eq!(offset([x, y], s, 3, 0) as f64, s as f64 * g as f64);
                assert!(grain([x, y], &[0.0; 3], &on, 0).iter().all(|&v| v >= 0.0));
                sum += g as f64;
                differ += (offset([x, y], 1.0, 4, 0) != g) as u32;
            }
        }
        assert!((sum / 4096.0).abs() < 0.02, "mean {}", sum / 4096.0);
        assert!(differ > 4000, "{differ}");
    }
}
