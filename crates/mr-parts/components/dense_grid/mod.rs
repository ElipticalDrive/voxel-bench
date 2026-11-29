//! A storage: one material per cell in a dense box that grows to hold every change.
use std::sync::Arc;

use crate::edges::{
    voxel_volume::{self, VoxelVolume},
    world_changes::{self, Change},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

#[derive(Clone, Default)]
struct Grid {
    min: [i32; 3],
    size: [i32; 3],
    cells: Vec<u16>,
}

impl Grid {
    fn index(&self, c: [i32; 3]) -> Option<usize> {
        let l = [c[0] - self.min[0], c[1] - self.min[1], c[2] - self.min[2]];
        (0..3).all(|a| l[a] >= 0 && l[a] < self.size[a]).then(|| ((l[2] * self.size[1] + l[1]) * self.size[0] + l[0]) as usize)
    }

    /// Grows the box to hold `c`, copying what is there.
    fn reach(&mut self, c: [i32; 3]) {
        if self.index(c).is_some() {
            return;
        }
        let (min, max) = if self.cells.is_empty() {
            (c, [c[0] + 1, c[1] + 1, c[2] + 1])
        } else {
            let max = [self.min[0] + self.size[0], self.min[1] + self.size[1], self.min[2] + self.size[2]];
            ([0, 1, 2].map(|a| self.min[a].min(c[a])), [0, 1, 2].map(|a| max[a].max(c[a] + 1)))
        };
        let mut grown = Grid { min, size: [0, 1, 2].map(|a| max[a] - min[a]), cells: vec![] };
        grown.cells = vec![0; (grown.size[0] * grown.size[1] * grown.size[2]) as usize];
        for z in 0..self.size[2] {
            for y in 0..self.size[1] {
                for x in 0..self.size[0] {
                    let cell = [self.min[0] + x, self.min[1] + y, self.min[2] + z];
                    let to = grown.index(cell).unwrap();
                    grown.cells[to] = self.cells[self.index(cell).unwrap()];
                }
            }
        }
        *self = grown;
    }

    fn apply(&mut self, ch: &Change) {
        if ch.material != 0 {
            self.reach(ch.cell);
        }
        if let Some(i) = self.index(ch.cell) {
            self.cells[i] = ch.material;
        }
    }
}

impl VoxelVolume for Grid {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        (self.min, [0, 1, 2].map(|a| self.min[a] + self.size[a]))
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        self.index(cell).map_or(0, |i| self.cells[i])
    }
}

/// The volume's functions in WGSL. Bindings: min and size; one material per cell (as `u32`).
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read> $self.box: array<i32, 6>;
@group(0) @binding($bind.1) var<storage, read> $self.cells: array<u32>;
fn $self.bounds_min() -> vec3<i32> {
    return vec3<i32>($self.box[0], $self.box[1], $self.box[2]);
}
fn $self.bounds_max() -> vec3<i32> {
    return $self.bounds_min() + vec3<i32>($self.box[3], $self.box[4], $self.box[5]);
}
fn $self.material(cell: vec3<i32>) -> u32 {
    let size = vec3<i32>($self.box[3], $self.box[4], $self.box[5]);
    let l = cell - $self.bounds_min();
    if (any(l < vec3<i32>(0)) || any(l >= size)) { return 0u; }
    return $self.cells[(l.z * size.y + l.y) * size.x + l.x];
}
";

/// The grid and a count of the updates that changed it.
struct Node(Arc<Grid>, u64);

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        match f {
            0 => {
                let changes: &world_changes::Value = io.input(0);
                if !changes.is_empty() {
                    self.1 += 1;
                    let grid = Arc::make_mut(&mut self.0);
                    // Grow once to hold the whole batch, not once per new extreme.
                    let solid = changes.iter().filter(|c| c.material != 0).map(|c| c.cell);
                    let lo = solid.clone().reduce(|a, b| [0, 1, 2].map(|i| a[i].min(b[i])));
                    let hi = solid.reduce(|a, b| [0, 1, 2].map(|i| a[i].max(b[i])));
                    if let (Some(lo), Some(hi)) = (lo, hi) {
                        grid.reach(lo);
                        grid.reach(hi);
                    }
                    for ch in changes.iter() {
                        grid.apply(ch);
                    }
                }
            }
            _ => io.put::<voxel_volume::Value>(0, self.0.clone()),
        }
    }
    fn gpu_version(&self) -> u64 {
        self.1
    }
    fn gpu_words(&self) -> Vec<Vec<u32>> {
        let g = &self.0;
        let header = g.min.iter().chain(&g.size).map(|&v| v as u32).collect();
        vec![header, g.cells.iter().map(|&m| m as u32).collect()]
    }
}

pub fn component() -> Component {
    Component {
        doc: "A dense box of cells, grown to hold every non-empty change.",
        inputs: vec![world_changes::port("changes")],
        outputs: vec![voxel_volume::port("volume")],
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
                apis: vec!["scalar", "wgsl"],
            },
        ],
        new: |_| Box::new(Node(Arc::default(), 0)),
        wgsl: Some(WGSL),
    }
}
