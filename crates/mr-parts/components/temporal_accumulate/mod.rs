//! Post-processing: the frame blended with the last frame's result, each channel to
//! `last + w (c - last)` with `w` the knob `weight` (the new frame's share): wired as the graphs
//! keep a value from the last frame, its output back to its input `last` by a late edge. Where
//! there is no last frame (the first frame, or after the view's size changed) the late edge
//! gives a grid of black, so the frame starts at `w` times its colour and brightens frame by
//! frame. Colours are blended as they are, negative ones too. Each channel is the exact
//! `last + w c - w last` rounded once to the nearest f32, ties to even: `last` and the two
//! products added exactly by the family's exact sum ([`field::mean::Exact`],
//! [`Exact::add_product`] and their WGSL), so no difference, product or sum is rounded on the
//! way, no compiler can fuse or reorder them, and scalar code and WGSL give the same words. Exact
//! while the products are (each factor's exponent and the weight's add to at least -103, see
//! [`Exact::add_product`]); an exact 0 is +0.
//!
//! What the component cannot state: that `last` must be its own output of the frame before (any
//! colours of the same view may be wired there); that is the graph's edge, not the component's.
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field, mean::Exact},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Write};

/// One channel `c` blended with the last frame's `l` by the new frame's share `w`.
#[inline]
fn channel(c: f32, l: f32, w: f32) -> f32 {
    let mut a = Exact::default();
    a.add(l, 1);
    a.add_product(w, c);
    a.add_product(-w, l);
    a.sum()
}

const WGSL: &str = concat!(
    "\n",
    field::mean::exact_wgsl!(),
    "fn $self.channel(c: f32, l: f32, w: f32) -> f32 {
    var a: array<i32, 21>;
    $self.exact_add(&a, l, 1);
    $self.exact_add_product(&a, w, c);
    $self.exact_add_product(&a, -w, l);
    return $self.exact_sum(&a);
}

fn $self.blended(px: vec2<u32>, screen: vec2<u32>, c: Rgb, last: Rgb) -> Rgb {
    let w = f32($knob.weight);
    return Rgb($self.channel(c.x, last.x, w), $self.channel(c.y, last.y, w), $self.channel(c.z, last.z, w));
}
"
);

pub struct Node {
    /// The knob `weight`.
    w: f32,
}

/// `blended` per pixel, for scalar code built together.
#[inline]
pub fn blended(node: &Node, _: [u32; 2], _: [u32; 2], c: &Rgb, last: &Rgb) -> Rgb {
    [0, 1, 2].map(|i| channel(c[i], last[i], node.w))
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let colours: &field::Value<Rgb> = io.input(0);
        let last: &field::Value<Rgb> = io.input(1);
        let (w, rows) = (io.extent[0], io.rows);
        let pairs = colours.rows(w, rows).iter().zip(last.rows(w, rows));
        let out = Field { values: pairs.map(|(c, l)| [0, 1, 2].map(|i| channel(c[i], l[i], self.w))).collect() };
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), field::port::<Rgb>("last"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("blended").carries("colour")],
        knobs: vec![KnobDecl { name: "weight", default: 0.25, doc: "the new frame's share of the blend (1: no history)", ..Default::default() }],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtOwn }, Read::Input { input: 1, how: Access::AtOwn }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("blended", Domain::Grid(Extent { input: 2, shape: camera_data::pixels }))
        }],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{blended}"))],
        meta: &[("is", "technique")],
        ..Component::new(
            "Temporal accumulation: each channel to last + weight · (colour - last), last the frame before's result over a late edge.",
            mr_core::node_maker(|k| Box::new(Node { w: k.get("weight") as f32 })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::channel;
    use crate::edges::field::mean::rounded_sum;

    /// Over a few thousand pairs (equal ones, black last frames, negatives) and four weights,
    /// the blend is the exact one rounded once, bit for bit; equal colours stay. A pair where two
    /// roundings (the difference, then the product and sum) are a step off: colour
    /// 0x1.5ff286p-1, last 0x1.d624aap-3 at weight 1/4 blend to 0x1.604702p-2, not
    /// 0x1.604704p-2.
    #[test]
    fn the_exact_blend_rounded_once() {
        let mut s = 0x9e37_79b9_u32;
        let mut next = || {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            (s as f32 / u32::MAX as f32) * 8.0 - 1.0
        };
        for w in [0.25_f32, 0.1, 1.0, 0.0] {
            for k in 0..5000 {
                let c = next();
                let l = match k % 4 {
                    0 => c,
                    1 => 0.0,
                    _ => next(),
                };
                let a = channel(c, l, w);
                let (wc, wl) = (f64::from(w) * f64::from(c), f64::from(w) * f64::from(l));
                assert_eq!(a.to_bits(), rounded_sum(&[f64::from(l), wc, -wl]).to_bits(), "c {c} last {l} weight {w}");
                if k % 4 == 0 && c != 0.0 {
                    assert_eq!(a, c, "equal colours stay");
                }
            }
        }
        assert_eq!(channel(1.0, 0.0, 0.25), 0.25);
        assert_eq!(channel(0.0, 1.0, 0.25), 0.75);
        let (c, l) = (f32::from_bits(0x3f2f_f943), f32::from_bits(0x3e6b_1255));
        assert_eq!(l + 0.25 * (c - l), f32::from_bits(0x3eb0_2382), "two roundings");
        assert_eq!(channel(c, l, 0.25), f32::from_bits(0x3eb0_2381));
    }
}
