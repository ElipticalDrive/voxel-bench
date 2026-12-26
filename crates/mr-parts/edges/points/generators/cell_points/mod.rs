//! The reference of a world's points: the centre of every solid cell with at least one side
//! facing an empty cell, one point of size 1 each, the last cell of the cells' map first: a set has
//! no order, and of points seen at equal t the first so listed is another than the least cell.
//! Cells with all six neighbours solid are left out: no ray from outside reaches them.
mod known;

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::edges::{
    points::{self, Point},
    the_world::geometry::{self, SIDES, beside},
};
use mr_core::{Component, DynNode, Io};

#[derive(Default)]
struct Node(BTreeMap<[i32; 3], u16>);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let changes: &geometry::Value = io.input(0);
        geometry::Cells::apply(&mut self.0, changes);
        let mut out = vec![];
        for (&cell, &material) in self.0.iter().rev() {
            if SIDES.iter().any(|&s| !self.0.contains_key(&beside(cell, s))) {
                out.push(Point { centre: cell.map(|c| c as f32 + 0.5), size: 1.0, material });
            }
        }
        io.put::<points::Value>(0, Arc::new(out));
    }
}

/// The reference, as the component of its node type declares it.
pub fn reference() -> Component {
    Component {
        inputs: vec![crate::edges::the_world::port("changes").reads("geometry").asynchronous()],
        outputs: vec![points::port("points")],
        functions: vec![geometry::from_changes("points")],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: the centre of every solid cell with a side facing an empty one.",
            mr_core::node_maker(|_| Box::new(Node::default())),
        )
    }
}

pub type Is<'s> = crate::nodes::changes_points::ChangesPoints<'s>;

/// The generator the type lists: the reference itself, so that its known answers vouch for what
/// it feeds.
pub fn component() -> Component {
    Component { meta: &[("is", "generator")], ..reference() }
}
