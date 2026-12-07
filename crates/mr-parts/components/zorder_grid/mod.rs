//! A storage: a dense grid in Morton (Z-order) layout (Morton 1966; used for cache-friendly
//! volumes, e.g. Pascucci and Frank 2001): every cell of the bounds is stored, ordered along the
//! Z curve so neighbours in space are near in memory. The index interleaves the bits of a cell's
//! offset from the lowest cell, round-robin over the axes. Holds full cells: not lossy, no
//! region; the memory is the padded box (2^(bits of x + y + z) words), so a sparse far-spread
//! world costs much. A batch whose non-empty changes are all inside the bounds writes each its
//! cell's word; else (or where no cell is left) all is made afresh.
use std::{collections::HashMap, sync::Arc};

use crate::edges::{
    voxel_volume::{
        self, VoxelVolume,
        kept::{self, Kept, Layout, Update},
    },
    world_changes,
};
use mr_core::Component;

/// Bits per axis of a box of `size` cells: the bit length of size - 1 (0 for one cell).
fn bits(size: i32) -> u32 {
    32 - (size.max(1) as u32 - 1).leading_zeros()
}

/// The Morton index of the offset `r`: bit k of axis a, while k < its bits, round-robin.
fn index(r: [i32; 3], b: [u32; 3]) -> usize {
    let mut out = 0usize;
    let mut at = 0;
    for k in 0..b[0].max(b[1]).max(b[2]) {
        for a in 0..3 {
            if k < b[a] {
                out |= (((r[a] >> k) & 1) as usize) << at;
                at += 1;
            }
        }
    }
    out
}

#[derive(Clone, Default)]
pub struct Grid {
    /// Every non-empty cell (what the array is made from).
    cells: HashMap<[i32; 3], u16>,
    /// The bounds of the cells: lowest cell and cells a side (none: zero).
    min: [i32; 3],
    size: [i32; 3],
    /// Bits per axis.
    bits: [u32; 3],
    /// A material per index, 0 empty.
    array: Vec<u32>,
    /// Words of the array written by changes kept without making all afresh.
    touched: u64,
    /// Times all were made afresh.
    made: u64,
}

impl Grid {
    /// The array made afresh from the cells.
    fn rebuild(&mut self) {
        self.made += 1;
        let lo = self.cells.keys().copied().reduce(|a, b| [0, 1, 2].map(|i| a[i].min(b[i])));
        let hi = self.cells.keys().copied().reduce(|a, b| [0, 1, 2].map(|i| a[i].max(b[i])));
        let (Some(lo), Some(hi)) = (lo, hi) else {
            (self.min, self.size, self.bits, self.array) = ([0; 3], [0; 3], [0; 3], vec![]);
            return;
        };
        self.min = lo;
        self.size = [0, 1, 2].map(|a| hi[a] - lo[a] + 1);
        self.bits = self.size.map(bits);
        self.array = vec![0; 1 << self.bits.iter().sum::<u32>()];
        for (c, &m) in &self.cells {
            self.array[index([0, 1, 2].map(|a| c[a] - lo[a]), self.bits)] = m as u32;
        }
    }
}

impl VoxelVolume for Grid {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        (self.min, [0, 1, 2].map(|a| self.min[a] + self.size[a]))
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        let Some(r) = voxel_volume::within(cell, self.min, self.size) else { return 0 };
        self.array[index(r, self.bits)] as u16
    }
}

/// The volume's functions in WGSL from the words [`Node::words`] gives. Bindings: min, size,
/// the bits per axis packed (x | y << 8 | z << 16); the array.
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.box: array<i32, 8>;
@group(0) @binding($bind.1) var<storage, read_write> $self.cells: array<u32>;
fn $self.index(r: vec3<u32>, b: vec3<u32>) -> u32 {
    var out = 0u;
    var at = 0u;
    let top = max(max(b.x, b.y), b.z);
    for (var k = 0u; k < top; k++) {
        for (var a = 0u; a < 3u; a++) {
            if (k < b[a]) {
                out = out | (((r[a] >> k) & 1u) << at);
                at = at + 1u;
            }
        }
    }
    return out;
}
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
    let p = u32($self.box[6]);
    let b = vec3<u32>(p & 255u, (p >> 8u) & 255u, (p >> 16u) & 255u);
    return $self.cells[$self.index(vec3<u32>(r), b)];
}
";

impl Layout for Grid {
    type By = world_changes::Value;
    fn apply(&mut self, cell: [i32; 3], material: u16) {
        world_changes::put(&mut self.cells, cell, material);
    }
    /// The changes written in place where every non-empty one is inside the bounds and a cell
    /// is left; else all made afresh.
    fn settle(&mut self, changes: &world_changes::Value) {
        let inside = |c: [i32; 3]| voxel_volume::within(c, self.min, self.size);
        if self.cells.is_empty() || changes.iter().any(|ch| ch.material != 0 && inside(ch.cell).is_none()) {
            return self.rebuild();
        }
        for ch in changes.iter() {
            if let Some(r) = inside(ch.cell) {
                self.array[index(r, self.bits)] = ch.material as u32;
                self.touched += 1;
            }
        }
    }
    fn words(&self) -> Vec<Vec<u32>> {
        let s = self;
        let mut head: Vec<u32> = [s.min, s.size].concat().into_iter().map(|v| v as u32).collect();
        head.extend([s.bits[0] | s.bits[1] << 8 | s.bits[2] << 16, 0]);
        vec![head, s.array.clone()]
    }
}

