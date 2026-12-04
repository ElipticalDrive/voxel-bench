//! A storage: a dense grid in Morton (Z-order) layout (Morton 1966; used for cache-friendly
//! volumes, e.g. Pascucci and Frank 2001): every cell of the bounds is stored, ordered along the
//! Z curve so neighbours in space are near in memory. The index interleaves the bits of a cell's
//! offset from the lowest cell, round-robin over the axes. Holds full cells: not lossy, no
//! region; the memory is the padded box (2^(bits of x + y + z) words), so a sparse far-spread
//! world costs much.
use std::{collections::HashMap, sync::Arc};

use crate::edges::{
    voxel_volume::{self, VoxelVolume},
    world_changes,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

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
}

impl Grid {
    /// The array made afresh from the cells.
    fn rebuild(&mut self) {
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
        let r = [0, 1, 2].map(|a| cell[a].wrapping_sub(self.min[a]));
        if (0..3).any(|a| r[a] < 0 || r[a] >= self.size[a]) {
            return 0;
        }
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

/// The array and a count of the updates that changed it.
pub struct Node(Arc<Grid>, u64);

/// Its volume, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn volume(node: &Node) -> Arc<Grid> {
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
        let mut head: Vec<u32> = [s.min, s.size].concat().into_iter().map(|v| v as u32).collect();
        head.extend([s.bits[0] | s.bits[1] << 8 | s.bits[2] << 16, 0]);
        vec![head, s.array.clone()]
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
            "A dense grid in Morton (Z-order) layout: every cell of the bounds, neighbours near.",
            mr_core::node_maker(|_| Box::new(Node(Arc::default(), 0))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mr_testing::same_bits::{Made, same_bits};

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
        let answers = same_bits(
            200,
            5,
            |m: &mut Made, _| {
                let cells = m.cells([-4; 3], [5; 3], 1, 3, 7);
                let asked: Vec<[i32; 3]> =
                    (0..64).map(|_| [0, 1, 2].map(|_| m.below(11) as i32 - 5)).collect();
                (cells, asked)
            },
            |(cells, asked)| {
                let t = made(cells);
                (t.bounds(), asked.iter().map(|&c| t.material(c)).collect::<Vec<_>>())
            },
            |(cells, asked)| {
                let g = voxel_volume::Given { bounds: ([-4; 3], [5; 3]), cells: cells.clone() };
                let ours = made(cells).bounds();
                // The reference's bounds may be larger; ours must hold every cell.
                let (lo, hi) = ours;
                assert!(cells.iter().all(|(c, _)| (0..3).all(|a| lo[a] <= c[a] && c[a] < hi[a])));
                (ours, asked.iter().map(|&c| g.material(c)).collect::<Vec<_>>())
            },
        );
        assert!(answers.iter().any(|a| a.1.iter().any(|&m| m != 0)));
        assert!(answers.iter().any(|a| a.1.contains(&0)));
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
}
