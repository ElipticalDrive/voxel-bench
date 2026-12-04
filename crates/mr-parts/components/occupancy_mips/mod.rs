//! A storage: one material per cell in a dense box holding every non-empty cell, and above it a
//! pyramid of occupancy bits: level l has one bit per aligned cube of 2^l cells a side the box
//! touches (set if the cube holds a non-empty cell), packed 32 to a word, up to the level of at
//! most 2 cubes a side (a box across zero is never one cube). It offers its type's `empty` from the pyramid: from the top level
//! down, the cubes the box meets are all clear at some level, or the box is too wide to ask
//! (more than 64 cubes) and the answer is "cannot say".
use std::{collections::HashMap, sync::Arc};

use crate::edges::{
    voxel_volume::{self, VoxelVolume},
    world_changes,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

/// The most cubes a box is asked of at one level.
const MOST: i32 = 64;

/// One level of the pyramid: the lowest cube (a cell's coordinates shifted right by the
/// level) and cubes a side, and the first word of its bits in `bits`.
#[derive(Clone, Copy)]
struct Level {
    lo: [i32; 3],
    size: [i32; 3],
    word: u32,
}

#[derive(Clone, Default)]
pub struct Mips {
    /// Every non-empty cell (what the grid and the pyramid are made from).
    cells: HashMap<[i32; 3], u16>,
    /// The bounds of the cells: lowest cell and cells a side (none: zero).
    min: [i32; 3],
    size: [i32; 3],
    /// One material per cell of the bounds, row by row.
    grid: Vec<u32>,
    /// Levels 1.., and their bits.
    levels: Vec<Level>,
    bits: Vec<u32>,
    /// Words of the grid and the bits written by changes kept without making all afresh.
    touched: u64,
    /// Times all were made afresh.
    made: u64,
}

impl Mips {
    /// The changes applied where every non-empty one is inside the bounds (else all made
    /// afresh): each its cell's word, and a cube's bit at each level up to where it stays as it
    /// was (set; cleared where its eight cells or cubes below are all clear).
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
        for ch in changes.iter().filter(|ch| inside(ch.cell)) {
            let c = ch.cell;
            let r = [0, 1, 2].map(|a| c[a] - self.min[a]);
            self.grid[((r[2] * self.size[1] + r[1]) * self.size[0] + r[0]) as usize] = ch.material as u32;
            self.touched += 1;
            for l in 0..self.levels.len() {
                let level = self.levels[l];
                let q = [0, 1, 2].map(|i| (c[i] >> (l + 1)) - level.lo[i]);
                // Set where any of the eight cells (or cubes) below is.
                let set = ch.material != 0
                    || (0..8).any(|k| {
                        let d = [k & 1, (k >> 1) & 1, k >> 2];
                        let below = [0, 1, 2].map(|i| ((c[i] >> (l + 1)) << 1) + d[i]);
                        if l == 0 {
                            self.material(below) != 0
                        } else {
                            let under = self.levels[l - 1];
                            let p = [0, 1, 2].map(|i| below[i] - under.lo[i]);
                            (0..3).all(|i| p[i] >= 0 && p[i] < under.size[i]) && self.bit(&under, p)
                        }
                    });
                if self.bit(&level, q) == set {
                    break;
                }
                let idx = ((q[2] * level.size[1] + q[1]) * level.size[0] + q[0]) as u32;
                self.bits[(level.word + idx / 32) as usize] ^= 1 << (idx % 32);
                self.touched += 1;
            }
        }
    }

    /// The grid and the pyramid made afresh from the cells.
    fn rebuild(&mut self) {
        self.made += 1;
        let lo = self.cells.keys().copied().reduce(|a, b| [0, 1, 2].map(|i| a[i].min(b[i])));
        let hi = self.cells.keys().copied().reduce(|a, b| [0, 1, 2].map(|i| a[i].max(b[i])));
        let (Some(lo), Some(hi)) = (lo, hi) else {
            (self.min, self.size, self.grid, self.levels, self.bits) = ([0; 3], [0; 3], vec![], vec![], vec![]);
            return;
        };
        self.min = lo;
        self.size = [0, 1, 2].map(|i| hi[i] - lo[i] + 1);
        self.grid = vec![0; (self.size[0] * self.size[1] * self.size[2]) as usize];
        self.levels.clear();
        let mut words = 0;
        for l in 1.. {
            let (clo, chi) = (lo.map(|v| v >> l), hi.map(|v| v >> l));
            let size = [0, 1, 2].map(|i| chi[i] - clo[i] + 1);
            self.levels.push(Level { lo: clo, size, word: words });
            words += ((size[0] * size[1] * size[2]) as u32).div_ceil(32);
            if size.iter().all(|&n| n <= 2) {
                break;
            }
        }
        self.bits = vec![0; words as usize];
        for (&c, &m) in &self.cells {
            let r = [0, 1, 2].map(|i| (c[i] - lo[i]) as usize);
            self.grid[(r[2] * self.size[1] as usize + r[1]) * self.size[0] as usize + r[0]] = m as u32;
            for (l, level) in self.levels.iter().enumerate() {
                let q = [0, 1, 2].map(|i| (c[i] >> (l + 1)) - level.lo[i]);
                let idx = ((q[2] * level.size[1] + q[1]) * level.size[0] + q[0]) as u32;
                self.bits[(level.word + idx / 32) as usize] |= 1 << (idx % 32);
            }
        }
    }

    fn bit(&self, level: &Level, q: [i32; 3]) -> bool {
        let idx = ((q[2] * level.size[1] + q[1]) * level.size[0] + q[0]) as u32;
        self.bits[(level.word + idx / 32) as usize] >> (idx % 32) & 1 == 1
    }
}

