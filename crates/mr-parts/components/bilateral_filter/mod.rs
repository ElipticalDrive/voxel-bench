//! Post-processing: the bilateral filter, an edge-keeping blur of one finished image. Each pixel
//! becomes the weighted mean of its window of `2 radius + 1` pixels a side (a pixel beyond the
//! frame's edge the edge's own, one past the colours' end black), each neighbour's weight the
//! whole number `(r + 1 - |dx|)(r + 1 - |dy|)` (a tent in space) times `16 >> k`, `k` the
//! difference of the two pixels' whole luma levels (`field::level`) divided by `falloff`, whole,
//! (a neighbour's weight halves every `falloff` levels and is 0 from five times `falloff` on):
//! the same whole-number words in scalar code and WGSL, so no rounding decides a weight. The
//! mean is the window's exact weighted sum over the weights' sum, rounded once to the nearest
//! f32 (`field::mean`); the weights' sum is at most `(r + 1)^4 16`, within what it takes up to
//! the largest radius, 4. `radius` 0 gives the input back exactly.
use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Component, DynNode, Io, KnobDecl};

/// The largest radius; the knob is clamped to 0 ..= this.
pub const MOST: u32 = 4;

/// The weight of a neighbour as like as the pixel itself.
const TOP: i32 = 16;

/// The weights' sum stays within what `field::mean::Exact` takes.
const _: () = assert!((MOST as i32 + 1).pow(4) * TOP <= field::mean::MOST_WEIGHT);

/// The colour of pixel `px` of `colours`, a frame `size` large, filtered over radius `r` with a
/// range weight halving every `f` levels (1 or more).
#[inline]
fn filter(colours: &[Rgb], px: [u32; 2], size: [u32; 2], r: u32, f: u32) -> Rgb {
    let here = field::clamped_at(colours, px, [0, 0], size);
    if r == 0 {
        return here;
    }
    let (r, f) = (r as i32, f as i32);
    let mine = field::level(here);
    let mut sum = [field::mean::Exact::default(); 3];
    for dy in -r..=r {
        for dx in -r..=r {
            let c = field::clamped_at(colours, px, [dx, dy], size);
            let k = ((field::level(c) - mine).abs() / f).min(5);
            let w = (r + 1 - dx.abs()) * (r + 1 - dy.abs()) * (TOP >> k);
            (0..3).for_each(|i| sum[i].add(c[i], w));
        }
    }
    sum.map(|s| s.mean())
}

const WGSL: &str = concat!(
    "\n",
    field::level_wgsl!("colour"),
    field::mean::exact_wgsl!(),
    "fn $self.filtered(px: vec2<u32>, screen: vec2<u32>) -> Rgb {
    let r = i32(clamp(floor($knob.radius), 0.0, 4.0));
    let f = i32(clamp(floor($knob.falloff), 1.0, 255.0));
    let here = $self.at(px, 0, 0, screen);
    if r == 0 {
        return Rgb(here.x, here.y, here.z);
    }
    let mine = $self.level(px, 0, 0, screen);
    var a0: array<i32, 21>;
    var a1: array<i32, 21>;
    var a2: array<i32, 21>;
    for (var dy = -r; dy <= r; dy++) {
        for (var dx = -r; dx <= r; dx++) {
            let c = $self.at(px, dx, dy, screen);
            let k = min(abs($self.level(px, dx, dy, screen) - mine) / f, 5);
            let w = (r + 1 - abs(dx)) * (r + 1 - abs(dy)) * (16 >> u32(k));
            $self.exact_add(&a0, c.x, w);
            $self.exact_add(&a1, c.y, w);
            $self.exact_add(&a2, c.z, w);
        }
    }
    return Rgb($self.exact_mean(&a0), $self.exact_mean(&a1), $self.exact_mean(&a2));
}
"
);

pub struct Node {
    /// The radius, 0 ..= [`MOST`].
    radius: u32,
    /// The levels over which a neighbour's weight halves, 1 ..= 255.
    falloff: u32,
}

/// `filter` per pixel, for scalar code built together.
#[inline]
pub fn filtered(node: &Node, px: [u32; 2], size: [u32; 2], colours: &field::Value<Rgb>) -> Rgb {
    filter(&colours.values, px, size, node.radius, node.falloff)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let (r, f) = (self.radius, self.falloff);
        field::window::run(io, |px, colours, size| filter(colours, px, size, r, f));
    }
}

