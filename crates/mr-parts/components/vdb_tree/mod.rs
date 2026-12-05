//! A storage: a hashed root over a tree of three levels. The root's table (open addressing,
//! linear probing) maps a tile of 4096 cells a side (a cell's coordinates shifted down 12) to
//! an inner node of 32^3 children; each child is an inner node of 16^3 children (128 cells a
//! side), each of which is a leaf of 8^3 cells (8 a side). Every node holds an occupancy mask
//! (one bit per child or cell, x fastest, then y, then z), per mask word the number of set bits
//! before it, and where its block starts: the block holds its children in order of bit (an
//! inner node's children's places, a leaf's materials), so a child is found at the start plus
//! the bits set below its own. It is kept by the changes alone: a set cell descends making the
//! nodes it lacks, a cleared one frees those it leaves without children, a block grows or
//! shrinks to the power of two at or above its children's number (unused nodes and blocks
//! reused), the table doubles where it would be more than half full; all is made afresh where
//! unused words reach half.
//! It offers `empty` (walking the leaf-sized blocks the box meets, skipping the absent
//! regions of a row at once).
use std::{collections::HashMap, sync::Arc};

use crate::edges::{
    voxel_volume::{
        self, VoxelVolume,
        kept::{self, Extent, Kept, Layout, Update},
    },
    world_changes,
};
use mr_core::Component;

/// Per level (two inner, the leaf): the bits (log2) of a child's digit per axis, the shift of
/// a cell's offset to that digit, and the words of the node's mask.
const BITS: [u32; 3] = [5, 4, 3];
const SHIFT: [u32; 3] = [7, 3, 0];
const MASK_WORDS: [usize; 3] = [1024, 128, 16];

/// The words of a node of `level`: where its block starts, the mask, the ranks.
const fn stride(level: usize) -> usize {
    1 + 2 * MASK_WORDS[level]
}

/// The words of the block of a node with `n` children: the power of two at or above.
fn cap(n: usize) -> usize {
    n.max(1).next_power_of_two()
}

#[derive(Clone, Default)]
pub struct Vdb {
    /// Every non-empty cell.
    cells: HashMap<[i32; 3], u16>,
    /// The bounds of the cells kept by the changes, and as the code reads them: lowest cell
    /// and cells a side (none: zero).
    extent: Extent,
    min: [i32; 3],
    size: [i32; 3],
    /// The root's table: per slot the tile's coordinates and its node's place plus one (0:
    /// the slot is free); a power of two slots, at most half of them used, or none.
    table: Vec<[u32; 4]>,
    tiles: usize,
    /// The nodes, each: where its block starts, mask words, rank words.
    nodes: Vec<u32>,
    /// Per node a block of the power of two words at or above its children's number: an
    /// inner node's children's places, a leaf's materials, each in order of bit.
    blocks: Vec<u32>,
    /// The nodes unused per level, and the blocks unused per log2 of their size; the words
    /// they hold.
    free_nodes: [Vec<usize>; 3],
    free_blocks: Vec<Vec<usize>>,
    freed: usize,
    /// Words written, and times made afresh (for the tests).
    touched: u64,
    made: u64,
}

/// The bit of a cell's offset `l` in its tile among the children of a node of `level`.
fn bit(l: [i32; 3], level: usize) -> usize {
    let d = |a: usize| ((l[a] >> SHIFT[level]) & ((1 << BITS[level]) - 1)) as usize;
    (d(2) << (2 * BITS[level])) | (d(1) << BITS[level]) | d(0)
}

/// Where a tile's coordinates start in the table.
fn hash(t: [u32; 3]) -> u32 {
    t[0].wrapping_mul(73856093) ^ t[1].wrapping_mul(19349663) ^ t[2].wrapping_mul(83492791)
}

impl Vdb {
    /// The nodes made afresh from the cells: the changes of every cell applied to none.
    fn rebuild(&mut self) {
        let mut cells: Vec<_> = std::mem::take(&mut self.cells).into_iter().collect();
        cells.sort_unstable();
        let (touched, made) = (self.touched, self.made + 1);
        *self = Vdb { touched, made, ..Vdb::default() };
        for (c, m) in cells {
            self.apply(c, m);
        }
    }