impl VoxelVolume for Mips {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        (self.min, [0, 1, 2].map(|a| self.min[a] + self.size[a]))
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        let r = [0, 1, 2].map(|a| cell[a].wrapping_sub(self.min[a]));
        if (0..3).any(|a| r[a] < 0 || r[a] >= self.size[a]) {
            return 0;
        }
        self.grid[((r[2] * self.size[1] + r[1]) * self.size[0] + r[0]) as usize] as u16
    }
    /// The cubes the box meets are all clear at some level.
    fn empty(&self, lo: [i32; 3], hi: [i32; 3]) -> bool {
        let (blo, bhi) = self.bounds();
        let (a, b) = ([0, 1, 2].map(|i| lo[i].max(blo[i])), [0, 1, 2].map(|i| hi[i].min(bhi[i])));
        if (0..3).any(|i| b[i] <= a[i]) {
            return true;
        }
        for (l, level) in self.levels.iter().enumerate().rev() {
            let p = [0, 1, 2].map(|i| (a[i] >> (l + 1)) - level.lo[i]);
            let q = [0, 1, 2].map(|i| ((b[i] - 1) >> (l + 1)) - level.lo[i]);
            if (0..3).map(|i| (q[i] - p[i] + 1) as i64).product::<i64>() > MOST as i64 {
                return false;
            }
            if (p[2]..=q[2]).all(|z| (p[1]..=q[1]).all(|y| (p[0]..=q[0]).all(|x| !self.bit(level, [x, y, z])))) {
                return true;
            }
        }
        false
    }
}