/// The array and a count of the updates that changed it.
pub type Node = Kept<Grid>;

/// Its volume, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn volume(node: &Node) -> Arc<Grid> {
    node.volume()
}

pub fn component() -> Component {
    kept::component::<Grid>(
        "A dense grid in Morton (Z-order) layout: every cell of the bounds, neighbours near.",
        world_changes::port("changes").asynchronous(),
        voxel_volume::port("volume"),
        Update::Once,
        vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{volume}"))],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use world_changes::Change;

    fn made(cells: &[([i32; 3], u16)]) -> Grid {
        let mut t = Grid::default();
        t.cells.extend(cells.iter().copied());
        t.rebuild();
        t
    }

    #[test]
    fn the_index_interleaves_the_bits() {
        let b = [3, 5, 1].map(bits);
        assert_eq!(b, [2, 3, 0]);
        assert_eq!(index([2, 3, 0], b), 14);
        assert_eq!(index([1, 4, 0], b), 17);
        assert_eq!(bits(1), 0);
        assert_eq!(index([0; 3], [0; 3]), 0);
        for size in [[1, 1, 1], [3, 5, 1], [7, 2, 9], [4, 4, 4], [1, 8, 3], [5, 5, 5]] {
            let b = size.map(bits);
            let len = 1usize << b.iter().sum::<u32>();
            let mut seen = std::collections::HashSet::new();
            for x in 0..size[0] {
                for y in 0..size[1] {
                    for z in 0..size[2] {
                        let i = index([x, y, z], b);
                        assert!(i < len && seen.insert(i));
                    }
                }
            }
        }
    }

    #[test]
    fn it_gives_the_materials_of_the_reference() {
        voxel_volume::agree::gives_the_materials_of_the_reference(made);
    }


    #[test]
    fn it_holds_no_cells_at_all() {
        let t = made(&[]);
        let (lo, hi) = t.bounds();
        assert!((0..3).any(|a| hi[a] <= lo[a]));
        assert_eq!(t.material([0; 3]), 0);
    }

    #[test]
    fn it_holds_one_cell() {
        let t = made(&[([-1, 0, 0], 3), ([0, 0, 0], 4)]);
        assert_eq!((t.material([-1, 0, 0]), t.material([0, 0, 0]), t.material([1, 0, 0])), (3, 4, 0));
        let t = made(&[([0; 3], 1)]);
        assert_eq!((t.material([0; 3]), t.material([1, 0, 0])), (1, 0));
    }

    /// `kept` kept by a batch of changes, as its node keeps it.
    fn update(kept: &mut Grid, changes: &[Change]) {
        let mut node = Node::default();
        *node.layout() = std::mem::take(kept);
        node.update(&Arc::new(changes.to_vec()));
        let volume = node.volume();
        drop(node);
        *kept = Arc::unwrap_or_clone(volume);
    }

    fn next(s: &mut u64) -> u32 {
        *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (*s >> 33) as u32
    }

    /// After random batches of changes inside a box set by the first, the array kept by the
    /// changes is word for word the one made afresh (the box's corners kept solid), each change
    /// writing one word; then the corners cleared too, it answers every cell as the one made
    /// afresh does, and with no cell left it holds none.
    #[test]
    fn kept_by_the_changes_as_made_afresh() {
        let mut s = 29u64;
        for round in 0..40 {
            let mut r = |m: i32| (next(&mut s) % m as u32) as i32;
            let n = [3 + r(14), 3 + r(14), 3 + r(14)];
            let corners = [[-1; 3], n.map(|v| v - 2)];
            let mut kept = Grid::default();
            update(&mut kept, &corners.map(|cell| Change { cell, material: 1 }));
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
                update(&mut kept, &changes);
                assert!(kept.touched - before <= changes.len() as u64, "round {round}");
                let fresh = made_of(&kept);
                assert_eq!(kept.words(), fresh.words(), "round {round}");
            }
            assert_eq!(kept.made, made, "round {round}");
            update(&mut kept, &corners.map(|cell| Change { cell, material: 0 }));
            let fresh = made_of(&kept);
            for x in -1..n[0] - 1 {
                for y in -1..n[1] - 1 {
                    for z in -1..n[2] - 1 {
                        assert_eq!(kept.material([x, y, z]), fresh.material([x, y, z]), "round {round}");
                    }
                }
            }
            let all: Vec<_> = kept.cells.keys().map(|&cell| Change { cell, material: 0 }).collect();
            update(&mut kept, &all);
            assert_eq!(kept.words(), made_of(&kept).words(), "round {round}");
        }
    }

    /// The grid made afresh from `kept`'s cells.
    fn made_of(kept: &Grid) -> Grid {
        let mut fresh = Grid { cells: kept.cells.clone(), ..Grid::default() };
        fresh.rebuild();
        fresh
    }
}
