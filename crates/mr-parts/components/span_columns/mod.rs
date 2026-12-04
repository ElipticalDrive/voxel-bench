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
    /// The materials of the spans' cells, span after span. A column whose spans changed has
    /// them and their materials written again in place if they fit, else at the end; what no
    /// column names any more is left until it is half of all, then all is made afresh.
    mats: Vec<u32>,
    /// Spans and materials no column names.
    unused: [usize; 2],
    /// Words of spans, materials and column entries written by changes kept without making
    /// all afresh.
    touched: u64,
    /// Times all were made afresh.
    made: u64,
}

impl Spans {
    /// The changes applied where every non-empty one is inside the bounds (else, or where the
    /// unused grew to half of all, all made afresh): a cell staying non-empty has its material
    /// written, a column whose cells became empty or non-empty is written again alone.
    fn update(&mut self, changes: &[world_changes::Change]) {
        let inside = |c: [i32; 3]| (0..3).all(|a| c[a] >= self.min[a] && c[a] < self.min[a] + self.size[a]);
        let grows = self.size[0] == 0 || changes.iter().any(|ch| ch.material != 0 && !inside(ch.cell));
        let mut columns = std::collections::BTreeSet::new();
        for ch in changes {
            let old = if ch.material == 0 { self.cells.remove(&ch.cell) } else { self.cells.insert(ch.cell, ch.material) };
            if grows || !inside(ch.cell) {
                continue;
            }
            let col = ((ch.cell[2] - self.min[2]) * self.size[0] + (ch.cell[0] - self.min[0])) as usize;
            match (old, ch.material) {
                (Some(_), 1..) => {
                    let [first, count] = self.columns[col];
                    let y = (ch.cell[1] - self.min[1]) as u32;
                    let spans = &self.spans[first as usize..(first + count) as usize];
                    let s = spans[spans.partition_point(|s| s[0] <= y) - 1];
                    self.mats[(s[2] + y - s[0]) as usize] = ch.material as u32;
                    self.touched += 1;
                }
                (None, 0) => {}
                _ => _ = columns.insert((col, ch.cell[0], ch.cell[2])),
            }
        }
        if grows {
            return self.rebuild();
        }
        for (col, x, z) in columns {
            let (mut spans, mats) = self.column(x, z);
            let [first, count] = self.columns[col];
            let (first, count) = (first as usize, count as usize);
            let had = if count == 0 { 0 } else { (self.spans[first + count - 1][2] - self.spans[first][2]) as usize + self.spans[first + count - 1][1] as usize - self.spans[first + count - 1][0] as usize };
            let mat_first = if mats.len() <= had && count > 0 { self.spans[first][2] as usize } else { self.mats.len() };
            spans.iter_mut().for_each(|s| s[2] += mat_first as u32);
            // Unused: what an old place holds beyond the new, or all of it.
            if mat_first == self.mats.len() {
                self.mats.extend_from_slice(&mats);
                self.unused[1] += had;
            } else {
                self.mats[mat_first..mat_first + mats.len()].copy_from_slice(&mats);
                self.unused[1] += had - mats.len();
            }
            let first = if spans.len() <= count {
                self.spans[first..first + spans.len()].copy_from_slice(&spans);
                self.unused[0] += count - spans.len();
                first
            } else {
                self.spans.extend_from_slice(&spans);
                self.unused[0] += count;
                self.spans.len() - spans.len()
            };
            self.columns[col] = [first as u32, spans.len() as u32];
            self.touched += (3 * spans.len() + mats.len() + 2) as u64;
        }
        if 2 * self.unused[0] > self.spans.len() || 2 * self.unused[1] > self.mats.len() {
            self.rebuild();
        }
    }

    /// The spans of column (x, z) from the cells, as [`Spans::rebuild`] makes them, their
    /// materials' places counted from the column's first.
    fn column(&self, x: i32, z: i32) -> (Vec<[u32; 3]>, Vec<u32>) {
        let (mut spans, mut mats): (Vec<[u32; 3]>, Vec<u32>) = (vec![], vec![]);
        for y in 0..self.size[1] {
            let Some(&m) = self.cells.get(&[x, self.min[1] + y, z]) else { continue };
            if spans.last().is_some_and(|s| s[1] as i32 == y) {
                spans.last_mut().unwrap()[1] += 1;
            } else {
                spans.push([y as u32, y as u32 + 1, mats.len() as u32]);
            }
            mats.push(m as u32);
        }
        (spans, mats)
    }

    /// The spans made afresh from the cells.
    fn rebuild(&mut self) {
        (self.unused, self.made) = ([0, 0], self.made + 1);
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
                    Arc::make_mut(&mut self.0).update(changes);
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

#[cfg(test)]
mod tests {
    use super::*;
    use world_changes::Change;

    fn next(s: &mut u64) -> u32 {
        *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (*s >> 33) as u32
    }

    /// After random batches of changes inside a box set by the first, the spans kept by the
    /// changes answer every lookup as spans made afresh; a batch writes one word per cell
    /// staying non-empty and at most one column's spans, materials and entry per column whose
    /// cells became empty or non-empty, and all is made afresh in few batches.
    #[test]
    fn kept_by_the_changes_as_made_afresh() {
        let mut s = 17u64;
        for round in 0..40 {
            let mut r = |m: i32| (next(&mut s) % m as u32) as i32;
            let n = [2 + r(8), 2 + r(8), 2 + r(8)];
            let mut kept = Spans::default();
            kept.update(&[Change { cell: [0; 3], material: 1 }, Change { cell: n.map(|v| v - 1), material: 2 }]);
            let made = kept.made;
            for _ in 0..30 {
                let mut batch = HashMap::new();
                for _ in 0..r(20) {
                    batch.insert([r(n[0]), r(n[1]), r(n[2])], if r(3) == 0 { 0 } else { 1 + r(3) as u16 });
                }
                let changes: Vec<_> = batch.iter().map(|(&cell, &material)| Change { cell, material }).collect();
                let columns: std::collections::HashSet<_> = batch.keys().map(|c| (c[0], c[2])).collect();
                let before = kept.touched;
                kept.update(&changes);
                let most = batch.len() as u64 + columns.len() as u64 * (4 * n[1] as u64 + 2);
                assert!(kept.touched - before <= most, "round {round}");
                let mut fresh = Spans { cells: kept.cells.clone(), ..Spans::default() };
                fresh.rebuild();
                for z in -1..=n[2] {
                    for y in -1..=n[1] {
                        for x in -1..=n[0] {
                            assert_eq!(kept.material([x, y, z]), fresh.material([x, y, z]), "round {round}");
                        }
                    }
                }
            }
            assert!(kept.made - made <= 10, "round {round}: made afresh {} times", kept.made - made);
        }
    }
}
