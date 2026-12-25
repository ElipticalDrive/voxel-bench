//! The reference storage: every non-empty cell in an ordered map, its bounds found by looking
//! at every cell. Simple enough to trust.
#[cfg(test)]
mod forgetful;
mod known;

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::edges::{
    voxel_volume::{self, VoxelVolume},
    the_world::geometry,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

#[derive(Clone, Default)]
pub struct Cells(BTreeMap<[i32; 3], u16>);

impl VoxelVolume for Cells {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        voxel_volume::enclosing(self.0.keys().copied())
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        self.0.get(&cell).copied().unwrap_or(0)
    }
}

pub struct Node(Arc<Cells>);

/// Its volume, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn volume(node: &Node) -> Arc<Cells> {
    node.0.clone()
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            let changes: &geometry::Value = io.input(0);
            let cells = Arc::make_mut(&mut self.0);
            geometry::Cells::apply(&mut cells.0, changes);
        } else {
            voxel_volume::give(io, 0, volume(self));
        }
    }
}

/// The reference, as the component of its node type declares it.
pub fn reference() -> Component {
    Component {
        inputs: vec![crate::edges::the_world::port("changes").reads("geometry").asynchronous()],
        outputs: vec![voxel_volume::port("volume")],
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
                ..FnDecl::new("volume", Domain::Open)
            },
        ],
        code: vec![("scalar", concat!(module_path!(), "::{volume}"))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference storage: an ordered map of the non-empty cells.",
            mr_core::node_maker(|_| Box::new(Node(Arc::default()))),
        )
    }
}

pub type Is<'s> = crate::nodes::changes_volume::ChangesVolume<'s>;

/// The generator the type lists: the reference itself, so that its known answers vouch for what
/// it feeds.
pub fn component() -> Component {
    Component { meta: &[("is", "generator")], ..reference() }
}
