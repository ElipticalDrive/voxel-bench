//! A storage: per (x, z) column of the bounds, a sorted list of runs, each from a y to the next
//! run's y with one material (0: a gap; a column's last run is a gap that ends it). A lookup
//! finds its column and binary-searches the runs for the last starting at or below its y.
use std::{collections::HashMap, sync::Arc};

use crate::edges::{
    voxel_volume::{self, VoxelVolume},
    world_changes,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

#[derive(Clone, Default)]
pub struct Runs {
    /// Every non-empty cell (what the runs are made from).
    cells: HashMap<[i32; 3], u16>,
    /// The bounds of the cells: lowest cell and cells a side (none: zero).
    min: [i32; 3],
    size: [i32; 3],
    /// Per column (x fastest, then z): its first run and how many it has.
    columns: Vec<[u32; 2]>,
    /// Every column's runs, each: the y it starts at and its material.
    runs: Vec<[u32; 2]>,
}

impl Runs {
    /// The runs made afresh from the cells.
    fn rebuild(&mut self) {
        let mut cells: Vec<_> = self.cells.iter().map(|(&c, &m)| (c, m)).collect();
        let lo = cells.iter().map(|c| c.0).reduce(|a, b| [0, 1, 2].map(|i| a[i].min(b[i])));
        let hi = cells.iter().map(|c| c.0).reduce(|a, b| [0, 1, 2].map(|i| a[i].max(b[i])));
        let (Some(lo), Some(hi)) = (lo, hi) else {
            (self.min, self.size, self.columns, self.runs) = ([0; 3], [0; 3], vec![], vec![]);
            return;
        };
        self.min = lo;
        self.size = [0, 1, 2].map(|i| hi[i] - lo[i] + 1);
        let column = |c: [i32; 3]| ((c[2] - lo[2]) * self.size[0] + (c[0] - lo[0])) as usize;
        cells.sort_unstable_by_key(|&(c, _)| (column(c), c[1]));
        let mut columns = vec![[0, 0]; (self.size[0] * self.size[2]) as usize];
        let mut runs: Vec<[u32; 2]> = vec![];
        let mut i = 0;
        for (col, entry) in columns.iter_mut().enumerate() {
            let first = runs.len();
            // The open run's end (one past its last y) and material.
            let mut open: Option<(i32, u16)> = None;
            while i < cells.len() && column(cells[i].0) == col {
                let ([_, y, _], m) = cells[i];
                match open {
                    Some((end, om)) if end == y && om == m => open = Some((end + 1, m)),
                    _ => {
                        if let Some((end, _)) = open.filter(|&(end, _)| end != y) {
                            runs.push([end as u32, 0]);
                        }
                        runs.push([y as u32, m as u32]);
                        open = Some((y + 1, m));
                    }
                }
                i += 1;
            }
            if let Some((end, _)) = open {
                runs.push([end as u32, 0]);
            }
            *entry = [first as u32, (runs.len() - first) as u32];
        }
        (self.columns, self.runs) = (columns, runs);
    }
}

impl VoxelVolume for Runs {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        (self.min, [0, 1, 2].map(|a| self.min[a] + self.size[a]))
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        let r = [0, 1, 2].map(|a| cell[a].wrapping_sub(self.min[a]));
        if (0..3).any(|a| r[a] < 0 || r[a] >= self.size[a]) {
            return 0;
        }
        let [first, count] = self.columns[(r[2] * self.size[0] + r[0]) as usize];
        let runs = &self.runs[first as usize..(first + count) as usize];
        let below = runs.partition_point(|run| (run[0] as i32) <= cell[1]);
        if below == 0 { 0 } else { runs[below - 1][1] as u16 }
    }
}

/// The volume's functions in WGSL from the words [`Node::words`] gives. Bindings: min and
/// size; per column its first run and run count; per run its y and material.
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.box: array<i32, 6>;
@group(0) @binding($bind.1) var<storage, read_write> $self.columns: array<u32>;
@group(0) @binding($bind.2) var<storage, read_write> $self.runs: array<u32>;
fn $self.volume.bounds_min() -> vec3<i32> {
    return vec3<i32>($self.box[0], $self.box[1], $self.box[2]);
}
fn $self.volume.bounds_max() -> vec3<i32> {
    return $self.volume.bounds_min() + vec3<i32>($self.box[3], $self.box[4], $self.box[5]);
}
fn $self.volume.material(cell: vec3<i32>) -> u32 {
    let r = cell - $self.volume.bounds_min();
    let n = vec3<i32>($self.box[3], $self.box[4], $self.box[5]);
    if (any(r < vec3<i32>(0)) || any(r >= n)) { return 0u; }
    let c = u32(r.z * n.x + r.x);
    let first = $self.columns[2u * c];
    // The number of runs starting at or below cell.y, found by bisection.
    var a = 0u;
    var b = $self.columns[2u * c + 1u];
    while (a < b) {
        let m = (a + b) / 2u;
        if (i32($self.runs[2u * (first + m)]) <= cell.y) { a = m + 1u; } else { b = m; }
    }
    if (a == 0u) { return 0u; }
    return $self.runs[2u * (first + a - 1u) + 1u];
}
";

/// The runs and a count of the updates that changed them.
pub struct Node(Arc<Runs>, u64);

/// Its volume, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn volume(node: &Node) -> Arc<Runs> {
    node.0.clone()
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        match f {
            0 => {
                let changes: &world_changes::Value = io.input(0);
                if !changes.is_empty() {
                    let r = Arc::make_mut(&mut self.0);
                    for ch in changes.iter() {
                        if ch.material == 0 {
                            r.cells.remove(&ch.cell);
                        } else {
                            r.cells.insert(ch.cell, ch.material);
                        }
                    }
                    r.rebuild();
                    self.1 += 1;
                }
            }
            _ => voxel_volume::give(io, 0, volume(self)),
        }
    }
    fn words_version(&self) -> u64 {
        self.1
    }
    fn words(&self) -> Vec<Vec<u32>> {
        let r = &self.0;
        let head = [r.min, r.size].concat().into_iter().map(|v| v as u32).collect();
        vec![head, r.columns.concat(), r.runs.concat()]
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![world_changes::port("changes").asynchronous()],
        outputs: vec![voxel_volume::port("volume")],
        functions: vec![
            FnDecl {
                reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::State],
                writes: vec![Write::State],
                pure: true,
                apis: vec!["scalar"],
                ..FnDecl::new("update", Domain::Once)
            },
            FnDecl {
                reads: vec![Read::State],
                writes: vec![Write::Output { port: 0, how: Out::Callable }],
                pure: true,
                apis: vec!["scalar", "wgsl"],
                ..FnDecl::new("volume", Domain::Open)
            },
        ],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{volume}"))],
        meta: &[("is", "technique")],
        ..Component::new(
            "Per column, sorted runs of equal cells, found by bisection.",
            mr_core::node_maker(|_| Box::new(Node(Arc::default(), 0))),
        )
    }
}
