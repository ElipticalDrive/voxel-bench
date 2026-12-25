//! A probe of shares of lights for the checks of components: one point per pixel, drawn within
//! `range` cells each side of the origin without rounding (`crate::random::exact`), and one of the
//! first `lights` lights of the world's list; the share the pixel is answered there, and with the
//! feature `coloured_shadows` that of each colour. `seed` chooses points and lights.
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
    light_share::{self, COLOUR, Sample, Shares},
};
use crate::featured::COLOURED_SHADOWS;
use crate::random::{exact, hash};
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Write};

const WGSL: &str = concat!(
    crate::random::hash_wgsl!(),
    crate::random::exact_wgsl!(),
    "fn $self.samples(px: vec2<u32>, screen: vec2<u32>) -> ShareSample {
    let i = 4u * (px.y * screen.x + px.x);
    let s = $self.hash(u32($knob.seed));
    let r = max(u32($knob.range), 1u);
    let p = vec3<f32>($self.exact($self.hash(s ^ i), r), $self.exact($self.hash(s ^ (i + 1u)), r), $self.exact($self.hash(s ^ (i + 2u)), r));
    let share = $share.share(p, $self.hash(s ^ (i + 3u)) % max(u32($knob.lights), 1u), px);
$holds share.colour
    return ShareSample(share.x, share.y, share.z, share.w);
$else
    return ShareSample(share, 0.0, 0.0, 0.0);
$end
}
"
);

pub struct Node {
    seed: u32,
    range: u32,
    lights: u32,
    /// Whether its share holds the colours'.
    coloured: bool,
}

fn sample<S: Shares + ?Sized>(node: &Node, px: [u32; 2], extent: [u32; 2], share: &S, coloured: bool) -> Sample {
    let i = 4 * (px[1] * extent[0] + px[0]);
    let r = |k: u32| hash(hash(node.seed) ^ (i + k));
    let (p, which) = ([0, 1, 2].map(|a| exact(r(a), node.range)), (r(3) % node.lights) as usize);
    let [one] = share.share(p, which, px);
    Sample { one, colours: if coloured { share.share(p, which, px) } else { [0.0; 3] } }
}

/// The probe asking the colours' shares too (`COLOURED`), or the one number alone.
pub struct Asks<const COLOURED: bool>;

impl<const COLOURED: bool> Asks<COLOURED> {
    /// The sample at pixel `px`, for scalar code built together (the share compiled in where the
    /// build gives it as its provider's own value).
    #[inline]
    pub fn samples<S: Shares + ?Sized>(node: &Node, px: [u32; 2], extent: [u32; 2], share: &S) -> Sample {
        sample(node, px, extent, share, COLOURED)
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let (share, extent) = (io.input::<light_share::Value>(0).clone(), io.extent);
        let out = Field::from_fn(io, |px| sample(self, px, extent, &*share, self.coloured));
        io.put::<field::Value<Sample>>(0, Arc::new(out));
    }
}

pub type Is<'s> = crate::nodes::share_samples::ShareSamples<'s>;

pub fn component() -> Component {
    let whole = |name, default, doc| KnobDecl { name, default, doc, step: 1.0, ..Default::default() };
    crate::featured::by_view(Component {
        inputs: vec![light_share::port("share").reads_with(COLOUR, COLOURED_SHADOWS), camera_data::port("view")],
        outputs: vec![field::port::<Sample>("samples")],
        knobs: vec![
            whole("seed", 1.0, "which points and lights"),
            whole("range", 12.0, "points are drawn within this many cells of the origin"),
            whole("lights", 3.0, "how many of the world's lights are asked of, from the first"),
        ],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("samples", Domain::Grid(Extent { input: 1, shape: &camera_data::PIXELS }))
        }],
        code: vec![
            ("wgsl", WGSL),
            ("scalar", concat!(module_path!(), "::{Asks::<\n$holds share.colour\ntrue\n$else\nfalse\n$end\n>::samples}\n")),
        ],
        meta: &[("is", "probe")],
        probes: Some(0),
        ..Component::new(
            "Samples the shares of lights: how much of a random one of them each random point sees.",
            mr_core::node_maker(|k| {
                let number = |name| (k.get(name) as u32).max(1);
                Box::new(Node { seed: k.get("seed") as u32, range: number("range"), lights: number("lights"), coloured: k.input_holds(0, COLOUR) })
            }),
        )
    })
}