const KNOBS: [KnobDecl; 2] = [
    KnobDecl {
        name: "radius",
        default: 2.0,
        doc: "how far the window reaches from the pixel, 0 to 4 (its whole part, clamped); 0 the input given back as it is",
        modes: &[],
        range: Some((0.0, 4.0)),
    },
    KnobDecl {
        name: "falloff",
        default: 8.0,
        doc: "the levels of luma (of 255) over which a neighbour's weight halves, 1 to 255 (its whole part, clamped); from five times it on a neighbour counts nothing",
        modes: &[],
        range: Some((1.0, 255.0)),
    },
];

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("filtered").carries("colour")],
        knobs: KNOBS.to_vec(),
        functions: vec![field::window::function("filtered", camera_data::pixels, vec!["scalar", "wgsl"])],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{filtered}"))],
        meta: &[("is", "technique"), ("effect", "smoothing")],
        loss: mr_core::Loss::Rounding,
        ..Component::new(
            "The bilateral filter: each pixel the mean of its window weighted by a whole tent in space times a whole weight halving every falloff levels of luma difference.",
            mr_core::node_maker(|k| {
                Box::new(Node {
                    radius: field::window::whole(k.get("radius"), 0, MOST),
                    falloff: field::window::whole(k.get("falloff"), 1, 255),
                })
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{filter, field};
    use crate::same_bits::Made;

    /// Radius 0 the input bit for bit; at every radius and falloff each output is the weighted
    /// mean by the stated rule, rounded once, as the expansions' mean of `field::mean` finds it.
    #[test]
    fn it_is_the_weighted_mean_by_the_rule_and_0_gives_the_input() {
        let mut m = Made::new(5);
        let size = [9u32, 7];
        for round in 0..60u32 {
            let colours: Vec<[f32; 3]> =
                (0..63).map(|_| [0, 1, 2].map(|_| if m.chance(1, 3) { 0.25 } else { m.tie(0.0, 1.0) })).collect();
            let (r, f) = (1 + round % 4, [1, 3, 8, 40, 255][round as usize % 5]);
            for i in 0..63u32 {
                let px = [i % 9, i / 9];
                let same = filter(&colours, px, size, 0, f).map(f32::to_bits);
                assert_eq!(same, colours[i as usize].map(f32::to_bits));
                let near = field::window::square(&colours, [9, 7], px[0].into(), px[1].into(), r.into());
                let mine = field::level(colours[i as usize]);
                let side = 2 * r as i32 + 1;
                let want = [0, 1, 2].map(|k| {
                    let v: Vec<(f32, i32)> = near
                        .iter()
                        .enumerate()
                        .map(|(t, c)| {
                            let (dx, dy) = ((t as i32 % side - r as i32).abs(), (t as i32 / side - r as i32).abs());
                            let d = (field::level(*c) - mine).unsigned_abs() / f;
                            let w = (r as i32 + 1 - dx) * (r as i32 + 1 - dy) * [16, 8, 4, 2, 1].get(d as usize).unwrap_or(&0);
                            (c[k], w)
                        })
                        .collect();
                    field::mean::rounded(&v).to_bits()
                });
                assert_eq!(filter(&colours, px, size, r, f).map(f32::to_bits), want, "{px:?} r {r} f {f}");
            }
        }
    }

    /// A flat image stays; an edge between black and white stays sharp at a small falloff and
    /// is blurred at the largest (white at half weight).
    #[test]
    fn an_edge_stays_where_the_falloff_is_small() {
        let flat = vec![[0.75; 3]; 12];
        assert!((0..12u32).all(|i| filter(&flat, [i % 4, i / 4], [4, 3], 2, 8) == [0.75; 3]));
        let edge: Vec<[f32; 3]> = (0..16).map(|i| [if i % 4 < 2 { 0.0 } else { 1.0 }; 3]).collect();
        assert_eq!(filter(&edge, [1, 1], [4, 4], 2, 8), [0.0; 3]);
        assert_eq!(filter(&edge, [2, 1], [4, 4], 2, 8), [1.0; 3]);
        assert_eq!(filter(&edge, [1, 1], [4, 4], 2, 255), [0.2; 3], "weights 96 black, 24 white");
    }
}
