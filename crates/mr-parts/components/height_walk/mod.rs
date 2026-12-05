//! The reference heightfield query: every cell of every column, in (z, y, x) order, through
//! the edge type's shared reference walk (the nearest box along the ray).
mod known;

use crate::edges::{
    heightfield::{self, Heightfield},
    ray_query::{self, Allowed, Hit, Set, RayQuery, Rules},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Write};

/// The cells, and how a ray meets them where it touches faces, edges or corners.
pub struct Cells(ray_query::Binned, Allowed);

impl<O: Set> RayQuery<O> for Cells {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>> {
        ray_query::nearest_cell_by(&self.0, ray, tmax, &self.1)
    }
}

/// How corner cases are decided, and the parts its query's hits hold.
pub struct Node(Allowed, u32);

/// Its query, for scalar code built together (the heightfield compiled in where the build gives
/// it as its provider's own value) and its node's own `call` alike.
#[inline]
pub fn cast<H: Heightfield>(node: &Node, heightfield: H) -> Cells {
    Cells(heightfield::cells(&heightfield).into(), node.0.clone())
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let h: &heightfield::Value = io.input(0);
        ray_query::put(io, 0, self.1, cast(self, h.clone()));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![heightfield::port("heightfield")],
        outputs: vec![ray_query::port("query").gives(ray_query::ORIENTATION)],
        knobs: Rules::knobs(),
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("cast", Domain::Open)
        }],
        code: vec![("scalar", concat!(module_path!(), "::{cast}"))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        cases: Rules::cases(),
        ..Component::new(
            "Reference: the nearest box of every column's cells along the ray.",
            mr_core::node_maker(|k| Box::new(Node(Allowed::of(k), ray_query::held_out(k, 0)))),
        )
    }
}
