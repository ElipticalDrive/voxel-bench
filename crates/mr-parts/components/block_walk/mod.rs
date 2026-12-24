//! The reference query over blocks: the cells the blocks cover, each met by the slab method as
//! a closed box (the ray's span inside each pair of parallel planes of the cell, their overlap
//! the span inside it), the nearest kept: the walk references' rules over the cells, so blocks
//! covering a world's solid cells answer as that world's cells do (`cell_walk`), however they
//! cut them. A ray starting inside a block hits it at 0, its orientation none. Corner cases as
//! the walk references decide them ([`Rules`]: `contact`, `crossing`, `tie`; cells listed by
//! z, y, x). Slow by design and simple enough to trust.
mod known;

use crate::edges::{
    blocks,
    ray_query::{self, Allowed, Finds, Hit, Members, Rules},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Write};

pub struct Cells(ray_query::Binned, Allowed);

impl Finds for Cells {
    fn find<O: Members>(&self, ray: &Ray, tmax: f32, none: O) -> Option<Hit<O>> {
        ray_query::nearest_cell_by(&self.0, ray, tmax, &self.1, none)
    }
}

/// The cells the blocks cover, in (z, y, x) order, as the walk references list them.
fn cells(set: &blocks::Value) -> Vec<ray_query::Cell> {
    let mut cells: Vec<ray_query::Cell> = set.iter().flat_map(|b| b.covers()).collect();
    cells.sort_by_key(|&(c, _)| [c[2], c[1], c[0]]);
    cells
}

/// Its query, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn query(node: &Node, set: &blocks::Value) -> Cells {
    Cells(cells(set).into(), node.0.clone())
}

pub struct Node(Allowed);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let set: &blocks::Value = io.input(0);
        ray_query::put(io, 0, query(self, set));
    }
}

pub type Is<'s> = crate::nodes::blocks_query::BlocksQuery<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![blocks::port("blocks")],
        outputs: vec![ray_query::port("query").gives(ray_query::ORIENTATION)],
        knobs: Rules::knobs(),
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            apis: vec!["scalar"],
            ..FnDecl::new("query", Domain::Open)
        }],
        code: vec![("scalar", concat!(module_path!(), "::{query}"))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        cases: Rules::cases(),
        ..Component::new(
            "Reference: the nearest cell of the blocks along the ray, each cell met by the slab method.",
            mr_core::node_maker(|k| Box::new(Node(Allowed::of(k)))),
        )
    }
}
