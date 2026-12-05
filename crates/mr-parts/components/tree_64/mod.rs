//! A storage: a tree branching 4x4x4. The root is a cube of 4^L cells a side from its lowest
//! cell, made the smallest from the bounds' lowest cell holding the bounds (spans below 2^30
//! cells a side are held; a cell's place in it is its offset from that cell). A node is three words: a 64-bit mask (low word,
//! high word) of which of its 64 children (z, y, x digits of two bits each) are non-empty, and
//! where its non-empty children start, packed in order of digit: a child's place is the start
//! plus the number of mask bits below its digit. Children of a node of level >= 2 are nodes; of
//! level 1, materials in `mats`. It offers `empty` (descending where the box meets set bits).
//! It accepts only changes within 2^29 cells of the origin (`world_changes::NEAR_2_29`), so
//! its spans stay below 2^30.
//!
//! A node's children lie in a block of the power of two at or above their number. It is kept
//! by the changes alone: a node gaining or losing a child moves its later children in its
//! block, or, where their number passes a power of two, all to a block of the new size (one
//! freed of that size, else at the end; the old block freed),
//! a node left without children is removed from its parent, a cell outside the root grows it a
//! level at a time towards the cell (the old root becomes the new one's only child). All is
//! made afresh when the root would pass 2^30 cells a side, when no cell is left, or when the
//! freed blocks reach half of all.
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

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
    /// The root's lowest cell and its level (0: no cells, no nodes).
    org: [i32; 3],
    levels: u32,
    /// Three words per node, the root first: mask low, mask high, start.
    nodes: Vec<u32>,
    /// The materials of the cells of level-1 nodes, packed as their masks.
    mats: Vec<u32>,
    /// Per axis, how many cells lie at each coordinate: the bounds are its first and last.
    counts: [BTreeMap<i32, u32>; 3],
    /// Per size of block, blocks of nodes (of `nodes`) and of materials (of `mats`) no
    /// node names, by their first entry.
    free_nodes: Vec<Vec<u32>>,
    free_mats: Vec<Vec<u32>>,
    /// The entries of those blocks: nodes and materials.
    unused_nodes: usize,
    unused_mats: usize,
    /// Words written by changes kept without making all afresh.
    touched: u64,
    /// Times all were made afresh.
    made: u64,
}

/// A block of `n` entries of `stride` words from `v`: one of `free` of that number, else new
/// at the end; its first entry.
fn take(v: &mut Vec<u32>, free: &mut Vec<Vec<u32>>, unused: &mut usize, stride: usize, n: usize) -> usize {
    if free.len() <= n {
        free.resize(n + 1, vec![]);
    }
    if let Some(b) = free[n].pop() {
        *unused -= n;
        return b as usize;
    }
    v.extend(std::iter::repeat_n(0, stride * n));
    v.len() / stride - n
}

/// The block of `n` entries from `b` given to `free`.
fn give(free: &mut Vec<Vec<u32>>, unused: &mut usize, b: usize, n: usize) {
    if free.len() <= n {
        free.resize(n + 1, vec![]);
    }
    free[n].push(b as u32);
    *unused += n;
}

/// The digit of the offset `r` at `level` (of the node whose children it picks).
fn digit(r: [i32; 3], level: u32) -> usize {
    let d = |a: usize| ((r[a] >> (2 * (level - 1))) & 3) as usize;
    (d(2) * 4 + d(1)) * 4 + d(0)
}

impl Tree {
    /// The changes applied to the cells, the bounds and the nodes, each by itself where it can
    /// be; else (or where unused words grew to half of all) the nodes made afresh.
    fn update(&mut self, changes: &[world_changes::Change]) {
        let mut afresh = false;
        for ch in changes {
            let old = self.cells.get(&ch.cell).copied().unwrap_or(0);
            if old == ch.material {
                continue;
            }
            if ch.material == 0 {
                self.cells.remove(&ch.cell);
            } else {
                self.cells.insert(ch.cell, ch.material);
            }
            if (old == 0) != (ch.material == 0) {
                for a in 0..3 {
                    let n = self.counts[a].entry(ch.cell[a]).or_insert(0);
                    if old == 0 {
                        *n += 1;
                    } else {
                        *n -= 1;
                        if *n == 0 {
                            self.counts[a].remove(&ch.cell[a]);
                        }
                    }
                }
            }
            afresh = afresh || self.levels == 0 || !self.set(ch.cell, ch.material);
        }
        let half = 2 * self.unused_nodes > self.nodes.len() / 3 || 2 * self.unused_mats > self.mats.len();
        if afresh || self.cells.is_empty() || half {
            return self.rebuild();
        }
        let ends = self.counts.each_ref().map(|c| (*c.first_key_value().unwrap().0, *c.last_key_value().unwrap().0));
        self.min = ends.map(|e| e.0);
        self.size = ends.map(|e| e.1 - e.0 + 1);
    }

