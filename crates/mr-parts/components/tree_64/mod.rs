//! A storage: a tree branching 4x4x4. The root is the smallest cube of 4^L cells a side from the
//! bounds' lowest cell holding the bounds (spans below 2^30 cells a side are held; a cell's
//! place in it is its offset from that cell). A node is three words: a 64-bit mask (low word,
//! high word) of which of its 64 children (z, y, x digits of two bits each) are non-empty, and
//! where its non-empty children start, packed in order of digit: a child's place is the start
//! plus the number of mask bits below its digit. Children of a node of level >= 2 are nodes; of
//! level 1, materials in `mats`. It offers `empty` (descending where the box meets set bits).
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
    /// Every non-empty cell (what the nodes are made from).
    cells: HashMap<[i32; 3], u16>,
    /// The bounds of the cells: lowest cell and cells a side (none: zero).
    min: [i32; 3],
    size: [i32; 3],
    /// The root's level (0: no cells, no nodes).
    levels: u32,
    /// Three words per node, the root first: mask low, mask high, start.
    nodes: Vec<u32>,
    /// The materials of the cells of level-1 nodes, packed as their masks.
    mats: Vec<u32>,
}

/// The digit of the offset `r` at `level` (of the node whose children it picks).
fn digit(r: [i32; 3], level: u32) -> usize {
    let d = |a: usize| ((r[a] >> (2 * (level - 1))) & 3) as usize;
    (d(2) * 4 + d(1)) * 4 + d(0)
}

impl Tree {
    /// The nodes made afresh from the cells.
    fn rebuild(&mut self) {
        let lo = self.cells.keys().copied().reduce(|a, b| [0, 1, 2].map(|i| a[i].min(b[i])));
        let hi = self.cells.keys().copied().reduce(|a, b| [0, 1, 2].map(|i| a[i].max(b[i])));
        let (Some(lo), Some(hi)) = (lo, hi) else {
            (self.min, self.size, self.levels, self.nodes, self.mats) = ([0; 3], [0; 3], 0, vec![], vec![]);
            return;
        };
        self.min = lo;
        self.size = [0, 1, 2].map(|i| hi[i] - lo[i] + 1);
        let mut levels = 1;
        while (0..3).any(|a| self.size[a] as i64 > 1 << (2 * levels)) {
            levels += 1;
        }
        self.levels = levels;
        let cells: Vec<_> =
            self.cells.iter().map(|(c, &m)| ([0, 1, 2].map(|a| c[a] - lo[a]), m)).collect();
        (self.nodes, self.mats) = (vec![0; 3], vec![]);
        self.fill(0, &cells, levels);
    }

    /// The node in slot `slot`, of level `level`, made from `cells` (offsets).
    fn fill(&mut self, slot: usize, cells: &[Held], level: u32) {
        let mut by_digit: Vec<Vec<Held>> = vec![vec![]; 64];
        for &c in cells {
            by_digit[digit(c.0, level)].push(c);
        }
        let groups: Vec<(usize, &Vec<Held>)> = by_digit.iter().enumerate().filter(|g| !g.1.is_empty()).collect();
        let mask = groups.iter().fold(0u64, |m, g| m | 1 << g.0);
        let start = if level == 1 { self.mats.len() } else { self.nodes.len() / 3 };
        if level == 1 {
            self.mats.extend(groups.iter().map(|g| g.1[0].1 as u32));
        } else {
            self.nodes.extend(std::iter::repeat_n(0, 3 * groups.len()));
        }
        self.nodes[3 * slot..3 * slot + 3].copy_from_slice(&[mask as u32, (mask >> 32) as u32, start as u32]);
        if level > 1 {
            for (rank, g) in groups.iter().enumerate() {
                self.fill(start + rank, g.1, level - 1);
            }
        }
    }

