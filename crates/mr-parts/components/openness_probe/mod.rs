//! A probe of how open the sky is for the checks of components: one point per pixel, off a side of a
//! cell drawn within `range` cells each side of the origin, with that side's orientation, one in
//! eight with none (`crate::random::off_a_face`); what the pixel is answered there. `seed` chooses
//! the points.
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
    sky_openness::{self, Openness, Sample},
};
use crate::random::off_a_face;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Write};

const WGSL: &str = concat!(
    crate::random::hash_wgsl!(),
    crate::random::exact_wgsl!(),
    crate::random::off_a_face_wgsl!(),
    "fn $self.samples(px: vec2<u32>, screen: vec2<u32>) -> OpennessSample {
    let at = $self.off_a_face(px.y * screen.x + px.x, u32($knob.seed), max(u32($knob.range), 1u));
    return OpennessSample($openness.open(at[0], at[1], px));
}
"
);

pub struct Node {
    seed: u32,
    range: u32,
}

/// The sample at pixel `px`, for scalar code built together (what is asked compiled in where the
/// build gives it as its provider's own value) and its node's own `call` alike.
#[inline]
pub fn samples<S: Openness + ?Sized>(node: &Node, px: [u32; 2], extent: [u32; 2], openness: &S) -> Sample {
    let (p, n) = off_a_face(px[1] * extent[0] + px[0], node.seed, node.range);
    Sample(openness.open(p, n, px))
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let (openness, extent) = (io.input::<sky_openness::Value>(0).clone(), io.extent);
        let out = Field::from_fn(io, |px| samples(self, px, extent, &*openness));
        io.put::<field::Value<Sample>>(0, Arc::new(out));
    }
}

pub type Is<'s> = crate::nodes::openness_samples::OpennessSamples<'s>;

pub fn component() -> Component {
    let whole = |name, default, doc| KnobDecl { name, default: Some(default), doc, step: 1.0, ..Default::default() };
    Component {
        inputs: vec![sky_openness::port("openness"), camera_data::port("view")],
        outputs: vec![field::port::<Sample>("samples")],
        knobs: vec![whole("seed", 1.0, "which points"), whole("range", 12.0, "points are drawn within this many cells of the origin")],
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
            "Samples how open the sky is: how much of the sky each random point off a face sees.",
            mr_core::node_maker(|k| Box::new(Node { seed: k.get("seed") as u32, range: (k.get("range") as u32).max(1) })),
        )
    }
}
