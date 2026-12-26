//! How open the sky is by a few occlusion rays: the share of them meeting nothing. The rays: the
//! first `occlusion_rays` of the eight cube diagonals, each turned to the surface's side, reaching
//! as far as the knob `reach` says (in units of the diagonal); a surface with no orientation is
//! unoccluded.

use crate::edges::{
    field,
    ray_query::{Finds, Plain, RayQuery},
    sky_openness::{self, Openness},
    the_world::lighting::sky::knobs,
};
use crate::nodes::sky_opennesses;
use mr_core::{Component, DynNode, Io, Ray};

/// Diagonal `i` (0 to 7): per axis x, y, z, -1 where bit 0, 1, 2 of `i` is set, else 1.
fn diagonal(i: u32) -> [f32; 3] {
    [0, 1, 2].map(|a| if i >> a & 1 == 1 { -1.0 } else { 1.0 })
}

const WGSL: &str = concat!(
    field::map::quotient_wgsl!(),
    "
fn $self.openness.open(p: vec3<f32>, n: vec3<f32>, px: vec2<u32>) -> f32 {
    if (all(n == vec3<f32>(0.0))) { return 1.0; }
    let rays = clamp(u32($knob.occlusion_rays), 1u, 8u);
    var free = 0u;
    for (var i = 0u; i < rays; i++) {
        // Diagonal i: -1 on each axis whose bit of i is set, turned to the face's side.
        var e = vec3<f32>(1.0);
        if ((i & 1u) != 0u) { e.x = -1.0; }
        if ((i & 2u) != 0u) { e.y = -1.0; }
        if ((i & 4u) != 0u) { e.z = -1.0; }
        if (n.x * e.x + n.y * e.y + n.z * e.z < 0.0) { e = -e; }
        let q = $query.cast(Ray(p, e), $knob.reach);
        if (q.material == 0u) { free += 1u; }
    }
    return $self.quotient(i32(free), i32(rays));
}
"
);

/// The node: its occlusion rays and how far each goes.
pub struct Node {
    rays: u32,
    reach: f32,
}

/// Its openness, asked at any point, by so many rays of its query.
pub struct Diagonals<Q>(Q, u32, f32);

impl<Q: Finds> Openness for Diagonals<Q> {
    #[inline]
    fn open(&self, p: [f32; 3], n: [f32; 3], _: [u32; 2]) -> f32 {
        if n == [0.0; 3] {
            return 1.0;
        }
        let Diagonals(query, rays, reach) = self;
        let free = (0..*rays)
            .filter(|&i| {
                let e = diagonal(i);
                let dir = if n[0] * e[0] + n[1] * e[1] + n[2] * e[2] < 0.0 { e.map(|x| -x) } else { e };
                RayQuery::<Plain>::cast(query, &Ray { origin: p, dir }, *reach).is_none()
            })
            .count();
        free as f32 / *rays as f32
    }
}

/// Its openness, for scalar code built together (the query compiled in where the build gives it
/// as its provider's own value) and its node's own `call` alike.
#[inline]
pub fn openness<Q: Finds>(node: &Node, query: Q) -> Diagonals<Q> {
    Diagonals(query, node.rays, node.reach)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        sky_opennesses::run(io, 0, |q| openness(self, q));
    }
}

pub type Is<'s> = crate::nodes::sky_opennesses::SkyOpennesses<'s>;

pub fn component() -> Component {
    Component {
        inputs: sky_opennesses::ports(),
        outputs: vec![sky_openness::port("openness")],
        knobs: knobs::OCCLUSION_RAYS.to_vec(),
        functions: vec![sky_opennesses::function(vec!["scalar", "wgsl"])],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{openness}"))],
        meta: &[("is", "technique")],
        ..Component::new(
            "The share of a few occlusion rays along the cube's diagonals, turned to the surface's side, meeting nothing near.",
            mr_core::node_maker(|k| Box::new(Node { rays: (k.get("occlusion_rays") as u32).clamp(1, 8), reach: k.get("reach") as f32 })),
        )
    }
}
