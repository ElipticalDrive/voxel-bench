//! A probe of heightfields for the checks of components: one sample per pixel, a random (x, z)
//! of the square `range` cells each side of the origin: its column, and whether there is one
//! outside the bounds (the bounds may be any box holding every column, so only a breach of
//! that shows). `seed` chooses the places.
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
    heightfield::{self, Heightfield, Sample},
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Read, Write};
use crate::random::hash;

fn sample<T: Heightfield + ?Sized>(h: &T, i: u32, seed: u32, range: u32) -> Sample {
    let s = hash(seed);
    let at = [0, 1].map(|a| (hash(s ^ (2 * i + a)) % (2 * range)) as i32 - range as i32);
    let (lo, hi) = h.bounds();
    let outside = (0..2).any(|a| at[a] < lo[a] || at[a] >= hi[a]);
    match h.column(at[0], at[1]) {
        Some(c) => Sample { at, bottom: c.bottom, top: c.top, material: c.material as u32, stray: outside as u32 },
        None => Sample { at, bottom: 0, top: 0, material: 0, stray: 0 },
    }
}

const WGSL: &str = concat!(
    "
",
    crate::random::hash_wgsl!(),
    "fn $self.samples(px: vec2<u32>, screen: vec2<u32>) -> ColumnSample {
    let i = px.y * screen.x + px.x;
    let r = u32($knob.range);
    let s = $self.hash(u32($knob.seed));
    let u = vec2<u32>($self.hash(s ^ (2u * i)), $self.hash(s ^ (2u * i + 1u))) % (2u * r);
    let at = vec2<i32>(u) - vec2<i32>(i32(r));
    let c = $heightfield.column(at.x, at.y);
    if (c.material == 0u) { return ColumnSample(at.x, at.y, 0, 0, 0u, 0u); }
    let outside = any(at < $heightfield.bounds_min()) || any(at >= $heightfield.bounds_max());
    return ColumnSample(at.x, at.y, c.bottom, c.top, c.material, select(0u, 1u, outside));
}
",
);

pub struct Node {
    seed: u32,
    range: u32,
}

/// The sample at pixel `px`, for scalar code built together (the heightfield compiled in where the
/// build gives it as its provider's own value) and its node's own `call` alike.
#[inline]
pub fn samples<T: Heightfield + ?Sized>(
    node: &Node,
    px: [u32; 2],
    extent: [u32; 2],
    h: &T,
) -> Sample {
    sample(h, px[1] * extent[0] + px[0], node.seed, node.range)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let h: &heightfield::Value = io.input(0);
        let extent = io.extent;
        let out = Field::from_fn(io, |px| samples(self, px, extent, &**h));
        io.put::<field::Value<Sample>>(0, Arc::new(out));
    }
}

pub type Is<'s> = crate::nodes::height_samples::HeightSamples<'s>;

pub fn component() -> Component {
    let knob = |name, default, doc| KnobDecl { name, default: Some(default), doc, ..Default::default() };
    let whole = |name, default, doc| KnobDecl { step: 1.0, ..knob(name, default, doc) };
    Component {
        inputs: vec![heightfield::port("heightfield"), camera_data::port("view")],
        outputs: vec![field::port::<Sample>("samples")],
        knobs: vec![whole("seed", 1.0, "which places"), whole("range", 12.0, "places sampled within this many cells of the origin")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("samples", Domain::Grid(Extent { input: 1, shape: &camera_data::PIXELS }))
        }],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{samples}"))],
        meta: &[("is", "probe")],
        probes: Some(0),
        ..Component::new(
            "Samples a heightfield: the columns at random places, and any outside its bounds.",
            mr_core::node_maker(|k| Box::new(Node { seed: k.get("seed") as u32, range: (k.get("range") as u32).max(1) })),
        )
    }
}