    /// The node `node`'s mask, and the place of the child at `d` if its bit is set.
    fn child(&self, node: usize, d: usize) -> Option<usize> {
        let w = &self.nodes[3 * node..3 * node + 3];
        let mask = w[0] as u64 | (w[1] as u64) << 32;
        (mask >> d & 1 == 1).then(|| w[2] as usize + (mask & ((1u64 << d) - 1)).count_ones() as usize)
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
        let mut node = 0;
        for level in (1..=self.levels).rev() {
            let Some(c) = self.child(node, digit(r, level)) else { return 0 };
            if level == 1 {
                return self.mats[c] as u16;
            }
            node = c;
        }
        0
    }
    /// Every child the box meets that is set is empty, going down into the set ones.
    fn empty(&self, lo: [i32; 3], hi: [i32; 3]) -> bool {
        if self.levels == 0 {
            return true;
        }
        let mut stack = vec![(self.min, 0usize, self.levels)];
        while let Some((org, node, level)) = stack.pop() {
            let side = 1i64 << (2 * (level - 1));
            for d in 0..64 {
                let Some(c) = self.child(node, d) else { continue };
                let at = [0, 1, 2].map(|a| org[a] as i64 + side * ((d >> (2 * a)) & 3) as i64);
                if (0..3).any(|a| at[a] >= hi[a] as i64 || at[a] + side <= lo[a] as i64) {
                    continue;
                }
                if level == 1 {
                    return false;
                }
                stack.push((at.map(|v| v as i32), c, level - 1));
            }
        }
        true
    }
}

/// The volume's functions in WGSL from the words [`Node::words`] gives. Bindings: min, size and
/// the root's level (and a spare word); the nodes; the materials.
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.box: array<i32, 8>;
@group(0) @binding($bind.1) var<storage, read_write> $self.nodes: array<u32>;
@group(0) @binding($bind.2) var<storage, read_write> $self.mats: array<u32>;
fn $self.digit(r: vec3<i32>, level: u32) -> u32 {
    let d = (vec3<u32>(r) >> vec3<u32>(2u * (level - 1u))) & vec3<u32>(3u);
    return (d.z * 4u + d.y) * 4u + d.x;
}
// The place of the child at digit d of the node (start + the set bits below d), or 0xffffffff.
fn $self.child(node: u32, d: u32) -> u32 {
    let lo = $self.nodes[3u * node];
    let hi = $self.nodes[3u * node + 1u];
    let start = $self.nodes[3u * node + 2u];
    if (d < 32u) {
        if (((lo >> d) & 1u) == 0u) { return 0xffffffffu; }
        return start + countOneBits(lo & ((1u << d) - 1u));
    }
    if (((hi >> (d - 32u)) & 1u) == 0u) { return 0xffffffffu; }
    return start + countOneBits(lo) + countOneBits(hi & ((1u << (d - 32u)) - 1u));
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
    var node = 0u;
    for (var level = u32($self.box[6]); level >= 1u; level--) {
        let c = $self.child(node, $self.digit(r, level));
        if (c == 0xffffffffu) { return 0u; }
        if (level == 1u) { return $self.mats[c]; }
        node = c;
    }
    return 0u;
}
fn $self.volume.empty(lo: vec3<i32>, hi: vec3<i32>) -> bool {
    let levels = u32($self.box[6]);
    if (levels == 0u) { return true; }
    // Each entry: the child's lowest cell, and its node and level packed (node * 32 + level).
    var stack: array<vec4<i32>, 128>;
    var sp = 1u;
    stack[0] = vec4<i32>($self.volume.bounds_min(), i32(levels));
    while (sp > 0u) {
        sp = sp - 1u;
        let top = stack[sp];
        let node = u32(top.w) >> 5u;
        let level = u32(top.w) & 31u;
        let side = 1 << (2u * (level - 1u));
        for (var d = 0u; d < 64u; d++) {
            let c = $self.child(node, d);
            if (c == 0xffffffffu) { continue; }
            let at = top.xyz + vec3<i32>(i32(d & 3u), i32((d >> 2u) & 3u), i32(d >> 4u)) * side;
            if (any(at >= hi) || any(at + vec3<i32>(side) <= lo)) { continue; }
            if (level == 1u) { return false; }
            if (sp >= 128u) { return false; }
            stack[sp] = vec4<i32>(at, i32((c << 5u) | (level - 1u)));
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
        head.extend([t.levels, 0]);
        vec![head, t.nodes.clone(), t.mats.clone()]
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
            "A tree branching 4x4x4 with a 64-bit child mask per node, children packed by popcount.",
            mr_core::node_maker(|_| Box::new(Node(Arc::default(), 0))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::world_changes::Change;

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
