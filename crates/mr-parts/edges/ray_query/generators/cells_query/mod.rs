//! The reference query over changes: the non-empty cells kept in (z, y, x) order, each ray
//! through the edge type's shared reference walk (the nearest box along the ray).
mod known;

use std::collections::BTreeMap;

use crate::edges::{
    ray_query::{self, Allowed, Finds, Hit, Members, Rules},
    the_world::geometry,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Write};

/// The cells, and how a ray meets them where it touches faces, edges or corners.
pub struct Cells(ray_query::Binned, Allowed);

impl Finds for Cells {
    fn find<O: Members>(&self, ray: &Ray, tmax: f32, none: O) -> Option<Hit<O>> {
        ray_query::nearest_cell_by(&self.0, ray, tmax, &self.1, none)
    }
}

/// The cells, keyed (z, y, x); how corner cases are decided.
pub struct Node(BTreeMap<[i32; 3], u16>, Allowed);

/// Its query, for scalar code built together and its node's own `call` alike: the cells, in
/// order.
#[inline]
pub fn query(node: &Node) -> Cells {
    Cells(node.0.iter().map(|(k, m)| ([k[2], k[1], k[0]], *m)).collect::<Vec<_>>().into(), node.1.clone())
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            let changes: &geometry::Value = io.input(0);
            for c in changes.iter() {
                let key = [c.cell[2], c.cell[1], c.cell[0]];
                if c.material == 0 {
                    self.0.remove(&key);
                } else {
                    self.0.insert(key, c.material);
                }
            }
        } else {
            ray_query::put(io, 0, query(self));
        }
    }
    fn words(&self) -> Vec<Vec<u32>> {
        vec![self.0.iter().flat_map(|(k, m)| [k[0] as u32, k[1] as u32, k[2] as u32, *m as u32]).collect()]
    }
    fn takes_words(&self) -> bool {
        true
    }
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        let cells = words[0].as_chunks::<4>().0;
        self.0 = cells.iter().map(|w| ([w[0] as i32, w[1] as i32, w[2] as i32], w[3] as u16)).collect();
    }
}

/// The reference, as the component of its node type declares it.
pub fn reference() -> Component {
    Component {
        inputs: vec![crate::edges::the_world::port("changes").reads("geometry").asynchronous()],
        outputs: vec![ray_query::port("query").gives(ray_query::ORIENTATION)],
        knobs: Rules::knobs(),
        functions: vec![
            FnDecl {
                reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::State],
                writes: vec![Write::State],
                apis: vec!["scalar"],
                ..FnDecl::new("update", Domain::Once)
            },
            FnDecl {
                reads: vec![Read::State],
                writes: vec![Write::Output { port: 0, how: Out::Callable }],
                apis: vec!["scalar"],
                ..FnDecl::new("query", Domain::Open)
            },
        ],
        code: vec![("scalar", concat!(module_path!(), "::{query}"))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        cases: Rules::cases(),
        ..Component::new(
            "Reference: the nearest box of the changed world's cells along the ray.",
            mr_core::node_maker(|k| Box::new(Node(BTreeMap::new(), Allowed::of(k)))),
        )
    }
}

pub type Is<'s> = crate::nodes::changes_query::ChangesQuery<'s>;

/// The generator the type lists: the reference itself, so that its known answers vouch for what
/// it feeds.
pub fn component() -> Component {
    Component { meta: &[("is", "generator")], ..reference() }
}