/// The volume's functions in WGSL from the words [`Node::words`] gives. Bindings: the header
/// (min, size, the number of levels, a spare word, then per level its lowest cube, cubes a
/// side, first word of bits and a spare word); one material per cell; the bits.
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.head: array<i32>;
@group(0) @binding($bind.1) var<storage, read_write> $self.grid: array<u32>;
@group(0) @binding($bind.2) var<storage, read_write> $self.bits: array<u32>;
fn $self.volume.bounds_min() -> vec3<i32> {
    return vec3<i32>($self.head[0], $self.head[1], $self.head[2]);
}
fn $self.volume.bounds_max() -> vec3<i32> {
    return $self.volume.bounds_min() + vec3<i32>($self.head[3], $self.head[4], $self.head[5]);
}
fn $self.volume.material(cell: vec3<i32>) -> u32 {
    let r = cell - $self.volume.bounds_min();
    let n = vec3<i32>($self.head[3], $self.head[4], $self.head[5]);
    if (any(r < vec3<i32>(0)) || any(r >= n)) { return 0u; }
    return $self.grid[u32((r.z * n.y + r.y) * n.x + r.x)];
}
fn $self.bit(word: u32, n: vec3<i32>, q: vec3<i32>) -> bool {
    let idx = u32((q.z * n.y + q.y) * n.x + q.x);
    return (($self.bits[word + idx / 32u] >> (idx % 32u)) & 1u) == 1u;
}
fn $self.volume.empty(lo: vec3<i32>, hi: vec3<i32>) -> bool {
    let a = max(lo, $self.volume.bounds_min());
    let b = min(hi, $self.volume.bounds_max());
    if (any(b <= a)) { return true; }
    for (var l = u32($self.head[6]); l >= 1u; l--) {
        let base = 8u + 8u * (l - 1u);
        let word = u32($self.head[base + 6u]);
        let clo = vec3<i32>($self.head[base], $self.head[base + 1u], $self.head[base + 2u]);
        let n = vec3<i32>($self.head[base + 3u], $self.head[base + 4u], $self.head[base + 5u]);
        let p = (a >> vec3<u32>(l)) - clo;
        let q = ((b - vec3<i32>(1)) >> vec3<u32>(l)) - clo;
        let c = q - p + vec3<i32>(1);
        if (c.x * c.y * c.z > 64) { return false; }
        var clear = true;
        for (var z = p.z; z <= q.z; z++) {
            for (var y = p.y; y <= q.y; y++) {
                for (var x = p.x; x <= q.x; x++) {
                    if ($self.bit(word, n, vec3<i32>(x, y, z))) { clear = false; }
                }
            }
        }
        if (clear) { return true; }
    }
    return false;
}
";

/// The grid and pyramid and a count of the updates that changed them.
pub struct Node(Arc<Mips>, u64);

/// Its volume, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn volume(node: &Node) -> Arc<Mips> {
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
        let m = &self.0;
        let mut head: Vec<u32> = [m.min, m.size].concat().into_iter().map(|v| v as u32).collect();
        head.extend([m.levels.len() as u32, 0]);
        for l in &m.levels {
            head.extend([l.lo, l.size].concat().into_iter().map(|v| v as u32));
            head.extend([l.word, 0]);
        }
        vec![head, m.grid.clone(), m.bits.clone()]
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![world_changes::port("changes").asynchronous()],
        outputs: vec![voxel_volume::port("volume").offers("empty")],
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
            "A dense grid of materials under a pyramid of occupancy bits that answers `empty`.",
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

    /// After random batches of changes inside a box set by the first, the grid and pyramid
    /// kept by the changes are word for word those made afresh over the same box (the box's
    /// corners kept solid), and a change writes at most its cell's word and one bit per level.
    #[test]
    fn kept_by_the_changes_as_made_afresh() {
        let mut s = 23u64;
        for round in 0..40 {
            let mut r = |m: i32| (next(&mut s) % m as u32) as i32;
            let n = [3 + r(14), 3 + r(14), 3 + r(14)];
            let corners = [[-1; 3], n.map(|v| v - 2)];
            let mut kept = Mips::default();
            kept.update(&corners.map(|cell| Change { cell, material: 1 }));
            let made = kept.made;
            for _ in 0..30 {
                let mut batch = HashMap::new();
                for _ in 0..r(30) {
                    let c = [r(n[0]) - 1, r(n[1]) - 1, r(n[2]) - 1];
                    if !corners.contains(&c) {
                        batch.insert(c, if r(2) == 0 { 0 } else { 1 + r(3) as u16 });
                    }
                }
                let changes: Vec<_> = batch.iter().map(|(&cell, &material)| Change { cell, material }).collect();
                let before = kept.touched;
                kept.update(&changes);
                assert!(kept.touched - before <= changes.len() as u64 * (1 + kept.levels.len() as u64), "round {round}");
                let mut fresh = Mips { cells: kept.cells.clone(), ..Mips::default() };
                fresh.rebuild();
                assert_eq!((kept.min, kept.size), (fresh.min, fresh.size), "round {round}");
                assert_eq!(kept.grid, fresh.grid, "round {round}");
                assert_eq!(kept.bits, fresh.bits, "round {round}");
            }
            assert_eq!(kept.made, made, "round {round}");
        }
    }
}
