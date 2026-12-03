//! The reference storage: every non-empty cell in an ordered map, its bounds found by looking
//! at every cell. Simple enough to trust.
mod known;

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::edges::{
    voxel_volume::{self, VoxelVolume},
    world_changes,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

#[derive(Clone, Default)]
struct Cells(BTreeMap<[i32; 3], u16>);

impl VoxelVolume for Cells {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        let mut cells = self.0.keys();
        let Some(&first) = cells.next() else { return ([0; 3], [0; 3]) };
        let (mut lo, mut hi) = (first, first.map(|v| v + 1));
        for c in cells {
            for a in 0..3 {
                lo[a] = lo[a].min(c[a]);
                hi[a] = hi[a].max(c[a] + 1);
            }
        }
        (lo, hi)
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        self.0.get(&cell).copied().unwrap_or(0)
    }
}

struct Node(Arc<Cells>);

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            let changes: &world_changes::Value = io.input(0);
            let cells = Arc::make_mut(&mut self.0);
            for c in changes.iter() {
                if c.material == 0 {
                    cells.0.remove(&c.cell);
                } else {
                    cells.0.insert(c.cell, c.material);
                }
            }
        } else {
            io.put::<voxel_volume::Value>(0, crate::indirect::shared(self.0.clone()));
        }
    }
}

pub fn component() -> Component {
    Component {
        doc: "Reference storage: an ordered map of the non-empty cells.",
        inputs: vec![world_changes::port("changes").asynchronous()],
        outputs: vec![voxel_volume::port("volume")],
        knobs: vec![],
        functions: vec![
            FnDecl {
                name: "update",
                domain: Domain::Once,
                reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::State],
                writes: vec![Write::State],
                pure: true,
                apis: vec!["scalar"],
            },
            FnDecl {
                name: "volume",
                domain: Domain::Open,
                reads: vec![Read::State],
                writes: vec![Write::Output { port: 0, how: Out::Callable }],
                pure: true,
                apis: vec!["scalar"],
            },
        ],
        new: |_| Box::new(Node(Arc::default())),
        code: vec![],
        meta: &[("is", "reference")],
        known: known::answers,
        cases: Default::default(),
    }
}
