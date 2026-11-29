//! A storage: a hash map from cell to material, holding only non-empty cells, with their
//! bounding box kept as changes arrive.
use std::{collections::HashMap, sync::Arc};

use crate::edges::{
    voxel_volume::{self, VoxelVolume},
    world_changes,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Port, Read, Write};

#[derive(Clone, Default)]
struct Cells {
    map: HashMap<[i32; 3], u16>,
    /// The bounds of `map`'s cells; may be loose after cells are emptied.
    min: [i32; 3],
    max: [i32; 3],
}

impl VoxelVolume for Cells {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        (self.min, self.max)
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        self.map.get(&cell).copied().unwrap_or(0)
    }
}

struct Node(Arc<Cells>);

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        match f {
            0 => {
                let changes: &world_changes::Value = io.input(0);
                if changes.is_empty() {
                    return;
                }
                let cells = Arc::make_mut(&mut self.0);
                for ch in changes.iter() {
                    if ch.material == 0 {
                        cells.map.remove(&ch.cell);
                        continue;
                    }
                    if cells.map.is_empty() {
                        (cells.min, cells.max) = (ch.cell, ch.cell.map(|v| v + 1));
                    }
                    cells.min = [0, 1, 2].map(|a| cells.min[a].min(ch.cell[a]));
                    cells.max = [0, 1, 2].map(|a| cells.max[a].max(ch.cell[a] + 1));
                    cells.map.insert(ch.cell, ch.material);
                }
            }
            _ => io.put::<voxel_volume::Value>(0, self.0.clone()),
        }
    }
}

pub fn component() -> Component {
    Component {
        doc: "A hash map of the non-empty cells.",
        inputs: vec![Port::of::<world_changes::Value>("changes")],
        outputs: vec![Port::of::<voxel_volume::Value>("volume")],
        knobs: vec![],
        functions: vec![
            FnDecl {
                name: "update",
                domain: Domain::Items { input: 0 },
                reads: vec![Read::Input { input: 0, how: Access::AtOwn }],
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
    }
}
