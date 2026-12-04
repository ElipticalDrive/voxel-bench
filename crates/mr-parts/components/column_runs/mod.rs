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
    /// Every column's runs, each: the y it starts at and its material. A column whose runs
    /// changed has them written again in place if they fit, else at the end; what no column
    /// names any more is left until it is half of all, then the runs are made afresh.
    runs: Vec<[u32; 2]>,
    /// Runs no column names.
    unused: usize,
    /// Runs and column entries written by changes kept without making all afresh.
    touched: u64,
    /// Times all were made afresh.
    made: u64,
}

impl Runs {
    /// The changes applied: the columns they touch written again alone where every non-empty
    /// change is inside the bounds, else (or where unused runs grew to half of all) all made
    /// afresh.
    fn update(&mut self, changes: &[world_changes::Change]) {
        for ch in changes {
            if ch.material == 0 {
                self.cells.remove(&ch.cell);
            } else {
                self.cells.insert(ch.cell, ch.material);
            }
        }
        let inside = |c: [i32; 3]| (0..3).all(|a| c[a] >= self.min[a] && c[a] < self.min[a] + self.size[a]);
        if self.size[0] == 0 || changes.iter().any(|ch| ch.material != 0 && !inside(ch.cell)) {
            return self.rebuild();
        }
        let mut done = std::collections::HashSet::new();
        for ch in changes.iter().filter(|ch| inside(ch.cell)) {
            let col = ((ch.cell[2] - self.min[2]) * self.size[0] + (ch.cell[0] - self.min[0])) as usize;
            if !done.insert(col) {
                continue;
            }
            let runs = self.column(ch.cell[0], ch.cell[2]);
            let [first, count] = self.columns[col];
            // Unused: what the old place holds beyond the new runs, or all of it.
            let first = if runs.len() <= count as usize {
                self.runs[first as usize..first as usize + runs.len()].copy_from_slice(&runs);
                self.unused += count as usize - runs.len();
                first as usize
            } else {
                self.runs.extend_from_slice(&runs);
                self.unused += count as usize;
                self.runs.len() - runs.len()
            };
            self.columns[col] = [first as u32, runs.len() as u32];
            self.touched += runs.len() as u64 + 1;
        }
        if 2 * self.unused > self.runs.len() {
            self.rebuild();
        }
    }

    /// The runs of column (x, z) from the cells, as [`Runs::rebuild`] makes them.
    fn column(&self, x: i32, z: i32) -> Vec<[u32; 2]> {
        let mut runs = vec![];
        let mut open: Option<(i32, u16)> = None;
        for y in self.min[1]..self.min[1] + self.size[1] {
            let Some(&m) = self.cells.get(&[x, y, z]) else { continue };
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
        }
        if let Some((end, _)) = open {
            runs.push([end as u32, 0]);
        }
        runs
    }

    /// The runs made afresh from the cells.
    fn rebuild(&mut self) {
        self.unused = 0;
        self.made += 1;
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

#[cfg(test)]
mod tests {
    use super::*;
    use world_changes::Change;

    fn next(s: &mut u64) -> u32 {
        *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (*s >> 33) as u32
    }

    /// After random batches of changes inside a box set by the first, the runs kept by the
    /// changes answer every lookup as runs made afresh; a batch writes at most one column's
    /// runs and entry per column it touches, and all is made afresh in few batches.
    #[test]
    fn kept_by_the_changes_as_made_afresh() {
        let mut s = 13u64;
        for round in 0..40 {
            let mut r = |m: i32| (next(&mut s) % m as u32) as i32;
            let n = [2 + r(8), 2 + r(8), 2 + r(8)];
            let mut kept = Runs::default();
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
                assert!(kept.touched - before <= columns.len() as u64 * (n[1] as u64 + 2), "round {round}");
                let mut fresh = Runs { cells: kept.cells.clone(), ..Runs::default() };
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