    /// The node `node`'s mask, first child and number of children.
    fn head(&self, node: usize) -> (u64, usize, usize) {
        let w = &self.nodes[3 * node..3 * node + 3];
        let mask = w[0] as u64 | (w[1] as u64) << 32;
        (mask, w[2] as usize, mask.count_ones() as usize)
    }

    /// The node `node` (of level `level`) given or rid of (`value` none) the child at digit `d`,
    /// its children moved to a block of their new number; the new child's place.
    fn edit(&mut self, node: usize, level: u32, d: usize, value: Option<u32>) -> usize {
        let (mask, start, n) = self.head(node);
        let rank = (mask & ((1u64 << d) - 1)).count_ones() as usize;
        let (v, free, unused, stride) = if level == 1 {
            (&mut self.mats, &mut self.free_mats, &mut self.unused_mats, 1)
        } else {
            (&mut self.nodes, &mut self.free_nodes, &mut self.unused_nodes, 3)
        };
        let m = if value.is_some() { n + 1 } else { n - 1 };
        let cap = |n: usize| n.next_power_of_two();
        if m > 0 && n > 0 && cap(m) == cap(n) {
            // In place: the children after the digit one place on or back.
            if let Some(value) = value {
                v.copy_within(stride * (start + rank)..stride * (start + n), stride * (start + rank + 1));
                v[stride * (start + rank)..stride * (start + rank + 1)].fill(0);
                v[stride * (start + rank)] = value;
            } else {
                v.copy_within(stride * (start + rank + 1)..stride * (start + n), stride * (start + rank));
                v[stride * (start + m)..stride * (start + n)].fill(0);
            }
            let mask = if value.is_some() { mask | 1 << d } else { mask & !(1 << d) };
            self.nodes[3 * node..3 * node + 2].copy_from_slice(&[mask as u32, (mask >> 32) as u32]);
            self.touched += (stride * (n + 1 - rank) + 2) as u64;
            return start + rank;
        }
        let b = if m == 0 { 0 } else { take(v, free, unused, stride, cap(m)) };
        // The children before the digit, then after it, one place on or back.
        let skip = if value.is_some() { 0 } else { 1 };
        v.copy_within(stride * start..stride * (start + rank), stride * b);
        let (from, to) = (rank + skip, rank + 1 - skip);
        v.copy_within(stride * (start + from)..stride * (start + n), stride * (b + to));
        if let Some(value) = value {
            v[stride * (b + rank)..stride * (b + rank + 1)].fill(0);
            v[stride * (b + rank)] = value;
        }
        if n > 0 {
            give(free, unused, start, cap(n));
        }
        let mask = if value.is_some() { mask | 1 << d } else { mask & !(1 << d) };
        self.nodes[3 * node..3 * node + 3].copy_from_slice(&[mask as u32, (mask >> 32) as u32, b as u32]);
        self.touched += (stride * cap(m) + 3) as u64;
        b + rank
    }

    /// The cell `cell` given the material `m` (0: cleared) in the nodes, the root grown to hold
    /// it; false (nothing done) where it would pass 2^30 cells a side.
    fn set(&mut self, cell: [i32; 3], m: u16) -> bool {
        loop {
            let r = [0, 1, 2].map(|a| cell[a] as i64 - self.org[a] as i64);
            let side = 1i64 << (2 * self.levels);
            if (0..3).all(|a| r[a] >= 0 && r[a] < side) {
                break;
            }
            if m == 0 {
                return true;
            }
            if self.levels >= 15 {
                return false;
            }
            // The old root goes where the cell is not: highest on an axis the cell is below.
            let mut d = 0;
            for a in (0..3).rev() {
                d *= 4;
                if r[a] < 0 {
                    self.org[a] -= 3 * side as i32;
                    d += 3;
                }
            }
            let b = take(&mut self.nodes, &mut self.free_nodes, &mut self.unused_nodes, 3, 1);
            self.nodes.copy_within(0..3, 3 * b);
            let mask = 1u64 << d;
            self.nodes[..3].copy_from_slice(&[mask as u32, (mask >> 32) as u32, b as u32]);
            self.levels += 1;
            self.touched += 6;
        }
        let c = [0, 1, 2].map(|a| cell[a] - self.org[a]);
        // The nodes gone through, by level.
        let mut path = [0usize; 17];
        let mut node = 0;
        for level in (1..=self.levels).rev() {
            path[level as usize] = node;
            let d = digit(c, level);
            let at = self.child(node, d);
            if level == 1 {
                match (at, m) {
                    (Some(_), 0) => _ = self.edit(node, 1, d, None),
                    (Some(at), m) => {
                        self.mats[at] = m as u32;
                        self.touched += 1;
                    }
                    (None, 0) => return true,
                    (None, m) => _ = self.edit(node, 1, d, Some(m as u32)),
                }
                break;
            }
            node = match (at, m) {
                (Some(at), _) => at,
                (None, 0) => return true,
                (None, _) => self.edit(node, level, d, Some(0)),
            };
        }
        // A cleared cell removes the nodes it leaves without children, going up.
        let mut level = 1;
        while m == 0 && path[level] != 0 && self.head(path[level]).2 == 0 {
            self.edit(path[level + 1], level as u32 + 1, digit(c, level as u32 + 1), None);
            level += 1;
        }
        true
    }

