//! What the world's media do to the light over a stretch of a ray, lit by the sky (node type
//! `medium_stretches`, subtype `scattering` `sky_scattered`, fog): of the medium asked, per colour
//! channel the optical depth tau over the stretch (`Medium::depth`, the world's description's: the
//! extinction times the length where the medium is even), of the light it keeps exp(-tau), and adds
//! the sky's light times the medium's scattering share times 1 - exp(-tau)
//! (`sky::seen_through::share`, without cancellation). Of the medium it reads only the extinction,
//! the halving, the base and the scattering share; every shape the description composes alike,
//! none a component of its own. Each step an f32 one (the depth's exponents double-f32), alike in
//! scalar code and WGSL but for exp, which WGSL need not round correctly (off by most where next to
//! nothing is kept, an optical depth past 80). The sky's light is taken unshadowed, so it is the
//! same whatever the lights' extent and whatever lets light through. Without the feature
//! `lighting` it adds nothing, and the sky's light is no input.
use std::sync::Arc;

use crate::edges::{
    medium_stretch::{self, Seen, Stretches},
    the_world::lighting::{media, sky::{self, Lights}},
};
use crate::nodes::medium_stretches::{self, SKY};
use mr_core::{Access, Component, DynNode, Io, Ray};

const WGSL: &str = concat!(
    media::depth_wgsl!(),
    "
fn $self.stretch.seen(ray: Ray, start: f32, length: f32, which: u32, px: vec2<u32>) -> MediumSeen {",
    medium_stretches::found_wgsl!(),
    "    let tau = $self.media_depth(me, ray, start, length);
$with lighting
    // The sky's light, unshadowed: the same with lights of a size and with surfaces letting light through.
$with extent
$end
$with transparency
$end
    let l = $any.sky(0u);
    let taken = vec3<f32>(lights_share(tau.x), lights_share(tau.y), lights_share(tau.z));
    let towards = vec3<f32>(l.r, l.g, l.b) * vec3<f32>(me.scattering_r, me.scattering_g, me.scattering_b);
    return MediumSeen(exp(-tau), towards * taken);
$else
    return MediumSeen(exp(-tau), vec3<f32>(0.0));
$end
}
"
);

/// Its media lit by the sky (only with lighting), asked over any stretch.
pub struct Fogged {
    media: media::Value,
    sky: Option<[f32; 3]>,
}

impl Stretches for Fogged {
    #[inline]
    fn seen(&self, ray: &Ray, from: f32, length: f32, which: usize, _: [u32; 2]) -> Seen {
        let Some(m) = medium_stretches::found(&self.media, which, length) else { return Seen::CLEAR };
        let tau = m.depth(ray, from, length);
        Seen {
            kept: tau.map(|t| (-t).exp()),
            added: self.sky.map_or([0.0; 3], |sky| [0, 1, 2].map(|k| sky[k] * m.scattering[k] * sky::seen_through::share(tau[k]))),
        }
    }
}

pub struct Node;

/// Its media, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn stretch(_: &Node, media: &media::Value, l: Option<&Lights>) -> Fogged {
    Fogged { media: Arc::clone(media), sky: l.map(|l| l.sky) }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let fogged = stretch(self, io.input(medium_stretches::MEDIA), io.input_if(SKY));
        medium_stretch::put(io, 0, fogged);
    }
}

pub type Is<'s> = crate::nodes::medium_stretches::MediumStretches<'s>;

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: medium_stretches::ports(medium_stretches::unshadowed()),
        outputs: vec![medium_stretches::stretch()],
        functions: vec![medium_stretches::function(vec!["scalar", "wgsl"], &[(SKY, Access::AtAny)])],
        code: vec![
            ("wgsl", WGSL),
            ("scalar", concat!("$with extent\n$end\n$with transparency\n$end\n$with lighting\n$end\n", module_path!(), "::{stretch}")),
        ],
        meta: &[("is", "technique"), ("scattering", "sky_scattered")],
        // Of the light kept: exp(-tau) is off by the share tau is off by times tau, so by the more
        // steps the less is kept (tau some rounding steps off, at 70 a hundred times as many). A GPU
        // gives 0 for a number below 2^-126, however many steps from 0 that is: 750552 seen, where
        // 1.05e-39 is kept.
        loss: mr_core::Loss::Rounding(&[("cpu", 212), ("gpu", 750552)]),
        ..Component::new(
            "The world's media lit by the sky over a stretch of a ray: per channel exp(-optical depth) of the light kept, and the sky times the medium's scattering share times the rest scattered in, nothing without lighting.",
            mr_core::node_maker(|_| Box::new(Node)),
        )
    })
}
