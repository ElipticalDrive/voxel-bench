//! A probe of what media do to the light, for the checks of components: one stretch per pixel along
//! the camera's ray for it, starting at the eye one time in four and else up to `range` from it, up
//! to `range` long, one in eight of no length and one in eight of a length below 0; of one of the
//! first `media` media of the world's list, drawn alike. Each number is drawn without rounding
//! (`crate::random::exact`); `seed` chooses them.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data,
    field::{self, Field},
    medium_stretch::{self, Sample, Stretches},
};
use crate::random::{exact, hash};
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Write};

const WGSL: &str = concat!(
    crate::random::hash_wgsl!(),
    crate::random::exact_wgsl!(),
    "fn $self.samples(px: vec2<u32>, screen: vec2<u32>) -> StretchSample {
    let i = 4u * (px.y * screen.x + px.x);
    let s = $self.hash(u32($knob.seed));
    let range = max(u32($knob.range), 1u);
    let pick = $self.hash(s ^ (i + 2u));
    var start = abs($self.exact($self.hash(s ^ i), range));
    if (pick % 4u == 0u) { start = 0.0; }
    var length = abs($self.exact($self.hash(s ^ (i + 1u)), range));
    if (pick / 4u % 8u == 0u) { length = 0.0; }
    if (pick / 4u % 8u == 1u) { length = -length; }
    let m = $stretch.seen($camera.ray(px, screen), start, length, $self.hash(s ^ (i + 3u)) % max(u32($knob.media), 1u), px);
    return StretchSample(m.kept.x, m.kept.y, m.kept.z, m.added.x, m.added.y, m.added.z);
}
"
);

pub struct Node {
    seed: u32,
    range: u32,
    media: u32,
}

/// The sample at pixel `px`, for scalar code built together (what is asked and the camera compiled in
/// where the build gives them as their providers' own values) and its node's own `call` alike.
#[inline]
pub fn samples<S: Stretches + ?Sized, C: Camera + ?Sized>(node: &Node, px: [u32; 2], extent: [u32; 2], stretch: &S, cam: &C) -> Sample {
    let i = 4 * (px[1] * extent[0] + px[0]);
    let r = |k: u32| hash(hash(node.seed) ^ (i + k));
    let pick = r(2);
    let from = if pick.is_multiple_of(4) { 0.0 } else { exact(r(0), node.range).abs() };
    let length = exact(r(1), node.range).abs();
    let length = match pick / 4 % 8 {
        0 => 0.0,
        1 => -length,
        _ => length,
    };
    Sample(stretch.seen(&cam.ray(px, extent), from, length, (r(3) % node.media) as usize, px))
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let (stretch, cam) = (io.input::<medium_stretch::Value>(0).clone(), io.input::<camera::Value>(2).clone());
        let extent = io.extent;
        let out = Field::from_fn(io, |px| samples(self, px, extent, &*stretch, &*cam));
        io.put::<field::Value<Sample>>(0, Arc::new(out));
    }
}

pub type Is<'s> = crate::nodes::stretch_samples::StretchSamples<'s>;

pub fn component() -> Component {
    let whole = |name, default, doc| KnobDecl { name, default: Some(default), doc, step: 1.0, ..Default::default() };
    Component {
        inputs: vec![medium_stretch::port("stretch"), camera_data::port("view"), camera::port("camera")],
        outputs: vec![field::port::<Sample>("samples")],
        knobs: vec![
            whole("seed", 1.0, "which stretches and media"),
            whole("range", 32.0, "stretches start within this distance of the eye and are at most this long"),
            whole("media", 5.0, "how many of the world's media are asked of, from the first"),
        ],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 2, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("samples", Domain::Grid(Extent { input: 1, shape: &camera_data::PIXELS }))
        }],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{samples}"))],
        meta: &[("is", "probe")],
        probes: Some(0),
        ..Component::new(
            "Samples what media do to the light: what one of them keeps and adds over a random stretch of each pixel's ray.",
            mr_core::node_maker(|k| {
                let number = |name| (k.get(name) as u32).max(1);
                Box::new(Node { seed: k.get("seed") as u32, range: number("range"), media: number("media") })
            }),
        )
    }
}
