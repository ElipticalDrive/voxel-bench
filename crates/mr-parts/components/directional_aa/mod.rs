//! Post-processing: directionally localised antialiasing on one finished image (after DLAA):
//! long edges found by a high-pass along rows and columns and blurred along their own
//! direction. Each pixel's luma and those of its four edge neighbours (0.299 r + 0.587 g +
//! 0.114 b, [`field::luma`]; a pixel beyond the frame's edge the edge's own, one past the
//! colours' end black) give the high-pass along the row h = |(west + east) - 2 centre| and along
//! the column v = |(north + south) - 2 centre|. Where v exceeds `threshold` and v >= h the pixel
//! lies on a horizontal edge and is blurred along its row; where h exceeds it and h > v, on a
//! vertical edge, blurred along its column; otherwise it is given back bit for bit. The blur is
//! per channel the exact mean ([`field::mean::Exact`] and its WGSL) of the 2 r + 1 pixels of the
//! row or column centred on the pixel (clamped at the frame's edge as above), weights equal, r
//! the whole part of `reach` held to 1 ..= 4, rounded once to the nearest f32, ties to even.
//! The output is per channel the exact mean of the pixel with weight 16384 - q and the blur
//! with weight q, q = floor(16384 `strength` + 1/2) for `strength` held to 0 ..= 1 (the blur's
//! share in whole 16384ths), rounded once again; so the same words in scalar code and in WGSL.
//! `strength` 0 gives the input back bit for bit through the same arithmetic, but for -0 (an
//! exact 0 is +0) and channels not finite (outside the accepted inputs). The lumas and the
//! high-passes are f32 in this order (2 centre exact); the reference's are f64, so a comparison
//! whose operands lie within rounding steps of each other can turn (the threshold, or which way
//! the edge runs): a rounding loss, none in the blur and the mix themselves.
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field, mean::Exact},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Write};

/// The weights' sum of the mix of the pixel and its blur.
const WHOLE: i32 = field::mean::MOST_WEIGHT;

/// The largest reach.
const MOST: u32 = 4;

/// The output at pixel `px` of `colours`, a frame `size` large, with the knobs of `node`.
#[inline]
fn smooth(colours: &[Rgb], px: [u32; 2], size: [u32; 2], node: &Node) -> Rgb {
    let at = |dx: i32, dy: i32| field::clamped_at(colours, px, [dx, dy], size);
    let l = |dx: i32, dy: i32| field::luma(at(dx, dy));
    let c = at(0, 0);
    let centre = 2.0 * l(0, 0);
    let h = (l(-1, 0) + l(1, 0) - centre).abs();
    let v = (l(0, -1) + l(0, 1) - centre).abs();
    let d = if v > node.threshold && v >= h {
        [1, 0]
    } else if h > node.threshold && h > v {
        [0, 1]
    } else {
        return c;
    };
    let r = node.reach as i32;
    let mut line = [Exact::default(); 3];
    for i in -r..=r {
        let p = at(i * d[0], i * d[1]);
        (0..3).for_each(|k| line[k].add(p[k], 1));
    }
    [0, 1, 2].map(|k| {
        let mut mix = Exact::default();
        mix.add(c[k], WHOLE - node.share);
        mix.add(line[k].mean(), node.share);
        mix.mean()
    })
}

const WGSL: &str = concat!(
    "\n",
    field::luma_wgsl!("colour"),
    field::mean::exact_wgsl!(),
    "fn $self.smoothed(px: vec2<u32>, screen: vec2<u32>) -> Rgb {
    let c = $self.at(px, 0, 0, screen);
    let centre = 2.0 * $self.luma(px, 0, 0, screen);
    let h = abs($self.luma(px, -1, 0, screen) + $self.luma(px, 1, 0, screen) - centre);
    let v = abs($self.luma(px, 0, -1, screen) + $self.luma(px, 0, 1, screen) - centre);
    let t = f32($knob.threshold);
    var d = vec2<i32>(0, 1);
    if v > t && v >= h {
        d = vec2<i32>(1, 0);
    } else if !(h > t && h > v) {
        return Rgb(c.x, c.y, c.z);
    }
    let r = i32(clamp(floor(f32($knob.reach)), 1.0, 4.0));
    let q = i32(floor(clamp(f32($knob.strength), 0.0, 1.0) * 16384.0 + 0.5));
    var o = vec3<f32>(0.0);
    for (var k = 0; k < 3; k++) {
        var line: array<i32, 21>;
        for (var i = -r; i <= r; i++) {
            let p = $self.at(px, i * d.x, i * d.y, screen);
            $self.exact_add(&line, p[k], 1);
        }
        var mix: array<i32, 21>;
        $self.exact_add(&mix, c[k], 16384 - q);
        $self.exact_add(&mix, $self.exact_mean(&line), q);
        o[k] = $self.exact_mean(&mix);
    }
    return Rgb(o.x, o.y, o.z);
}
"
);

pub struct Node {
    /// The knob `threshold`.
    threshold: f32,
    /// The blur's half length r, from the knob `reach`.
    reach: u32,
    /// The blur's weight of [`WHOLE`], from the knob `strength`.
    share: i32,
}

/// The blur's weight of [`WHOLE`] at `strength`: floor(16384 `strength` + 1/2), the knob held
/// to 0 ..= 1 (as the WGSL takes it: in f32, every step exact).
fn share(strength: f64) -> i32 {
    ((strength as f32).clamp(0.0, 1.0) * 16384.0 + 0.5).floor() as i32
}

