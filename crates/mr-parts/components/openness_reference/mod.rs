//! The reference of how open the sky is at a point, as plainly as it is stated ([`Rays`]'s
//! `open`): of the first `occlusion_rays` of the eight cube diagonals, each negated where it points
//! behind the surface, the share whose ray from the point meets nothing up to the knob `reach`
//! (in units of the diagonal); 1 for a surface with no orientation. Beside it the truth those few rays estimate: the same share over
//! every direction of the surface's side ([`directions::about`], as dense as the cosine to its
//! orientation), each ray as long in the world as a diagonal's.
mod known;
#[cfg(test)]
mod planted;

use crate::edges::{
    ray_query::{Finds, Plain, RayQuery},
    sky_openness::{self, Openness},
    the_world::lighting::sky::knobs,
};
use crate::directions;
use crate::nodes::sky_opennesses;
use mr_core::{Component, DynNode, FnDecl, Io, Out, Ray, Write};

/// The node: its occlusion rays per point and how far each goes.
pub struct Node {
    rays: u32,
    reach: f32,
}

/// Its openness, asked at any point.
pub struct Rays<Q>(Q, u32, f32);

impl<Q: Finds> Openness for Rays<Q> {
    /// Of the diagonals (diagonal i: per axis x, y, z, -1 where bit 0, 1, 2 of i is set, else 1),
    /// each negated where n . d < 0, the share meeting nothing.
    fn open(&self, p: [f32; 3], n: [f32; 3], _: [u32; 2]) -> f32 {
        if n == [0.0; 3] {
            return 1.0;
        }
        let Rays(query, rays, reach) = self;
        let free = (0..*rays)
            .filter(|i| {
                let e = [0, 1, 2].map(|a| if i >> a & 1 == 1 { -1.0 } else { 1.0 });
                let dir = if n[0] * e[0] + n[1] * e[1] + n[2] * e[2] < 0.0 { e.map(|x: f32| -x) } else { e };
                RayQuery::<Plain>::cast(query, &Ray { origin: p, dir }, *reach).is_none()
            })
            .count();
        free as f32 / *rays as f32
    }
}

/// The truth, asked at any point: its query and how far a ray goes, in the world's unit.
pub struct Whole<Q>(Q, f32);

impl<Q: Finds> Openness for Whole<Q> {
    fn open(&self, p: [f32; 3], n: [f32; 3], _: [u32; 2]) -> f32 {
        if n == [0.0; 3] {
            return 1.0;
        }
        let ways = directions::about(n);
        let all = ways.len();
        let free = ways.filter(|&dir| RayQuery::<Plain>::cast(&self.0, &Ray { origin: p, dir }, self.1).is_none()).count();
        free as f32 / all as f32
    }
}

/// Its openness, for scalar code built together (the query compiled in where the build gives it
/// as its provider's own value) and its node's own `call` alike.
#[inline]
pub fn openness<Q: Finds>(node: &Node, query: Q) -> Rays<Q> {
    Rays(query, node.rays, node.reach)
}

/// Its truth, as [`openness`] its openness: a diagonal is sqrt 3 long, a direction of the truth 1.
#[inline]
pub fn truth<Q: Finds>(node: &Node, query: Q) -> Whole<Q> {
    Whole(query, node.reach * 3f32.sqrt())
}

impl DynNode for Node {
    fn call(&mut self, function: usize, io: &mut Io) {
        match function {
            0 => sky_opennesses::run(io, 0, |q| openness(self, q)),
            _ => sky_opennesses::run(io, 1, |q| truth(self, q)),
        }
    }
}

pub type Is<'s> = crate::nodes::sky_opennesses::SkyOpennesses<'s>;

pub fn component() -> Component {
    let openness = sky_opennesses::function(vec!["scalar"]);
    let truth = FnDecl { name: "truth", writes: vec![Write::Output { port: 1, how: Out::Callable }], ..openness.clone() };
    Component {
        inputs: sky_opennesses::ports(),
        outputs: vec![sky_openness::port("openness"), sky_openness::port("truth").truth_of("openness")],
        knobs: knobs::OCCLUSION_RAYS.to_vec(),
        functions: vec![openness, truth],
        code: vec![("scalar", concat!(module_path!(), "::{openness, truth}"))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: the share of the first occlusion rays along the cube's diagonals, turned to the surface's side, meeting nothing near; its truth by rays over the whole of that side.",
            mr_core::node_maker(|k| Box::new(Node { rays: (k.get("occlusion_rays") as u32).clamp(1, 8), reach: k.get("reach") as f32 })),
        )
    }
}
