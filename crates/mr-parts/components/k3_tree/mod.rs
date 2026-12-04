//! A storage: a pointerless octree as one bit string in level order (a k^3-tree with k = 2,
//! Brisaboa, Ladra, Navarro 2009). The root is the smallest cube of 2^L cells a side from the
//! bounds' lowest cell holding the bounds (spans below 2^30 cells a side are held; a cell's
//! place in it is its offset from that cell). The bits: of every non-empty node, level by level
//! from the root, its eight child bits in order of digit (z, y, x bits), set where the child
//! cube holds a cell; the last level's bits are cells. The root's bits are at 0..8. The bit
//! at x, if set and not a cell, has its eight child bits at 8 * rank1(x), rank1 counting the
//! set bits at 0..=x (found in constant time from the words and the count of set bits in the
//! words before each). The material of the cell at bit x is the (rank1(x) - R - 1)th of the
//! materials, R the set bits that are not cells. It offers `empty`.
//! It accepts only changes within 2^29 cells of the origin (`world_changes::NEAR_2_29`), so
//! its spans stay below 2^30.
use std::{collections::HashMap, sync::Arc};

use crate::edges::{
    voxel_volume::{self, VoxelVolume},
    world_changes,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

/// A cell's offset and material.
type Held = ([i32; 3], u16);

#[derive(Clone, Default)]
pub struct Tree {
    /// Every non-empty cell (what the bits are made from).
    cells: HashMap<[i32; 3], u16>,
    /// The bounds of the cells: lowest cell and cells a side (none: zero).
    min: [i32; 3],
    size: [i32; 3],
    /// The root's level (0: no cells, no bits).
    levels: u32,
    /// The bit string, 32 bits a word, the lowest bit first.
    bits: Vec<u32>,
    /// Per word, the set bits in the words before it.
    cum: Vec<u32>,
    /// R: the set bits that are not cells.
    solid_above: u32,
    /// The materials of the cells, in the order of their bits.
    mats: Vec<u16>,
}

/// The digit of the offset `r` at `level` (of the node whose children it picks).
fn digit(r: [i32; 3], level: u32) -> usize {
    let d = |a: usize| ((r[a] >> (level - 1)) & 1) as usize;
    (d(2) * 2 + d(1)) * 2 + d(0)
}

impl Tree {
    /// The bits made afresh from the cells.
    fn rebuild(&mut self) {
        let lo = self.cells.keys().copied().reduce(|a, b| [0, 1, 2].map(|i| a[i].min(b[i])));
        let hi = self.cells.keys().copied().reduce(|a, b| [0, 1, 2].map(|i| a[i].max(b[i])));
        let (Some(lo), Some(hi)) = (lo, hi) else {
            (self.min, self.size, self.levels) = ([0; 3], [0; 3], 0);
            (self.bits, self.cum, self.solid_above, self.mats) = (vec![], vec![], 0, vec![]);
            return;
        };
        self.min = lo;
        self.size = [0, 1, 2].map(|i| hi[i] - lo[i] + 1);
        let mut levels = 1;
        while (0..3).any(|a| self.size[a] as i64 > 1 << levels) {
            levels += 1;
        }
        self.levels = levels;
        let cells: Vec<Held> =
            self.cells.iter().map(|(c, &m)| ([0, 1, 2].map(|a| c[a] - lo[a]), m)).collect();
        let (mut bits, mut mats, mut above) = (vec![], vec![], 0);
        let mut layer = vec![cells];
        for level in (1..=levels).rev() {
            let mut next = vec![];
            for node in &layer {
                let mut by_digit: Vec<Vec<Held>> = vec![vec![]; 8];
                for &c in node {
                    by_digit[digit(c.0, level)].push(c);
                }
                for group in by_digit {
                    bits.push(!group.is_empty());
                    if group.is_empty() {
                    } else if level == 1 {
                        mats.push(group[0].1);
                    } else {
                        next.push(group);
                    }
                }
            }
            above += next.len() as u32;
            layer = next;
        }
        self.bits = vec![0; bits.len().div_ceil(32)];
        for (x, _) in bits.iter().enumerate().filter(|b| *b.1) {
            self.bits[x / 32] |= 1 << (x % 32);
        }
        let mut sum = 0;
        self.cum = self.bits.iter().map(|w| { sum += w.count_ones(); sum - w.count_ones() }).collect();
        (self.solid_above, self.mats) = (above, mats);
    }

    /// The bit `x` and its rank: the set bits at 0..=x.
    fn rank(&self, x: usize) -> Option<usize> {
        let (w, b) = (x / 32, x % 32);
        if self.bits[w] >> b & 1 == 0 {
            return None;
        }
        Some(self.cum[w] as usize + (self.bits[w] & (u32::MAX >> (31 - b))).count_ones() as usize)
    }
}

impl VoxelVolume for Tree {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        (self.min, [0, 1, 2].map(|a| self.min[a] + self.size[a]))
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        let r = [0, 1, 2].map(|a| cell[a].wrapping_sub(self.min[a]));
        if (0..3).any(|a| r[a] < 0 || r[a] >= self.size[a]) {
            return 0;
        }
        let mut p = 0;
        for level in (1..=self.levels).rev() {
            let Some(rank) = self.rank(p + digit(r, level)) else { return 0 };
            if level == 1 {
                return self.mats[rank - self.solid_above as usize - 1];
            }
            p = 8 * rank;
        }
        0
    }
    /// Every child the box meets that is set is empty, going down into the set ones.
    fn empty(&self, lo: [i32; 3], hi: [i32; 3]) -> bool {
        if self.levels == 0 {
            return true;
        }
        let mut stack = vec![(self.min, 0usize, self.levels)];
        while let Some((org, p, level)) = stack.pop() {
            let side = 1i64 << (level - 1);
            for d in 0..8 {
                let Some(rank) = self.rank(p + d) else { continue };
                let at = [0, 1, 2].map(|a| org[a] as i64 + side * ((d >> a) & 1) as i64);
                if (0..3).any(|a| at[a] >= hi[a] as i64 || at[a] + side <= lo[a] as i64) {
                    continue;
                }
                if level == 1 {
                    return false;
                }
                stack.push((at.map(|v| v as i32), 8 * rank, level - 1));
            }
        }
        true
    }
}