    /// A block of `1 << k` words, unused one first.
    fn block(&mut self, k: usize) -> usize {
        if self.free_blocks.len() <= k {
            self.free_blocks.resize(k + 1, vec![]);
        }
        if let Some(at) = self.free_blocks[k].pop() {
            self.freed -= 1 << k;
            return at;
        }
        self.blocks.resize(self.blocks.len() + (1 << k), 0);
        self.blocks.len() - (1 << k)
    }

    /// The block at `at` of `1 << k` words no longer used.
    fn free_block(&mut self, at: usize, k: usize) {
        self.free_blocks[k].push(at);
        self.freed += 1 << k;
    }

    /// A node of `level` without children, an unused one first.
    fn node(&mut self, level: usize) -> usize {
        let base = match self.free_nodes[level].pop() {
            Some(base) => {
                self.freed -= stride(level);
                base
            }
            None => {
                self.nodes.resize(self.nodes.len() + stride(level), 0);
                self.nodes.len() - stride(level)
            }
        };
        self.nodes[base..base + stride(level)].fill(0);
        self.nodes[base] = self.block(0) as u32;
        self.touched += stride(level) as u64;
        base
    }

    /// The node of `level` at `base` (left without children) no longer used, with its block.
    fn free_node(&mut self, base: usize, level: usize) {
        self.free_block(self.nodes[base] as usize, 0);
        self.free_nodes[level].push(base);
        self.freed += stride(level);
    }

    /// The number of children of the node of `level` at `base`.
    fn count(&self, base: usize, level: usize) -> usize {
        let w = MASK_WORDS[level];
        (self.nodes[base + 2 * w] + self.nodes[base + w].count_ones()) as usize
    }

    /// The node of `level` at `base` given the child at bit `b` (not set) holding `value`: the
    /// later ones move up in its block, or all to a block twice its size.
    fn insert(&mut self, base: usize, level: usize, b: usize, value: u32) {
        let (n, w) = (self.count(base, level), MASK_WORDS[level]);
        let below = self.nodes[base + 1 + b / 32] & ((1u32 << (b % 32)) - 1);
        let r = (self.nodes[base + 1 + w + b / 32] + below.count_ones()) as usize;
        let start = self.nodes[base] as usize;
        if cap(n + 1) > cap(n) {
            let k = cap(n + 1).trailing_zeros() as usize;
            let to = self.block(k);
            self.blocks.copy_within(start..start + r, to);
            self.blocks.copy_within(start + r..start + n, to + r + 1);
            self.blocks[to + r] = value;
            self.free_block(start, cap(n).trailing_zeros() as usize);
            self.nodes[base] = to as u32;
            self.touched += n as u64 + 2;
        } else {
            self.blocks.copy_within(start + r..start + n, start + r + 1);
            self.blocks[start + r] = value;
            self.touched += (n - r) as u64 + 1;
        }
        self.nodes[base + 1 + b / 32] |= 1 << (b % 32);
        for rank in &mut self.nodes[base + 2 + w + b / 32..base + 1 + 2 * w] {
            *rank += 1;
        }
        self.touched += (w - b / 32) as u64;
    }

    /// The node of `level` at `base` without its child at bit `b` (set): the later ones move
    /// down in its block, or all to a block half its size. The children left.
    fn remove(&mut self, base: usize, level: usize, b: usize) -> usize {
        let (n, w) = (self.count(base, level), MASK_WORDS[level]);
        let r = self.rank(base, level, b).unwrap();
        let start = self.nodes[base] as usize;
        self.blocks.copy_within(start + r + 1..start + n, start + r);
        self.nodes[base + 1 + b / 32] &= !(1 << (b % 32));
        for rank in &mut self.nodes[base + 2 + w + b / 32..base + 1 + 2 * w] {
            *rank -= 1;
        }
        self.touched += (n - r + w - b / 32) as u64;
        if cap(n - 1) < cap(n) {
            let to = self.block(cap(n - 1).trailing_zeros() as usize);
            self.blocks.copy_within(start..start + n - 1, to);
            self.free_block(start, cap(n).trailing_zeros() as usize);
            self.nodes[base] = to as u32;
            self.touched += n as u64;
        }
        n - 1
    }

    /// The slot of the table holding tile `t`, or the free slot where it would go.
    fn slot(&self, t: [u32; 3]) -> usize {
        let mut s = hash(t) as usize & (self.table.len() - 1);
        while self.table[s][3] != 0 && self.table[s][..3] != t {
            s = (s + 1) & (self.table.len() - 1);
        }
        s
    }

