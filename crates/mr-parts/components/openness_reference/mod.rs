//! The reference of how open the sky is at a point, as plainly as it is stated ([`Rays`]'s
//! `open`): of the first `occlusion_rays` of the eight cube diagonals, each negated where it points
//! behind the surface, the share whose ray from the point meets nothing up to 2 (in units of the
//! diagonal); 1 for a surface with no orientation.
mod known;

use crate::edges::{
    ray_query::{Finds, Plain, RayQuery},
    sky_openness::{self, Openness},
    the_world::lighting::sky::knobs,
};
use crate::nodes::sky_opennesses;
use mr_core::{Component, DynNode, Io, Ray};

/// How far an occlusion ray goes, in units of its direction (a cube's diagonal, length sqrt 3).
const NEAR: f32 = 2.0;

/// The node: its occlusion rays per point.
pub struct Node {
    rays: u32,
}

/// Its openness, asked at any point.
pub struct Rays<Q>(Q, u32);

impl<Q: Finds> Openness for Rays<Q> {
    /// Of the diagonals (diagonal i: per axis x, y, z, -1 where bit 0, 1, 2 of i is set, else 1),
    /// each negated where n . d < 0, the share meeting nothing.
    fn open(&self, p: [f32; 3], n: [f32; 3], _: [u32; 2]) -> f32 {
        if n == [0.0; 3] {
            return 1.0;
        }
        let Rays(query, rays) = self;
        let free = (0..*rays)
            .filter(|i| {
                let e = [0, 1, 2].map(|a| if i >> a & 1 == 1 { -1.0 } else { 1.0 });
                let dir = if n[0] * e[0] + n[1] * e[1] + n[2] * e[2] < 0.0 { e.map(|x: f32| -x) } else { e };
                RayQuery::<Plain>::cast(query, &Ray { origin: p, dir }, NEAR).is_none()
            })
            .count();
        free as f32 / *rays as f32
    }
}

/// Its openness, for scalar code built together (the query compiled in where the build gives it
/// as its provider's own value) and its node's own `call` alike.
#[inline]
pub fn openness<Q: Finds>(node: &Node, query: Q) -> Rays<Q> {
    Rays(query, node.rays)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        sky_opennesses::run(io, |q| openness(self, q));
    }
}

pub type Is<'s> = crate::nodes::sky_opennesses::SkyOpennesses<'s>;

pub fn component() -> Component {
    Component {
        inputs: sky_opennesses::ports(),
        outputs: vec![sky_openness::port("openness")],
        knobs: knobs::OCCLUSION_RAYS.to_vec(),
        functions: vec![sky_opennesses::function(vec!["scalar"])],
        code: vec![("scalar", concat!(module_path!(), "::{openness}"))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: the share of the first occlusion rays along the cube's diagonals, turned to the surface's side, meeting nothing near.",
            mr_core::node_maker(|k| Box::new(Node { rays: (k.get("occlusion_rays") as u32).clamp(1, 8) })),
        )
    }
}
