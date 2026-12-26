//! The reference of the world's media lit by the sky over a stretch of a ray (node type
//! `medium_stretches`, subtype `scattering` `sky_scattered`), in f64: of the medium asked, per channel
//! the light kept exp(-tau), tau the extinction's integral over the stretch
//! (`Medium::depth_exact`, the world's description's), and the light added sky q (1 - exp(-tau)),
//! q the medium's scattering share in the channel, each rounded to f32 once; without the feature
//! `lighting` none is added, and the sky's light is no input. A medium holding what
//! it does not render (emission, an uneven phase, refraction) it refuses
//! ([`medium_stretches::rendered`]), rather than ignore it.
mod known;

use std::sync::Arc;

use crate::edges::{
    medium_stretch::{self, Seen, Stretches},
    the_world::lighting::{media, sky::Lights},
};
use crate::nodes::medium_stretches::{self, SKY};
use mr_core::{Access, Component, DynNode, Io, Ray};

/// Its media lit by the sky (only with lighting), asked over any stretch.
pub struct Fogged {
    media: media::Value,
    sky: Option<[f32; 3]>,
}

impl Stretches for Fogged {
    fn seen(&self, ray: &Ray, from: f32, length: f32, which: usize, _: [u32; 2]) -> Seen {
        let Some(m) = medium_stretches::rendered(&self.media, which, length) else { return Seen::CLEAR };
        let tau = m.depth_exact(ray, f64::from(from), f64::from(length));
        let scattered = |sky: [f32; 3]| [0, 1, 2].map(|k| (f64::from(sky[k]) * f64::from(m.scattering[k]) * -(-tau[k]).exp_m1()) as f32);
        Seen { kept: tau.map(|t| (-t).exp() as f32), added: self.sky.map_or([0.0; 3], scattered) }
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
        functions: vec![medium_stretches::function(vec!["scalar"], &[(SKY, Access::AtAny)])],
        code: vec![("scalar", concat!("$with extent\n$end\n$with transparency\n$end\n$with lighting\n$end\n", module_path!(), "::{stretch}"))],
        meta: &[("is", "reference"), ("scattering", "sky_scattered")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference, in f64: the world's media lit by the sky over a stretch of a ray: per channel exp(-optical depth) of the light kept, and the sky times the medium's scattering share times the rest scattered in, nothing without lighting.",
            mr_core::node_maker(|_| Box::new(Node)),
        )
    })
}

/// Made without lighting the node keeps the same of the light and adds none.
#[cfg(test)]
#[test]
fn without_lighting_nothing_is_added() {
    for k in medium_stretches::known::unlit(2) {
        mr_core::known::run(&component(), &k).unwrap_or_else(|e| panic!("{e}"));
    }
}