    /// Tile `t` at the node at `base`, the table twice its size first where it would hold
    /// more than half.
    fn put_tile(&mut self, t: [u32; 3], base: usize) {
        if 2 * (self.tiles + 1) > self.table.len() {
            let slots = (2 * self.table.len()).max(4);
            let old = std::mem::replace(&mut self.table, vec![[0; 4]; slots]);
            for e in old.into_iter().filter(|e| e[3] != 0) {
                let s = self.slot([e[0], e[1], e[2]]);
                self.table[s] = e;
            }
            self.touched += 4 * self.table.len() as u64;
        }
        let s = self.slot(t);
        self.table[s] = [t[0], t[1], t[2], base as u32 + 1];
        self.tiles += 1;
        self.touched += 4;
    }

    /// Tile `t` (held) gone from the table: the later slots of its run move back (deletion
    /// by backward shift).
    fn drop_tile(&mut self, t: [u32; 3]) {
        let mask = self.table.len() - 1;
        let mut hole = self.slot(t);
        let mut s = hole;
        loop {
            s = (s + 1) & mask;
            let e = self.table[s];
            if e[3] == 0 {
                break;
            }
            let home = hash([e[0], e[1], e[2]]) as usize & mask;
            if (s.wrapping_sub(home) & mask) >= (s.wrapping_sub(hole) & mask) {
                self.table[hole] = e;
                self.touched += 4;
                hole = s;
            }
        }
        self.table[hole] = [0; 4];
        self.tiles -= 1;
        self.touched += 4;
    }

    /// The nodes given `cell`'s change to `material` (it held another): descending, making
    /// the nodes it lacks, or freeing those it leaves without children.
    fn set(&mut self, cell: [i32; 3], material: u16) {
        let t = cell.map(|v| (v >> 12) as u32);
        let l = cell.map(|v| v & 4095);
        let held = (!self.table.is_empty()).then(|| self.table[self.slot(t)][3]);
        let held = held.filter(|&e| e != 0);
        let mut base = match held {
            Some(e) => e as usize - 1,
            None => {
                let base = self.node(0);
                self.put_tile(t, base);
                base
            }
        };
        if material != 0 {
            for level in 0..2 {
                let b = bit(l, level);
                base = match self.rank(base, level, b) {
                    Some(r) => self.blocks[self.nodes[base] as usize + r] as usize,
                    None => {
                        let child = self.node(level + 1);
                        self.insert(base, level, b, child as u32);
                        child
                    }
                };
            }
            match self.rank(base, 2, bit(l, 2)) {
                Some(r) => {
                    self.blocks[self.nodes[base] as usize + r] = material as u32;
                    self.touched += 1;
                }
                None => self.insert(base, 2, bit(l, 2), material as u32),
            }
            return;
        }
        let mut path = [(base, 0); 3];
        for (level, p) in path.iter_mut().enumerate() {
            *p = (base, bit(l, level));
            if level < 2 {
                let r = self.rank(base, level, p.1).unwrap();
                base = self.blocks[self.nodes[base] as usize + r] as usize;
            }
        }
        for level in (0..3).rev() {
            let (base, b) = path[level];
            if self.remove(base, level, b) > 0 {
                return;
            }
            self.free_node(base, level);
        }
        self.drop_tile(t);
    }

    /// The place of the child at `b` of the node of `level` at `base` (as its rank in the
    /// node), if its bit is set.
    fn rank(&self, base: usize, level: usize, b: usize) -> Option<usize> {
        let words = MASK_WORDS[level];
        let w = self.nodes[base + 1 + b / 32];
        (w >> (b % 32) & 1 == 1).then(|| {
            (self.nodes[base + 1 + words + b / 32] + (w & ((1u32 << (b % 32)) - 1)).count_ones()) as usize
        })
    }

    /// The leaf holding `cell` (the node's place) if there is one, and otherwise the log2 of
    /// the side of the absent region the walk met, which holds the cell.
    fn leaf(&self, cell: [i32; 3]) -> Result<usize, u32> {
        if self.table.is_empty() {
            return Err(30);
        }
        let t = cell.map(|v| (v >> 12) as u32);
        let mut s = hash(t) as usize & (self.table.len() - 1);
        let mut base = loop {
            let e = self.table[s];
            if e[3] == 0 {
                return Err(12);
            }
            if e[..3] == t {
                break e[3] as usize - 1;
            }
            s = (s + 1) & (self.table.len() - 1);
        };
        let l = cell.map(|v| v & 4095);
        for (level, &shift) in SHIFT.iter().take(2).enumerate() {
            let Some(r) = self.rank(base, level, bit(l, level)) else { return Err(shift) };
            base = self.blocks[self.nodes[base] as usize + r] as usize;
        }
        Ok(base)
    }
}

