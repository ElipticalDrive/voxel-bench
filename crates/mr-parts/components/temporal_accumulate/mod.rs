//! Post-processing: the frame blended with the last frame's result, each channel to
//! `last + w (c - last)` with `w` the knob `weight` (the new frame's share): wired as the
//! structures keep a value from the last frame, its output back to its input `last` by a late edge.
//! Where there is no last frame (the first frame, or after the view's size changed) the late edge
//! gives a grid of black, so the frame starts at `w` times its colour and brightens frame by
//! frame. Colours are blended as they are, negative ones too, each channel by the family's
//! exact blend rounded once ([`crate::blend::blend`]).
//!
//! What the component cannot state: that `last` must be its own output of the frame before (any
//! colours of the same view may be wired there); that is the structure's edge, not the component's.
use std::sync::Arc;

use crate::blend::blend;
use crate::edges::{
    camera_data,
    field::{self, Field},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

const WGSL: &str = concat!(
    crate::blend::blend_wgsl!(),
    "
fn $self.blended(px: vec2<u32>, screen: vec2<u32>, c: Rgb, last: Rgb) -> Rgb {
    let w = f32($knob.weight);
    return Rgb($self.blend(c.x, last.x, w), $self.blend(c.y, last.y, w), $self.blend(c.z, last.z, w));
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
    Rgb([0, 1, 2].map(|i| blend(c[i], last[i], node.w)))
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let colours: &field::Value<Rgb> = io.input(0);
        let last: &field::Value<Rgb> = io.input(1);
        let w = io.extent[0];
        let out = Field::from_fn(io, |[x, y]| {
            let at = (y * w + x) as usize;
            let (c, l) = (&colours.values[at], &last.values[at]);
            Rgb([0, 1, 2].map(|i| blend(c[i], l[i], self.w)))
        });
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub type Is<'s> = crate::nodes::colour_history::ColourHistory<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), field::port::<Rgb>("last"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("colour").carries("colour")],
        knobs: crate::edges::field::knobs::HISTORY.to_vec(),
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtOwn }, Read::Input { input: 1, how: Access::AtOwn }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("blended", Domain::Grid(Extent { input: 2, shape: &camera_data::PIXELS }))
        }],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{blended}"))],
        meta: &[("is", "technique"), ("rejection", "none")],
        ..Component::new(
            "Temporal accumulation: each channel to last + weight · (colour - last), last the frame before's result over a late edge.",
            mr_core::node_maker(|k| Box::new(Node { w: k.get("weight") as f32 })),
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::image::Rgb;
    use super::{Node, blended};
    use crate::edges::field::mean::rounded_sum;
    use crate::same_bits::{Made, same_bits};

    /// Per pixel, each channel is `last + w c - w last` (each product exact in f64) rounded
    /// once, as the reference gives it; a black last frame gives `w` times the colour.
    #[test]
    fn each_channel_the_exact_blend() {
        let make = |m: &mut Made, _: usize| {
            let c = [m.tie(-1.0, 2.0), m.tie(-1.0, 2.0), m.tie(-1.0, 2.0)];
            let last = if m.chance(1, 4) { c } else { [m.tie(-1.0, 2.0), m.tie(0.0, 2.0), 0.0] };
            (c, last, [0.25_f32, 0.1, 1.0, 0.0][m.below(4) as usize])
        };
        let ours = |(c, l, w): &([f32; 3], [f32; 3], f32)| blended(&Node { w: *w }, [0; 2], [1; 2], &Rgb(*c), &Rgb(*l)).map(f32::to_bits);
        let reference = |(c, l, w): &([f32; 3], [f32; 3], f32)| {
            [0, 1, 2].map(|k| {
                let (c, l, w) = (f64::from(c[k]), f64::from(l[k]), f64::from(*w));
                rounded_sum(&[l, w * c, -w * l]).to_bits()
            })
        };
        same_bits(3000, 11, make, ours, reference);
        assert_eq!(blended(&Node { w: 0.25 }, [0; 2], [1; 2], &Rgb([1.0, 2.0, -1.0]), &Rgb([0.0; 3])), Rgb([0.25, 0.5, -0.25]));
    }
}