    /// The nodes made afresh from the cells.
    fn rebuild(&mut self) {
        self.made += 1;
        (self.free_nodes, self.free_mats, self.unused_nodes, self.unused_mats) = (vec![], vec![], 0, 0);
        self.counts = Default::default();
        for c in self.cells.keys() {
            for a in 0..3 {
                *self.counts[a].entry(c[a]).or_insert(0) += 1;
            }
        }
        let lo = self.cells.keys().copied().reduce(|a, b| [0, 1, 2].map(|i| a[i].min(b[i])));
        let hi = self.cells.keys().copied().reduce(|a, b| [0, 1, 2].map(|i| a[i].max(b[i])));
        let (Some(lo), Some(hi)) = (lo, hi) else {
            (self.min, self.size, self.levels, self.nodes, self.mats) = ([0; 3], [0; 3], 0, vec![], vec![]);
            self.org = [0; 3];
            return;
        };
        self.min = lo;
        self.org = lo;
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
        let pad = groups.len().next_power_of_two() - groups.len();
        if level == 1 {
            self.mats.extend(groups.iter().map(|g| g.1[0].1 as u32));
            self.mats.extend(std::iter::repeat_n(0, pad));
        } else {
            self.nodes.extend(std::iter::repeat_n(0, 3 * (groups.len() + pad)));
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
        let r = [0, 1, 2].map(|a| cell[a].wrapping_sub(self.org[a]));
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
        let mut stack = vec![(self.org, 0usize, self.levels)];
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
/// the root's level, a spare word, the root's lowest cell and a spare word; the nodes; the
/// materials.
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.box: array<i32, 12>;
fn $self.org() -> vec3<i32> {
    return vec3<i32>($self.box[8], $self.box[9], $self.box[10]);
}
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
    let o = cell - $self.org();
    var node = 0u;
    for (var level = u32($self.box[6]); level >= 1u; level--) {
        let c = $self.child(node, $self.digit(o, level));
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
    stack[0] = vec4<i32>($self.org(), i32(levels));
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
        let t = &self.0;
        let mut head: Vec<u32> = [t.min, t.size].concat().into_iter().map(|v| v as u32).collect();
        head.extend([t.levels, 0]);
        head.extend(t.org.map(|v| v as u32));
        head.push(0);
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

    fn next(s: &mut u64) -> u32 {
        *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (*s >> 33) as u32
    }

    /// After random batches of cells set and cleared, in boxes across zero that widen as it
    /// goes (the root growing, now and then by far cells), the nodes kept by the changes answer
    /// every lookup, the bounds and `empty` as nodes made afresh; a change writes at most a
    /// node and a block of 64 children per level it goes through and two nodes per level the
    /// root grows, and all is made afresh in few batches.
    #[test]
    fn kept_by_the_changes_as_made_afresh() {
        let mut s = 31u64;
        for round in 0..30 {
            let mut kept = Tree::default();
            let mut made = 0;
            for batch in 0..40 {
                let mut r = |m: i32| (next(&mut s) % (2 * m as u32 + 1)) as i32 - m;
                let reach = 2 + batch / 2 + round / 3;
                let mut changes = vec![];
                for _ in 0..r(10) + 10 {
                    let far = r(30) == 30;
                    let cell = [0; 3].map(|_| if far { r(1 << 12) } else { r(reach) });
                    let material = if r(2) < 0 { 0 } else { 1 + r(2).unsigned_abs() as u16 };
                    changes.push(Change { cell, material });
                }
                for ch in &changes {
                    let (before, levels) = (kept.touched, kept.levels);
                    let made_before = kept.made;
                    kept.update(std::slice::from_ref(ch));
                    if kept.made == made_before {
                        let grown = (kept.levels - levels) as u64;
                        let bound = (3 * 64 + 6) * kept.levels as u64 + 6 * grown;
                        assert!(kept.touched - before <= bound, "round {round}: {}", kept.touched - before);
                    }
                }
                made = kept.made;
                let mut fresh = Tree { cells: kept.cells.clone(), ..Tree::default() };
                fresh.rebuild();
                assert_eq!(kept.bounds(), fresh.bounds(), "round {round}");
                let (lo, hi) = fresh.bounds();
                for z in lo[2] - 1..=hi[2] {
                    for y in lo[1] - 1..=hi[1] {
                        for x in (lo[0] - 1..=hi[0]).take(64) {
                            assert_eq!(kept.material([x, y, z]), fresh.material([x, y, z]), "round {round}");
                        }
                    }
                    if hi[2] - lo[2] > 64 {
                        break;
                    }
                }
                for _ in 0..20 {
                    let a = [0; 3].map(|_| r(reach + 2));
                    let b = a.map(|v| v + 1 + r(3).abs());
                    assert_eq!(kept.empty(a, b), fresh.empty(a, b), "round {round}");
                }
            }
            assert!(made <= 15, "round {round}: made afresh {made} times");
        }
    }
}