impl VoxelVolume for Vdb {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        (self.min, [0, 1, 2].map(|a| self.min[a] + self.size[a]))
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        let r = [0, 1, 2].map(|a| cell[a].wrapping_sub(self.min[a]));
        if (0..3).any(|a| r[a] < 0 || r[a] >= self.size[a]) {
            return 0;
        }
        let Ok(leaf) = self.leaf(cell) else { return 0 };
        let l = cell.map(|v| v & 4095);
        self.rank(leaf, 2, bit(l, 2)).map_or(0, |r| self.blocks[self.nodes[leaf] as usize + r] as u16)
    }
    /// No leaf-sized block the box meets inside the bounds has a set bit inside the box.
    fn empty(&self, lo: [i32; 3], hi: [i32; 3]) -> bool {
        let (blo, bhi) = self.bounds();
        let (a, b) = ([0, 1, 2].map(|i| lo[i].max(blo[i])), [0, 1, 2].map(|i| hi[i].min(bhi[i])));
        if (0..3).any(|i| b[i] <= a[i]) {
            return true;
        }
        let mut z = a[2];
        while z < b[2] {
            let mut y = a[1];
            while y < b[1] {
                let mut x = a[0];
                while x < b[0] {
                    match self.leaf([x, y, z]) {
                        Err(s) => x = ((x >> s) + 1).checked_shl(s).unwrap_or(i32::MAX),
                        Ok(leaf) => {
                            let end = [0, 1, 2].map(|i| b[i].min(([x, y, z][i] | 7) + 1));
                            for k in z..end[2] {
                                for j in y..end[1] {
                                    for i in x..end[0] {
                                        if self.rank(leaf, 2, bit([i & 4095, j & 4095, k & 4095], 2)).is_some() {
                                            return false;
                                        }
                                    }
                                }
                            }
                            x = (x | 7) + 1;
                        }
                    }
                }
                y = (y | 7) + 1;
            }
            z = (z | 7) + 1;
        }
        true
    }
}

