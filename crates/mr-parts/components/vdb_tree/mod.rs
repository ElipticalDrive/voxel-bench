//! A storage: a hashed root over a tree of three levels. The root's table (open addressing,
//! linear probing) maps a tile of 4096 cells a side (a cell's coordinates shifted down 12) to
//! an inner node of 32^3 children; each child is an inner node of 16^3 children (128 cells a
//! side), each of which is a leaf of 8^3 cells (8 a side). Every node holds an occupancy mask
//! (one bit per child or cell, x fastest, then y, then z), per mask word the number of set bits
//! before it, and where its set children start: children are packed in order of bit, so a
//! child's place is the start plus the bits set below its own. A leaf's children are materials.
//! It offers `empty` (walking the leaf-sized blocks the box meets, skipping the absent
//! regions of a row at once).
use std::{collections::HashMap, sync::Arc};

use crate::edges::{
    voxel_volume::{self, VoxelVolume},
    world_changes,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

/// A cell's offset in its tile and material.
type Held = ([i32; 3], u16);

/// Per level (two inner, the leaf): the bits (log2) of a child's digit per axis, the shift of
/// a cell's offset to that digit, and the words of the node's mask.
const BITS: [u32; 3] = [5, 4, 3];
const SHIFT: [u32; 3] = [7, 3, 0];
const MASK_WORDS: [usize; 3] = [1024, 128, 16];

/// The words of a node of `level`: start, the mask, the ranks.
const fn stride(level: usize) -> usize {
    1 + 2 * MASK_WORDS[level]
}

#[derive(Clone, Default)]
pub struct Vdb {
    /// Every non-empty cell (what the nodes are made from).
    cells: HashMap<[i32; 3], u16>,
    /// The bounds of the cells: lowest cell and cells a side (none: zero).
    min: [i32; 3],
    size: [i32; 3],
    /// The root's table: per slot the tile's coordinates and its node's place plus one (0:
    /// the slot is free); a power of two slots, or none.
    table: Vec<[u32; 4]>,
    /// The nodes, each: start, mask words, rank words.
    nodes: Vec<u32>,
    /// The leaves' materials, in order of leaf and bit.
    mats: Vec<u32>,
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
    /// The nodes made afresh from the cells.
    fn rebuild(&mut self) {
        let lo = self.cells.keys().copied().reduce(|a, b| [0, 1, 2].map(|i| a[i].min(b[i])));
        let hi = self.cells.keys().copied().reduce(|a, b| [0, 1, 2].map(|i| a[i].max(b[i])));
        let (Some(lo), Some(hi)) = (lo, hi) else {
            (self.min, self.size) = ([0; 3], [0; 3]);
            (self.table, self.nodes, self.mats) = (vec![], vec![], vec![]);
            return;
        };
        self.min = lo;
        self.size = [0, 1, 2].map(|i| hi[i] - lo[i] + 1);
        let mut tiles: HashMap<[i32; 3], Vec<Held>> = HashMap::new();
        for (c, &m) in &self.cells {
            tiles.entry(c.map(|v| v >> 12)).or_default().push((c.map(|v| v & 4095), m));
        }
        (self.nodes, self.mats) = (vec![], vec![]);
        let slots = (2 * tiles.len()).next_power_of_two().max(4);
        self.table = vec![[0; 4]; slots];
        for (t, cells) in tiles {
            let base = self.nodes.len();
            self.nodes.resize(base + stride(0), 0);
            self.fill(base, 0, &cells);
            let t = t.map(|v| v as u32);
            let mut s = hash(t) as usize & (slots - 1);
            while self.table[s][3] != 0 {
                s = (s + 1) & (slots - 1);
            }
            self.table[s] = [t[0], t[1], t[2], base as u32 + 1];
        }
    }

    /// The node of `level` at `base` (already reserved), made from `cells` (offsets in the tile).
    fn fill(&mut self, base: usize, level: usize, cells: &[Held]) {
        let mut groups: std::collections::BTreeMap<usize, Vec<Held>> = Default::default();
        for &c in cells {
            groups.entry(bit(c.0, level)).or_default().push(c);
        }
        let words = MASK_WORDS[level];
        for &b in groups.keys() {
            self.nodes[base + 1 + b / 32] |= 1 << (b % 32);
        }
        let mut before = 0;
        for w in 0..words {
            self.nodes[base + 1 + words + w] = before;
            before += self.nodes[base + 1 + w].count_ones();
        }
        if level == 2 {
            self.nodes[base] = self.mats.len() as u32;
            self.mats.extend(groups.values().map(|g| g[0].1 as u32));
            return;
        }
        let start = self.nodes.len();
        self.nodes[base] = start as u32;
        self.nodes.resize(start + groups.len() * stride(level + 1), 0);
        for (rank, g) in groups.values().enumerate() {
            self.fill(start + rank * stride(level + 1), level + 1, g);
        }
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
            base = self.nodes[base] as usize + r * stride(level + 1);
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
        self.rank(leaf, 2, bit(l, 2)).map_or(0, |r| self.mats[self.nodes[leaf] as usize + r] as u16)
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
/// the table's slots; the table; the nodes; the materials.
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.box: array<i32, 8>;
@group(0) @binding($bind.1) var<storage, read_write> $self.table: array<u32>;
@group(0) @binding($bind.2) var<storage, read_write> $self.nodes: array<u32>;
@group(0) @binding($bind.3) var<storage, read_write> $self.mats: array<u32>;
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
    base = $self.nodes[base] + r0 * 257u;
    let r1 = $self.rank(base, 128u, $self.bit(l, 1u));
    if (r1 == 0xffffffffu) { return vec2<u32>(0xffffffffu, 3u); }
    return vec2<u32>($self.nodes[base] + r1 * 33u, 0u);
}
fn $self.volume.material(cell: vec3<i32>) -> u32 {
    let r = cell - $self.volume.bounds_min();
    let n = vec3<i32>($self.box[3], $self.box[4], $self.box[5]);
    if (any(r < vec3<i32>(0)) || any(r >= n)) { return 0u; }
    let leaf = $self.leaf(cell).x;
    if (leaf == 0xffffffffu) { return 0u; }
    let k = $self.rank(leaf, 16u, $self.bit(cell & vec3<i32>(4095), 2u));
    if (k == 0xffffffffu) { return 0u; }
    return $self.mats[$self.nodes[leaf] + k];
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
/// The nodes and a count of the updates that changed them.
pub struct Node(Arc<Vdb>, u64);

/// Its volume, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn volume(node: &Node) -> Arc<Vdb> {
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
        head.extend([s.table.len() as u32, 0]);
        vec![head, s.table.concat(), s.nodes.clone(), s.mats.clone()]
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
            "A hashed root over inner nodes of 32^3 and 16^3 and leaves of 8^3, with occupancy masks.",
            mr_core::node_maker(|_| Box::new(Node(Arc::default(), 0))),
        )
    }
}
