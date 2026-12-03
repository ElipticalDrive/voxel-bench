//! A storage: per (x, z) column of the bounds, the sorted list of its solid spans (a span is a
//! bottom y and the y above its top, both from the bounds' lowest y: every cell between is
//! non-empty), with the materials of the span's cells held beside it, one per cell, from the
//! span's first. A lookup finds its column, binary-searches the spans for the last starting at
//! or below its y and reads the material if y is below its end.
use std::{collections::HashMap, sync::Arc};

use crate::edges::{
    voxel_volume::{self, VoxelVolume},
    world_changes,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

#[derive(Clone, Default)]
pub struct Spans {
    /// Every non-empty cell (what the spans are made from).
    cells: HashMap<[i32; 3], u16>,
    /// The bounds of the cells: lowest cell and cells a side (none: zero).
    min: [i32; 3],
    size: [i32; 3],
    /// Per column (x fastest, then z): its first span and how many it has.
    columns: Vec<[u32; 2]>,
    /// Every column's spans, each: bottom y, the y above its top, the place of its first
    /// material in `mats`.
    spans: Vec<[u32; 3]>,
    /// The materials of the spans' cells, span after span.
    mats: Vec<u32>,
}

impl Spans {
    /// The spans made afresh from the cells.
    fn rebuild(&mut self) {
        let mut cells: Vec<_> = self.cells.iter().map(|(&c, &m)| (c, m)).collect();
        let lo = cells.iter().map(|c| c.0).reduce(|a, b| [0, 1, 2].map(|i| a[i].min(b[i])));
        let hi = cells.iter().map(|c| c.0).reduce(|a, b| [0, 1, 2].map(|i| a[i].max(b[i])));
        let (Some(lo), Some(hi)) = (lo, hi) else {
            (self.min, self.size) = ([0; 3], [0; 3]);
            (self.columns, self.spans, self.mats) = (vec![], vec![], vec![]);
            return;
        };
        self.min = lo;
        self.size = [0, 1, 2].map(|i| hi[i] - lo[i] + 1);
        let column = |c: [i32; 3]| ((c[2] - lo[2]) * self.size[0] + (c[0] - lo[0])) as usize;
        cells.sort_unstable_by_key(|&(c, _)| (column(c), c[1]));
        let mut columns = vec![[0, 0]; (self.size[0] * self.size[2]) as usize];
        let (mut spans, mut mats): (Vec<[u32; 3]>, Vec<u32>) = (vec![], vec![]);
        let mut i = 0;
        for (col, entry) in columns.iter_mut().enumerate() {
            let first = spans.len();
            while i < cells.len() && column(cells[i].0) == col {
                let y = cells[i].0[1];
                // The column's last span grows if this cell sits on its top.
                if spans.len() > first && spans.last().is_some_and(|s| s[1] as i32 == y - lo[1]) {
                    spans.last_mut().unwrap()[1] += 1;
                } else {
                    spans.push([(y - lo[1]) as u32, (y - lo[1]) as u32 + 1, mats.len() as u32]);
                }
                mats.push(cells[i].1 as u32);
                i += 1;
            }
            *entry = [first as u32, (spans.len() - first) as u32];
        }
        (self.columns, self.spans, self.mats) = (columns, spans, mats);
    }
}

impl VoxelVolume for Spans {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        (self.min, [0, 1, 2].map(|a| self.min[a] + self.size[a]))
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        let r = [0, 1, 2].map(|a| cell[a].wrapping_sub(self.min[a]));
        if (0..3).any(|a| r[a] < 0 || r[a] >= self.size[a]) {
            return 0;
        }
        let [first, count] = self.columns[(r[2] * self.size[0] + r[0]) as usize];
        let spans = &self.spans[first as usize..(first + count) as usize];
        let y = r[1];
        let below = spans.partition_point(|s| (s[0] as i32) <= y);
        if below == 0 {
            return 0;
        }
        let s = spans[below - 1];
        if y < s[1] as i32 { self.mats[(s[2] as i32 + y - s[0] as i32) as usize] as u16 } else { 0 }
    }
}

/// The volume's functions in WGSL from the words [`Node::words`] gives. Bindings: min and
/// size; per column its first span and span count; per span its bottom, end and first material
/// place; the materials.
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.box: array<i32, 6>;
@group(0) @binding($bind.1) var<storage, read_write> $self.columns: array<u32>;
@group(0) @binding($bind.2) var<storage, read_write> $self.spans: array<u32>;
@group(0) @binding($bind.3) var<storage, read_write> $self.mats: array<u32>;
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
    // The number of spans starting at or below cell.y, found by bisection.
    var a = 0u;
    var b = $self.columns[2u * c + 1u];
    while (a < b) {
        let m = (a + b) / 2u;
        if (i32($self.spans[3u * (first + m)]) <= r.y) { a = m + 1u; } else { b = m; }
    }
    if (a == 0u) { return 0u; }
    let s = 3u * (first + a - 1u);
    if (r.y >= i32($self.spans[s + 1u])) { return 0u; }
    return $self.mats[u32(i32($self.spans[s + 2u]) + r.y - i32($self.spans[s]))];
}
";
/// The spans and a count of the updates that changed them.
pub struct Node(Arc<Spans>, u64);

/// Its volume, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn volume(node: &Node) -> Arc<Spans> {
    node.0.clone()
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        match f {
            0 => {
                let changes: &world_changes::Value = io.input(0);
                if !changes.is_empty() {
                    let s = Arc::make_mut(&mut self.0);
                    for ch in changes.iter() {
                        if ch.material == 0 {
                            s.cells.remove(&ch.cell);
                        } else {
                            s.cells.insert(ch.cell, ch.material);
                        }
                    }
                    s.rebuild();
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
        let s = &self.0;
let head = [s.min, s.size].concat().into_iter().map(|v| v as u32).collect();
        vec![head, s.columns.concat(), s.spans.concat(), s.mats.clone()]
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
            "Per column, sorted solid spans with the cells' materials beside them, found by bisection.",
            mr_core::node_maker(|_| Box::new(Node(Arc::default(), 0))),
        )
    }
}