/// The volume's functions in WGSL from the words [`Node::words`] gives. Bindings: min, size and
/// the table's slots; the table; the nodes; the blocks.
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.box: array<i32, 8>;
@group(0) @binding($bind.1) var<storage, read_write> $self.table: array<u32>;
@group(0) @binding($bind.2) var<storage, read_write> $self.nodes: array<u32>;
@group(0) @binding($bind.3) var<storage, read_write> $self.blocks: array<u32>;
fn $self.volume.bounds_min() -> vec3<i32> {
    return vec3<i32>($self.box[0], $self.box[1], $self.box[2]);
}
fn $self.volume.bounds_max() -> vec3<i32> {
    return $self.volume.bounds_min() + vec3<i32>($self.box[3], $self.box[4], $self.box[5]);
}
// The bit of the offset l in its tile among the children of a node of level 0, 1 (inner) or 2.
fn $self.bit(l: vec3<i32>, level: u32) -> u32 {
    var bits = 3u;
    var shift = 0u;
    if (level == 0u) { bits = 5u; shift = 7u; }
    if (level == 1u) { bits = 4u; shift = 3u; }
    let d = (vec3<u32>(l) >> vec3<u32>(shift)) & vec3<u32>((1u << bits) - 1u);
    return (d.z << (2u * bits)) | (d.y << bits) | d.x;
}
// The rank of bit b among the set bits of the node at base, or 0xffffffff if it is not set.
fn $self.rank(base: u32, words: u32, b: u32) -> u32 {
    let w = $self.nodes[base + 1u + b / 32u];
    if (((w >> (b % 32u)) & 1u) == 0u) { return 0xffffffffu; }
    return $self.nodes[base + 1u + words + b / 32u] + countOneBits(w & ((1u << (b % 32u)) - 1u));
}
// The leaf holding the cell: x is its node, or 0xffffffff, then y is the log2 of the side of
// the absent region that holds the cell.
fn $self.leaf(cell: vec3<i32>) -> vec2<u32> {
    let slots = u32($self.box[6]);
    if (slots == 0u) { return vec2<u32>(0xffffffffu, 30u); }
    let t = vec3<u32>(cell >> vec3<u32>(12u));
    var s = ((t.x * 73856093u) ^ (t.y * 19349663u) ^ (t.z * 83492791u)) & (slots - 1u);
    var base = 0u;
    loop {
        let e = vec4<u32>($self.table[4u * s], $self.table[4u * s + 1u], $self.table[4u * s + 2u], $self.table[4u * s + 3u]);
        if (e.w == 0u) { return vec2<u32>(0xffffffffu, 12u); }
        if (all(e.xyz == t)) { base = e.w - 1u; break; }
        s = (s + 1u) & (slots - 1u);
    }
    let l = cell & vec3<i32>(4095);
    let r0 = $self.rank(base, 1024u, $self.bit(l, 0u));
    if (r0 == 0xffffffffu) { return vec2<u32>(0xffffffffu, 7u); }
    base = $self.blocks[$self.nodes[base] + r0];
    let r1 = $self.rank(base, 128u, $self.bit(l, 1u));
    if (r1 == 0xffffffffu) { return vec2<u32>(0xffffffffu, 3u); }
    return vec2<u32>($self.blocks[$self.nodes[base] + r1], 0u);
}
fn $self.volume.material(cell: vec3<i32>) -> u32 {
    let r = cell - $self.volume.bounds_min();
    let n = vec3<i32>($self.box[3], $self.box[4], $self.box[5]);
    if (any(r < vec3<i32>(0)) || any(r >= n)) { return 0u; }
    let leaf = $self.leaf(cell).x;
    if (leaf == 0xffffffffu) { return 0u; }
    let k = $self.rank(leaf, 16u, $self.bit(cell & vec3<i32>(4095), 2u));
    if (k == 0xffffffffu) { return 0u; }
    return $self.blocks[$self.nodes[leaf] + k];
}
fn $self.volume.empty(lo: vec3<i32>, hi: vec3<i32>) -> bool {
    let a = max(lo, $self.volume.bounds_min());
    let b = min(hi, $self.volume.bounds_max());
    if (any(b <= a)) { return true; }
    for (var z = a.z; z < b.z; z = (z | 7) + 1) {
        for (var y = a.y; y < b.y; y = (y | 7) + 1) {
            var x = a.x;
            while (x < b.x) {
                let f = $self.leaf(vec3<i32>(x, y, z));
                if (f.x == 0xffffffffu) {
                    x = ((x >> f.y) + 1) << f.y;
                    continue;
                }
                let e = min(b, (vec3<i32>(x, y, z) | vec3<i32>(7)) + vec3<i32>(1));
                for (var k = z; k < e.z; k++) {
                    for (var j = y; j < e.y; j++) {
                        for (var i = x; i < e.x; i++) {
                            if ($self.rank(f.x, 16u, $self.bit(vec3<i32>(i, j, k) & vec3<i32>(4095), 2u)) != 0xffffffffu) { return false; }
                        }
                    }
                }
                x = (x | 7) + 1;
            }
        }
    }
    return true;
}
";
impl Layout for Vdb {
    type By = world_changes::Value;
    fn apply(&mut self, cell: [i32; 3], material: u16) {
        let old = self.cells.get(&cell).copied().unwrap_or(0);
        if old == material {
            return;
        }
        if material == 0 {
            self.cells.remove(&cell);
        } else {
            self.cells.insert(cell, material);
        }
        if (old == 0) != (material == 0) {
            self.extent.count(cell, old == 0);
            (self.min, self.size) = self.extent.bounds();
        }
        self.set(cell, material);
    }
    /// Made afresh where the unused words reach half of all.
    fn settle(&mut self, _: &Self::By) {
        if 2 * self.freed > self.nodes.len() + self.blocks.len() {
            self.rebuild();
        }
    }
    fn words(&self) -> Vec<Vec<u32>> {
        let s = self;
        let mut head: Vec<u32> = [s.min, s.size].concat().into_iter().map(|v| v as u32).collect();
        head.extend([s.table.len() as u32, 0]);
        vec![head, s.table.concat(), s.nodes.clone(), s.blocks.clone()]
    }
}

/// The nodes and a count of the updates that changed them.
pub type Node = Kept<Vdb>;

/// Its volume, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn volume(node: &Node) -> Arc<Vdb> {
    node.volume()
}

