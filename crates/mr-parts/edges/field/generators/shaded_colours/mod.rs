//! A generator of fields of colour like rendered ones, for the checks of components: per pixel
//! and channel an albedo times a light, the light a sum of a direct share and an ambient one,
//! each factor drawn as [`crate::random`] says and every product and sum rounded in f32, so the
//! values carry low bits as shading leaves them (where `random_colours` lies on a grid of
//! 2^-22, on which sums and differences are often exact); in [0, 4), over the grid of the
//! camera data's pixels. Tried by every reader of the type in a run of its own.
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
};
use crate::image::Rgb;
use crate::random::{hash, number};
use mr_core::{Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Write};

struct Node {
    seed: u32,
}

/// Channel `k` of pixel `i` of seed word `s`: albedo times (direct times facing plus ambient),
/// below 4.
pub(crate) fn shaded(s: u32, i: u32, k: u32) -> f32 {
    let draw = |n: u32, lo: f32, hi: f32| number(hash(s ^ (12 * i + 4 * k + n)), lo, hi, &[lo, hi.next_down()]);
    let (albedo, direct, facing, ambient) = (draw(0, 0.0, 1.0), draw(1, 0.0, 3.0), draw(2, 0.0, 1.0), draw(3, 0.0, 1.0));
    (albedo * (direct * facing + ambient)).min(4f32.next_down())
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let (s, w) = (hash(self.seed), io.extent[0]);
        let out = Field::from_fn(io, |px| Rgb([0, 1, 2].map(|k| shaded(s, px[1] * w + px[0], k))));
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub type Is<'s> = crate::nodes::view_colours::ViewColours<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("colour")],
        knobs: vec![KnobDecl { name: "seed", default: Some(1.0), doc: "which colours", step: 1.0, ..Default::default() }],
        functions: vec![FnDecl {
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["scalar"],
            ..FnDecl::new("colour", Domain::Grid(Extent { input: 0, shape: &camera_data::PIXELS }))
        }],
        meta: &[("is", "generator")],
        ..Component::new(
            "Fields of colours like shaded ones in [0, 4), for the checks.",
            mr_core::node_maker(|k| Box::new(Node { seed: k.get("seed") as u32 })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::shaded;

    /// Most values carry bits below the grid of 2^-22 random_colours lies on, and all lie in
    /// [0, 4).
    #[test]
    fn values_carry_low_bits() {
        let values: Vec<f32> = (0..3000).map(|i| shaded(0x5eed, i / 3, i % 3)).collect();
        assert!(values.iter().all(|v| (0.0..4.0).contains(v)));
        let off = values.iter().filter(|v| (**v * (1u32 << 22) as f32).fract() != 0.0).count();
        assert!(off > values.len() / 2, "{off} of {} off the grid", values.len());
    }
}