/// `smooth` per pixel, for scalar code built together.
#[inline]
pub fn smoothed(node: &Node, px: [u32; 2], size: [u32; 2], colours: &field::Value<Rgb>) -> Rgb {
    smooth(&colours.values, px, size, node)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let colours: &field::Value<Rgb> = io.input(0);
        let size = io.extent;
        let out = Field::from_fn(size, io.rows, |px| smooth(&colours.values, px, size, self));
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

/// The knobs.
fn knobs() -> Vec<KnobDecl> {
    vec![
        KnobDecl {
            name: "threshold",
            default: 0.0625,
            doc: "the edge threshold, 0 and up: a pixel is blurred where the larger of its luma's high-passes along the row and along the column, |west + east - 2 centre| and |north + south - 2 centre|, exceeds this",
            ..Default::default()
        },
        KnobDecl {
            name: "reach",
            default: 2.0,
            doc: "the blur's half length r, 1 to 4 (its whole part, clamped): an edge pixel takes the mean of the 2 r + 1 pixels of its row (a horizontal edge) or column (a vertical one) centred on it",
            ..Default::default()
        },
        KnobDecl {
            name: "strength",
            default: 1.0,
            doc: "the blur's share of the output, 0 to 1 in whole 16384ths, the pixel the rest (0: unchanged; 1: the blur alone)",
            ..Default::default()
        },
    ]
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("smoothed").carries("colour")],
        knobs: knobs(),
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("smoothed", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{smoothed}"))],
        meta: &[("is", "technique"), ("effect", "directional")],
        loss: mr_core::Loss::Rounding,
        ..Component::new(
            "Directionally localised antialiasing: where a pixel's luma high-pass along its column or row passes the threshold, the exact mean of the pixels along the edge, mixed with it by strength.",
            mr_core::node_maker(|k| {
                Box::new(Node {
                    threshold: k.get("threshold") as f32,
                    reach: field::window::whole(k.get("reach"), 1, MOST),
                    share: share(k.get("strength")),
                })
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Node, WHOLE, share, smooth};
    use crate::edges::field::{self, mean::rounded};
    use crate::same_bits::Made;

    /// Over made frames (random colours, ties, flat patches) and knob settings: `strength` 0
    /// gives every pixel back bit for bit (but -0); every changed pixel is the correctly
    /// rounded mix of itself and the correctly rounded mean of the 2 r + 1 pixels along the
    /// edge, as the expansions' mean finds them, the edge's way by the high-passes.
    #[test]
    fn it_is_the_rounded_blur_along_the_edge_and_its_off_value_gives_the_input_back() {
        let mut m = Made::new(23);
        let mut changed = [0; 2];
        for round in 0..300u32 {
            let size = [1 + m.below(11), 1 + m.below(9)];
            let colour = |m: &mut Made| match round % 3 {
                0 => m.point(-1.0, 3.0),
                1 => [m.tie(0.0, 1.0), m.tie(0.0, 1.0), m.tie(0.0, 1.0)],
                _ => [[0.0; 3], [0.5, 1.0, 0.25]][m.below(2) as usize],
            };
            let colours: Vec<[f32; 3]> = (0..size[0] * size[1]).map(|_| colour(&mut m)).collect();
            let on = Node {
                threshold: [0.0, 0.0625, 0.5][m.below(3) as usize],
                reach: 1 + m.below(4),
                share: share(f64::from(m.below(11)) / 10.0),
            };
            let off = Node { share: 0, ..on };
            for y in 0..size[1] {
                for x in 0..size[0] {
                    let at = |dx, dy| field::clamped_at(&colours, [x, y], [dx, dy], size);
                    let c = at(0, 0);
                    let got = smooth(&colours, [x, y], size, &off);
                    assert_eq!(got.map(f32::to_bits), c.map(|v| (v + 0.0).to_bits()));
                    let got = smooth(&colours, [x, y], size, &on);
                    if got != c {
                        let l = |dx, dy| field::luma(at(dx, dy));
                        let h = (l(-1, 0) + l(1, 0) - 2.0 * l(0, 0)).abs();
                        let v = (l(0, -1) + l(0, 1) - 2.0 * l(0, 0)).abs();
                        let row = v >= h;
                        assert!(h.max(v) > on.threshold, "{x}, {y} of {size:?}");
                        changed[usize::from(row)] += 1;
                        let r = on.reach as i32;
                        let line: Vec<_> = (-r..=r).map(|i| if row { at(i, 0) } else { at(0, i) }).collect();
                        let q = on.share;
                        let want = [0, 1, 2].map(|k| {
                            let blur = rounded(&line.iter().map(|p| (p[k], 1)).collect::<Vec<_>>());
                            rounded(&[(c[k], WHOLE - q), (blur, q)])
                        });
                        assert_eq!(got.map(f32::to_bits), want.map(f32::to_bits), "{x}, {y} of {size:?}");
                    }
                }
            }
        }
        assert!(changed.iter().all(|&n| n > 100), "{changed:?} changed along columns, rows");
    }

    /// A one-pixel stair at reach 2, strength 1: rows 0 0 k k over 0 k k k. The corners'
    /// high-passes are equal both ways, so each takes its row's five pixels (clamped): the dark
    /// corner 2/5 k, the lit one 3/5 k; the step's straight run blurs along its column, which is
    /// k throughout, and the flat parts stay.
    #[test]
    fn a_stair_is_blurred_along_its_rows_at_its_corners() {
        let (k, z) = ([0.625, 1.25, 0.3125], [0.0; 3]);
        let colours = vec![z, z, k, k, z, k, k, k];
        let on = Node { threshold: 0.0625, reach: 2, share: share(1.0) };
        let want = [z, [0.25, 0.5, 0.125], k, k, z, [0.375, 0.75, 0.1875], k, k];
        for (i, want) in want.iter().enumerate() {
            assert_eq!(&smooth(&colours, [i as u32 % 4, i as u32 / 4], [4, 2], &on), want, "pixel {i}");
        }
    }
}
