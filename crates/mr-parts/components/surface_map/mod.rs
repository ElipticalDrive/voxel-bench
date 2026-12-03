//! The reference of the top surface: every non-empty cell in an ordered map; a column is found
//! by looking at every cell of its (x, z) (lowest to highest, of the highest cell's material),
//! the bounds by looking at every cell. Gives the heightfield and the volume it fills. Simple
//! enough to trust.
mod known;

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::edges::{
    heightfield::{self, Column, Heightfield},
    voxel_volume::{self, VoxelVolume},
    world_changes,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

#[derive(Clone, Default)]
pub struct Cells(BTreeMap<[i32; 3], u16>);

impl Heightfield for Cells {
    fn bounds(&self) -> ([i32; 2], [i32; 2]) {
        let (lo, hi) = VoxelVolume::bounds(self);
        ([lo[0], lo[2]], [hi[0], hi[2]])
    }
    fn column(&self, x: i32, z: i32) -> Option<Column> {
        let mut ys = self.0.iter().filter(|(c, _)| c[0] == x && c[2] == z);
        let (first, &m) = ys.next()?;
        let mut c = Column { bottom: first[1], top: first[1], material: m };
        for (cell, &m) in ys {
            if cell[1] < c.bottom {
                c.bottom = cell[1];
            }
            if cell[1] > c.top {
                (c.top, c.material) = (cell[1], m);
            }
        }
        Some(c)
    }
}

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
        match self.column(cell[0], cell[2]) {
            Some(c) if (c.bottom..=c.top).contains(&cell[1]) => c.material,
            _ => 0,
        }
    }
}

pub struct Node(Arc<Cells>);

/// Its heightfield, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn heightfield(node: &Node) -> Arc<Cells> {
    node.0.clone()
}

/// Its volume, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn filled(node: &Node) -> Arc<Cells> {
    node.0.clone()
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        match f {
            0 => {
                let changes: &world_changes::Value = io.input(0);
                let cells = Arc::make_mut(&mut self.0);
                for c in changes.iter() {
                    if c.material == 0 {
                        cells.0.remove(&c.cell);
                    } else {
                        cells.0.insert(c.cell, c.material);
                    }
                }
            }
            1 => heightfield::give(io, 0, heightfield(self)),
            _ => voxel_volume::give(io, 1, filled(self)),
        }
    }
}

pub fn component() -> Component {
    let open = |name, port| FnDecl {
        name,
        domain: Domain::Open,
        reads: vec![Read::State],
        writes: vec![Write::Output { port, how: Out::Callable }],
        pure: true,
        apis: vec!["scalar"],
    };
    Component {
        doc: "Reference top surface: columns found from an ordered map of the non-empty cells.",
        inputs: vec![world_changes::port("changes").asynchronous()],
        outputs: vec![heightfield::port("heightfield"), voxel_volume::port("filled")],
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
            open("heightfield", 0),
            open("filled", 1),
        ],
        new: mr_core::node_maker(|_| Box::new(Node(Arc::default()))),
        code: vec![("scalar", concat!(module_path!(), "::{heightfield, filled}"))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        cases: Default::default(),
    }
}
