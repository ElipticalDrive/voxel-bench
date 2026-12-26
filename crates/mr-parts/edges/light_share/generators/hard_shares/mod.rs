//! Shares of lights for the checks of their readers on a device, where the reference has no
//! code, and natively the same: one ray towards each light's centre (`lights::toward`), all of the light where it meets
//! nothing before it and none where it does, of every colour alike.
use crate::edges::{
    light_share::{self, Shares},
    ray_query::{Exiting, Finds, Plain, panes::Panes},
    the_world::lighting::lights,
};
use crate::nodes::light_shares::{self, Around, panes};
use mr_core::{Component, DynNode, Io, Nil};

const WGSL: &str = "
fn $self.share.share(p: vec3<f32>, which: u32, px: vec2<u32>) -> $type.share {
    if (which >= $count.lights) { return $type.share(0.0); }
    let l = $any.lights(which);
    let q = $query.cast(Ray(p, light_toward(l, p)), light_reach(l, p, $knob.light_reach));
    return $type.share(select(0.0, 1.0, q.material == 0u));
}
";

/// The same natively, asked at any point.
pub struct Hard<Q>(Around<Q, Nil>);

impl<Q: Finds> Shares for Hard<Q> {
    fn share<const N: usize>(&self, p: [f32; 3], which: usize, _: [u32; 2]) -> [f32; N] {
        let Some(light) = self.0.light(which) else { return [0.0; N] };
        panes::seen::<Plain, Q, Exiting, Q, _, N>(&self.0.query, None::<&Panes<Q>>, p, &light, self.0.far, 1, |_| lights::toward(&light, p))
    }
}

/// How far a light with a direction alone reaches.
pub struct Node(f32);

/// Its shares, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn share<Q: Finds>(node: &Node, lights: &lights::Value, query: Q) -> Hard<Q> {
    Hard(Around::of(lights, query, Nil, Default::default(), None, (1, node.0)))
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        light_shares::run(io, Nil, |ls, q, _, _| share(self, ls, q));
    }
}

pub type Is<'s> = crate::nodes::light_shares::LightShares<'s>;

pub fn component() -> Component {
    Component {
        inputs: light_shares::ports(lights::reading("lights")),
        outputs: vec![light_share::port("share").gives(light_share::COLOUR)],
        functions: vec![light_shares::function(vec!["scalar", "wgsl"])],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{share}"))],
        meta: &[("is", "generator")],
        ..Component::new(
            "The share of a light one ray towards its centre finds, all or nothing, for the checks of components on a device.",
            mr_core::node_maker(|k| Box::new(Node(lights::far(k)))),
        )
    }
}
