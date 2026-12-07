//! Post-processing: antialiasing on one finished image by a blend along its edges. Each pixel's
//! four edge neighbours' lumas (0.299 r + 0.587 g + 0.114 b, [`field::luma`]; a pixel beyond
//! the frame's edge is the edge's own, one past the colours' end black) give the gradient gx =
//! east - west, gy = south - north. Where its size max(|gx|, |gy|) is below `threshold` the
//! pixel is given back bit for bit. Otherwise it is blended with the two neighbours along the
//! edge, across the gradient: west and east where |gy| >= |gx|, north and south otherwise. Each
//! channel is the exact mean ([`field::mean::Exact`] and its WGSL) of the pixel's with weight
//! 16384 - 2q and each neighbour's with weight q, q = floor(8192 `strength` + 1/2) for
//! `strength` held to 0 ..= 1 (the share both neighbours take together, in whole 16384ths),
//! rounded once to the nearest f32, ties to even; so the blend gives the same words in scalar
//! code and in WGSL. `strength` 0 gives the input back bit for bit through the same arithmetic,
//! but for -0 (an exact 0 is +0) and channels not finite (outside the accepted inputs). The
//! lumas and the gradient are f32 in this order; the reference's are f64, so a comparison whose
//! operands lie within rounding steps of each other can turn (the threshold, or which pair is
//! along the edge): a rounding loss, none in the blend itself.
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field, mean::Exact},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Write};

/// The weights' sum of the blend: the pixel's and its two neighbours'.
const WHOLE: i32 = field::mean::MOST_WEIGHT;

/// The blended colour of pixel `px` of `colours`, a frame `size` large, with the knobs of
/// `node`.
#[inline]
fn blend(colours: &[Rgb], px: [u32; 2], size: [u32; 2], node: &Node) -> Rgb {
    let at = |dx: i32, dy: i32| field::clamped_at(colours, px, [dx, dy], size);
    let c = at(0, 0);
    let (n, s, w, e) = (at(0, -1), at(0, 1), at(-1, 0), at(1, 0));
    let (gx, gy) = (field::luma(e) - field::luma(w), field::luma(s) - field::luma(n));
    if gx.abs().max(gy.abs()) < node.threshold {
        return c;
    }
    let (a, b) = if gy.abs() >= gx.abs() { (w, e) } else { (n, s) };
    [0, 1, 2].map(|k| {
        let mut sum = Exact::default();
        sum.add(c[k], WHOLE - 2 * node.share);
        sum.add(a[k], node.share);
        sum.add(b[k], node.share);
        sum.mean()
    })
}

const WGSL: &str = concat!(
    "\n",
    field::luma_wgsl!("colour"),
    field::mean::exact_wgsl!(),
    "fn $self.smoothed(px: vec2<u32>, screen: vec2<u32>) -> Rgb {
    let c = $self.at(px, 0, 0, screen);
    let n = $self.at(px, 0, -1, screen);
    let s = $self.at(px, 0, 1, screen);
    let w = $self.at(px, -1, 0, screen);
    let e = $self.at(px, 1, 0, screen);
    let gx = $self.luma(px, 1, 0, screen) - $self.luma(px, -1, 0, screen);
    let gy = $self.luma(px, 0, 1, screen) - $self.luma(px, 0, -1, screen);
    if max(abs(gx), abs(gy)) < f32($knob.threshold) {
        return Rgb(c.x, c.y, c.z);
    }
    var a = n;
    var b = s;
    if abs(gy) >= abs(gx) {
        a = w;
        b = e;
    }
    let q = i32(floor(clamp(f32($knob.strength), 0.0, 1.0) * 8192.0 + 0.5));
    var r = vec3<f32>(0.0);
    for (var k = 0; k < 3; k++) {
        var sum: array<i32, 21>;
        $self.exact_add(&sum, c[k], 16384 - 2 * q);
        $self.exact_add(&sum, a[k], q);
        $self.exact_add(&sum, b[k], q);
        r[k] = $self.exact_mean(&sum);
    }
    return Rgb(r.x, r.y, r.z);
}
"
);

pub struct Node {
    /// The knob `threshold`.
    threshold: f32,
    /// Each neighbour's weight of [`WHOLE`], from the knob `strength`.
    share: i32,
}

/// Each neighbour's weight of [`WHOLE`] at `strength`: floor(8192 `strength` + 1/2), the knob
/// held to 0 ..= 1 (as the WGSL takes it: in f32, every step exact).
fn share(strength: f64) -> i32 {
    ((strength as f32).clamp(0.0, 1.0) * 8192.0 + 0.5).floor() as i32
}