/// The volume's functions in WGSL from the words [`Node::words`] gives. Bindings: min, size, the
/// root's level and R; the bit words; the cumulative counts; the materials, two to a word.
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.box: array<i32, 8>;
@group(0) @binding($bind.1) var<storage, read_write> $self.bits: array<u32>;
@group(0) @binding($bind.2) var<storage, read_write> $self.cum: array<u32>;
@group(0) @binding($bind.3) var<storage, read_write> $self.mats: array<u32>;
fn $self.digit(r: vec3<i32>, level: u32) -> u32 {
    let d = (vec3<u32>(r) >> vec3<u32>(level - 1u)) & vec3<u32>(1u);
    return (d.z * 2u + d.y) * 2u + d.x;
}
// The set bits at 0..=x if bit x is set, else 0 (a set bit has rank >= 1).
fn $self.rank(x: u32) -> u32 {
    let w = x / 32u;
    let b = x % 32u;
    if (((($self.bits[w]) >> b) & 1u) == 0u) { return 0u; }
    return $self.cum[w] + countOneBits($self.bits[w] & (0xffffffffu >> (31u - b)));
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
    var p = 0u;
    for (var level = u32($self.box[6]); level >= 1u; level--) {
        let rank = $self.rank(p + $self.digit(r, level));
        if (rank == 0u) { return 0u; }
        if (level == 1u) {
            let i = rank - u32($self.box[7]) - 1u;
            return ($self.mats[i / 2u] >> ((i % 2u) * 16u)) & 0xffffu;
        }
        p = 8u * rank;
    }
    return 0u;
}
fn $self.volume.empty(lo: vec3<i32>, hi: vec3<i32>) -> bool {
    let levels = u32($self.box[6]);
    if (levels == 0u) { return true; }
    // Each entry: the node's lowest cell, and its first bit and level packed (bit * 32 + level).
    var stack: array<vec4<i32>, 256>;
    var sp = 1u;
    stack[0] = vec4<i32>($self.volume.bounds_min(), i32(levels));
    while (sp > 0u) {
        sp = sp - 1u;
        let top = stack[sp];
        let p = u32(top.w) >> 5u;
        let level = u32(top.w) & 31u;
        let side = 1 << (level - 1u);
        for (var d = 0u; d < 8u; d++) {
            let rank = $self.rank(p + d);
            if (rank == 0u) { continue; }
            let at = top.xyz + vec3<i32>(i32(d & 1u), i32((d >> 1u) & 1u), i32(d >> 2u)) * side;
            if (any(at >= hi) || any(at + vec3<i32>(side) <= lo)) { continue; }
            if (level == 1u) { return false; }
            if (sp >= 256u) { return false; }
            stack[sp] = vec4<i32>(at, i32(((8u * rank) << 5u) | (level - 1u)));
            sp = sp + 1u;
        }
    }
    return true;
}
";

/// The nodes and a count of the updates that changed them.
pub struct Node(Arc<Tree>, u64);

