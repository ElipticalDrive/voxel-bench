//! The reference of points seen through a camera, the plainest splat: each pixel's camera ray
//! (origin `o`, direction `d`) is tested against every point in turn. A point covers the pixel
//! when the ray's point of closest approach to its centre, `o + t d` with `t = (centre - o) . d
//! / d . d`, has `0 <= t <= 1000` and lies within the cube of side `size` about the centre (each
//! coordinate within `size / 2` of it, edges included). The nearest `t` wins, of equal ones the
//! point whose cell is least by (z, y, x). The hit is that `t`, the point's cell and material,
//! and the orientation of the face of the cube the ray's largest direction component runs
//! against (the first axis of equal ones: x, y, z).
//! Against `face_rays` it is lossy by design: a point is a square facing along the ray, not the
//! cube's silhouette, so a pixel through a cube's corner or edge may be missed or covered by
//! the point of a cell that is not the one entered; `t` is the closest approach, up to a cell
//! nearer than the entry; the face is that of the ray's main axis, not the plane entered.
use crate::nodes::points_hits::known;

use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data,
    field::{self, Field},
    points::{self, Point},
    ray_query::{self, Hit, Set},
};
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

/// The parts its hits hold.
pub struct Node(u32);

impl ray_query::Holding for Node {
    fn run<S: Set>(&mut self, io: &mut Io) {
        Node::run::<S>(self, io)
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.0;
        ray_query::run(self, held, io)
    }
}

/// The nearest point along pixel `px`'s ray, for scalar code built together (the camera compiled
/// in where the build gives it as its provider's own value) and its node's own `call` alike.
#[inline]
pub fn hits<O: Set, C: Camera + ?Sized>(_: &Node, px: [u32; 2], screen: [u32; 2], cam: &C, set: &points::Value) -> Hit<O> {
    let ray = cam.ray(px, screen);
    let order = |p: &Point| {
        let c = p.cell();
        [c[2], c[1], c[0]]
    };
    let mut best: Option<(f32, &Point, [i8; 3])> = None;
    for p in set.iter() {
        let Some((t, n)) = points::cover(p, ray.origin, ray.dir, 1000.0) else { continue };
        if best.is_none_or(|(bt, bp, _)| t < bt || (t == bt && order(p) < order(bp))) {
            best = Some((t, p, n));
        }
    }
    best.map_or(Hit::MISS, |(t, p, n)| Hit::new(t, p.cell(), p.material).orientation(|| n.map(f32::from)).placed(&ray))
}
ray_query::holdings!(hits<C: Camera>(node: &Node, px: [u32; 2], screen: [u32; 2], cam: &C,
    set: &points::Value) -> Hit<O>);

impl Node {
    fn run<O: Set>(&self, io: &mut Io) {
        let cam: &camera::Value = io.input(0);
        let set: &points::Value = io.input(1);
        let screen = io.extent;
        let out = Field::from_fn(io.extent, io.rows, |px| hits(self, px, screen, &**cam, set));
        io.put::<field::Value<Hit<O>>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![camera::port("camera"), points::port("points"), camera_data::port("view")],
        outputs: vec![field::parted::<ray_query::Hits>("hits").gives(ray_query::ORIENTATION).gives(ray_query::PLACE).gives(ray_query::DIRECTION)],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("hits", Domain::Grid(Extent { input: 2, shape: camera_data::pixels }))
        }],
        code: vec![("scalar", ray_query::holdings_code!("hits", "hits"))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        loss: mr_core::Loss::Design,
        ..Component::new(
            "Reference: the nearest point whose cube the closest approach of the pixel's camera ray lies in.",
            mr_core::node_maker(|k| Box::new(Node(ray_query::held_out(k, 0)))),
        )
    }
}