/// `smoothed` per pixel, for scalar code built together.
#[inline]
pub fn smoothed(node: &Node, px: [u32; 2], size: [u32; 2], colours: &field::Value<Rgb>) -> Rgb {
    blend(&colours.values, px, size, node)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let colours: &field::Value<Rgb> = io.input(0);
        let size = io.extent;
        let out = Field::from_fn(size, io.rows, |px| blend(&colours.values, px, size, self));
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("smoothed").carries("colour")],
        knobs: vec![
            KnobDecl {
                name: "threshold",
                default: 0.0625,
                doc: "the edge threshold, 0 and up: a pixel is blended where the larger of its luma gradient's two components, east - west and south - north, is at least this",
                ..Default::default()
            },
            KnobDecl {
                name: "strength",
                default: 0.5,
                doc: "the share the two neighbours along the edge take together, 0 to 1 in whole 16384ths, each half of it (0: unchanged; 1/2: 1/4, 1/2, 1/4)",
                ..Default::default()
            },
        ],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("smoothed", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{smoothed}"))],
        meta: &[("is", "technique"), ("effect", "blending")],
        loss: mr_core::Loss::Rounding,
        ..Component::new(
            "Antialiasing by an edge blend: where a pixel's luma gradient passes the threshold, the exact weighted mean of it and its two neighbours along the edge.",
            mr_core::node_maker(|k| {
                Box::new(Node { threshold: k.get("threshold") as f32, share: share(k.get("strength")) })
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Node, WHOLE, blend, share};
    use crate::edges::field::{self, mean::rounded};
    use crate::same_bits::Made;

    /// Over made frames (random colours, ties, flat patches) and knob settings: `strength` 0
    /// gives every pixel back bit for bit (but -0); every blended pixel is the correctly
    /// rounded mean of itself and the pair along the edge, as the expansions' mean finds it.
    #[test]
    fn it_is_the_rounded_blend_and_its_off_value_gives_the_input_back() {
        let mut m = Made::new(17);
        let mut changed = 0;
        for round in 0..300u32 {
            let size = [1 + m.below(9), 1 + m.below(7)];
            let colour = |m: &mut Made| match round % 3 {
                0 => m.point(-1.0, 3.0),
                1 => [m.tie(0.0, 1.0), m.tie(0.0, 1.0), m.tie(0.0, 1.0)],
                _ => [[0.0; 3], [0.5, 1.0, 0.25]][m.below(2) as usize],
            };
            let colours: Vec<[f32; 3]> = (0..size[0] * size[1]).map(|_| colour(&mut m)).collect();
            let on = Node { threshold: [0.0, 0.0625, 0.5][m.below(3) as usize], share: share(f64::from(m.below(11)) / 10.0) };
            let off = Node { share: 0, ..on };
            for y in 0..size[1] {
                for x in 0..size[0] {
                    let at = |dx, dy| field::clamped_at(&colours, [x, y], [dx, dy], size);
                    let c = at(0, 0);
                    let got = blend(&colours, [x, y], size, &off);
                    assert_eq!(got.map(f32::to_bits), c.map(|v| (v + 0.0).to_bits()));
                    let got = blend(&colours, [x, y], size, &on);
                    if got != c {
                        changed += 1;
                        let [n, s, w, e] = [at(0, -1), at(0, 1), at(-1, 0), at(1, 0)].map(field::luma);
                        let (a, b) = if (s - n).abs() >= (e - w).abs() { (at(-1, 0), at(1, 0)) } else { (at(0, -1), at(0, 1)) };
                        let q = on.share;
                        let want = [0, 1, 2].map(|k| rounded(&[(c[k], WHOLE - 2 * q), (a[k], q), (b[k], q)]));
                        assert_eq!(got.map(f32::to_bits), want.map(f32::to_bits), "{x}, {y} of {size:?}");
                    }
                }
            }
        }
        assert!(changed > 100, "{changed} changed");
    }

    /// A one-pixel stair: rows 0 0 k k over 0 k k k. The corners' gradients are equal both
    /// ways, so each takes its row's pair: the dark corner 1/4 k, the lit one 3/4 k; the
    /// straight runs and flat parts stay.
    #[test]
    fn a_stair_is_blended_at_its_corners() {
        let (k, z) = ([0.5, 1.0, 0.25], [0.0; 3]);
        let colours = vec![z, z, k, k, z, k, k, k];
        let on = Node { threshold: 0.0625, share: share(0.5) };
        let want = [z, k.map(|v| v / 4.0), k, k, z, k.map(|v| 0.75 * v), k, k];
        for (i, want) in want.iter().enumerate() {
            assert_eq!(&blend(&colours, [i as u32 % 4, i as u32 / 4], [4, 2], &on), want, "pixel {i}");
        }
    }
}