/// Its volume, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn volume(node: &Node) -> Arc<Tree> {
    node.0.clone()
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        match f {
            0 => {
                let changes: &world_changes::Value = io.input(0);
                if !changes.is_empty() {
                    let t = Arc::make_mut(&mut self.0);
                    for ch in changes.iter() {
                        if ch.material == 0 {
                            t.cells.remove(&ch.cell);
                        } else {
                            t.cells.insert(ch.cell, ch.material);
                        }
                    }
                    t.rebuild();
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
        let t = &self.0;
        let mut head: Vec<u32> = [t.min, t.size].concat().into_iter().map(|v| v as u32).collect();
        head.extend([t.levels, t.solid_above]);
        let mats = t.mats.chunks(2).map(|p| p[0] as u32 | (*p.get(1).unwrap_or(&0) as u32) << 16);
        vec![head, t.bits.clone(), t.cum.clone(), mats.collect()]
    }
}

pub fn component() -> Component {
    Component {
        // It accepts only worlds spanning less than it holds.
        inputs: vec![
            world_changes::port("changes").asynchronous().within(world_changes::NEAR_2_29, &[]),
        ],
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
            "A pointerless octree as one bit string in level order, children found by rank (a k^3-tree, k = 2).",
            mr_core::node_maker(|_| Box::new(Node(Arc::default(), 0))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::world_changes::Change;

    /// The reference's cells made and the tree of them.
    fn tree_of(cells: &[([i32; 3], u16)]) -> Tree {
        let mut t = Tree::default();
        t.cells.extend(cells.iter().copied());
        t.rebuild();
        t
    }

    #[test]
    fn it_is_the_reference_over_made_cells_and_boxes() {
        for seed in 0..8 {
            let mut m = mr_testing::same_bits::Made::new(seed);
            let cells = m.cells([-4; 3], [5; 3], 1, 3, 7);
            let t = tree_of(&cells);
            let given = voxel_volume::Given { bounds: ([-4; 3], [5; 3]), cells };
            mr_testing::same_bits::same_bits(
                64,
                seed,
                |m, _| [0, 1, 2].map(|_| m.below(11) as i32 - 5),
                |c| t.material(*c),
                |c| given.material(*c),
            );
            mr_testing::same_bits::same_bits(
                64,
                seed,
                |m, _| {
                    let a = [0, 1, 2].map(|_| m.below(11) as i32 - 5);
                    let b = [0, 1, 2].map(|_| m.below(11) as i32 - 5);
                    ([0, 1, 2].map(|i| a[i].min(b[i])), [0, 1, 2].map(|i| a[i].max(b[i])))
                },
                |&(lo, hi)| t.empty(lo, hi) && !voxel_volume::empty_adapted(&given, lo, hi),
                |_| false,
            );
        }
    }

    #[test]
    fn no_cells_have_empty_bounds() {
        let t = tree_of(&[]);
        let (lo, hi) = t.bounds();
        assert!((0..3).any(|a| hi[a] <= lo[a]));
        assert_eq!(t.material([0; 3]), 0);
    }

    /// At the bound of the region its input states: cells at both ends of it are held (the
    /// widest span it accepts), a cell one past either end lies outside it.
    #[test]
    fn it_holds_the_ends_of_its_region() {
        let region = component().inputs[0].within[0].region;
        let (lo, hi) = (-(1 << 29), (1 << 29) - 1);
        let ends = [[lo; 3], [hi; 3], [lo, hi, lo], [hi, lo, 0]];
        let changes = |cells: &[[i32; 3]]| -> mr_core::Value {
            let changes: Vec<_> = cells.iter().map(|&cell| Change { cell, material: 1 }).collect();
            Box::new(Arc::new(changes) as world_changes::Value)
        };
        assert!(region.contains(&changes(&ends)));
        assert!(!region.contains(&changes(&[[hi + 1, 0, 0]])));
        assert!(!region.contains(&changes(&[[0, lo - 1, 0]])));
        let mut t = Tree::default();
        t.cells.extend(ends.iter().enumerate().map(|(i, &c)| (c, i as u16 + 1)));
        t.rebuild();
        for (i, &c) in ends.iter().enumerate() {
            assert_eq!(t.material(c), i as u16 + 1, "end {i}");
        }
        assert_eq!(t.material([lo + 1, lo, lo]), 0);
        assert_eq!(t.bounds(), ([lo; 3], [hi + 1; 3]));
        for (i, &c) in ends.iter().enumerate() {
            assert!(!t.empty(c, c.map(|v| v + 1)), "end {i} said empty");
        }
        assert!(t.empty([lo + 1; 3], [hi; 3]), "the inside between the ends said not empty");
    }
}