pub fn component() -> Component {
    kept::component::<Vdb>(
        "A hashed root over inner nodes of 32^3 and 16^3 and leaves of 8^3, with occupancy masks.",
        world_changes::port("changes").asynchronous(),
        voxel_volume::port("volume").offers("empty"),
        Update::Once,
        vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{volume}"))],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn next(s: &mut u64) -> u32 {
        *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (*s >> 33) as u32
    }

    /// The children of the nodes `cell`'s path meets (0 where absent).
    fn path(v: &Vdb, cell: [i32; 3]) -> [usize; 3] {
        let mut n = [0; 3];
        if v.table.is_empty() {
            return n;
        }
        let e = v.table[v.slot(cell.map(|c| (c >> 12) as u32))][3];
        if e == 0 {
            return n;
        }
        let (mut base, l) = (e as usize - 1, cell.map(|c| c & 4095));
        for (level, n) in n.iter_mut().enumerate() {
            *n = v.count(base, level);
            let Some(r) = v.rank(base, level, bit(l, level)) else { break };
            if level < 2 {
                base = v.blocks[v.nodes[base] as usize + r] as usize;
            }
        }
        n
    }

    /// After random batches of cells set and cleared, in boxes across zero that widen as it
    /// goes (now and then by far cells, in other tiles), the nodes kept by the changes answer
    /// every lookup, the bounds and `empty` as the cells say and as nodes made afresh; a
    /// change writes per level at most a new node, its mask's ranks and twice the children of
    /// the node it passes, and the table's slots where tiles come or go; all is made afresh
    /// in few batches.
    #[test]
    fn kept_by_the_changes_as_made_afresh() {
        let mut s = 31u64;
        for round in 0..10 {
            let mut kept = Vdb::default();
            for batch in 0..40 {
                let mut r = |m: i32| (next(&mut s) % (2 * m as u32 + 1)) as i32 - m;
                let reach = 2 + batch / 4 + round;
                let mut changes = vec![];
                for _ in 0..r(10) + 10 {
                    let far = r(30) == 30;
                    let cell = [0; 3].map(|_| if far { r(1 << 14) } else { r(reach) });
                    let material = if r(2) < 0 { 0 } else { 1 + r(2).unsigned_abs() as u16 };
                    changes.push((cell, material));
                }
                for &(cell, material) in &changes {
                    let (before, made, tiles) = (kept.touched, kept.made, kept.tiles);
                    let n = path(&kept, cell);
                    kept.apply(cell, material);
                    kept.settle(&Default::default());
                    if kept.made == made {
                        let level = |l: usize| (stride(l) + MASK_WORDS[l] + 2 * n[l] + 4) as u64;
                        let moved = kept.tiles != tiles;
                        let table = if moved { 4 * kept.table.len() as u64 + 8 } else { 0 };
                        let bound = level(0) + level(1) + level(2) + table;
                        let wrote = kept.touched - before;
                        assert!(wrote <= bound, "round {round}: {wrote} > {bound}");
                    }
                }
                let mut fresh = Vdb { cells: kept.cells.clone(), ..Vdb::default() };
                fresh.rebuild();
                let cells = || kept.cells.keys().copied();
                let lo = cells().reduce(|a, b| [0, 1, 2].map(|i| a[i].min(b[i])));
                let hi = cells().reduce(|a, b| [0, 1, 2].map(|i| a[i].max(b[i])));
                let ends = lo.zip(hi).map_or(([0; 3], [0; 3]), |(lo, hi)| (lo, hi.map(|v| v + 1)));
                assert_eq!(kept.bounds(), ends, "round {round}");
                assert_eq!(fresh.bounds(), ends, "round {round}");
                for (&c, &m) in &kept.cells {
                    assert_eq!(kept.material(c), m, "round {round}");
                }
                for z in (-reach - 1..=reach + 1).filter(|_| batch % 4 == 3) {
                    for y in -reach - 1..=reach + 1 {
                        for x in -reach - 1..=reach + 1 {
                            let m = kept.cells.get(&[x, y, z]).copied().unwrap_or(0);
                            assert_eq!(kept.material([x, y, z]), m, "round {round}");
                            assert_eq!(fresh.material([x, y, z]), m, "round {round}");
                        }
                    }
                }
                for _ in 0..20 {
                    let a = [0; 3].map(|_| r(reach + 2));
                    let b = a.map(|v| v + 1 + r(3).abs());
                    assert_eq!(kept.empty(a, b), fresh.empty(a, b), "round {round}");
                }
            }
            assert!(kept.made <= 15, "round {round}: made afresh {} times", kept.made);
        }
    }
}
