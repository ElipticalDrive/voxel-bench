//! A storage: dense chunks of 16^3 cells (one material per cell) in a hash map by chunk
//! coordinate (a cell's coordinates divided by 16, rounded down); a chunk whose cells are all
//! empty is absent. A change touches only its own chunk (made when it is the chunk's first
//! non-empty cell, dropped when it was its last), so an update costs the changes alone; the
//! GPU's copy (an open-addressing table, at most half full, over a pool of chunks) is laid out
//! anew from the map after each update. With its type's cursor a lookup remembers the chunk it
//! found last, so lookups along a ray inside one chunk skip the hashing. It offers `empty`
//! (every chunk the box meets is absent; a box meeting a present chunk is "cannot say") and
//! the cursor.
use std::{collections::HashMap, sync::Arc};

use crate::edges::{
    voxel_volume::{self, VoxelVolume},
    world_changes::{self, Change},
};
use mr_core::{Access, Component, Cursor, CursorValue, Domain, DynNode, FnDecl, Io, Out, Read, Write};

/// Cells a chunk holds: 16 a side.
const CELLS: usize = 4096;

#[derive(Clone)]
struct Chunk {
    /// One material per cell, x fastest, then y, then z.
    cells: Vec<u16>,
    /// Its non-empty cells.
    solid: u32,
}

#[derive(Clone, Default)]
pub struct Chunks {
    map: HashMap<[i32; 3], Chunk>,
    /// A box holding every non-empty cell, loose after cells are emptied (none: zero).
    min: [i32; 3],
    max: [i32; 3],
}

/// Where the last lookup went: the chunk and `known` = 1 + its entry (1 + its place in the
/// pool, 0: absent), 0: none yet. All zero words: the start.
#[derive(Clone, Copy)]
struct At {
    chunk: [i32; 3],
    known: u32,
}

impl CursorValue for At {
    const WORDS: usize = 4;
    fn load(w: &[u32]) -> At {
        At { chunk: [w[0] as i32, w[1] as i32, w[2] as i32], known: w[3] }
    }
    fn store(self, w: &mut [u32]) {
        w[..3].copy_from_slice(&self.chunk.map(|v| v as u32));
        w[3] = self.known;
    }
}

/// A cell's place inside its chunk.
fn local(c: [i32; 3]) -> usize {
    let l = c.map(|v| (v & 15) as usize);
    (l[2] * 16 + l[1]) * 16 + l[0]
}

/// The table's slot for chunk `k` to start probing at; `room` is a power of two. The WGSL
/// `hash` is the same.
fn first_slot(k: [i32; 3], room: usize) -> usize {
    let h = (k[0] as u32).wrapping_mul(73856093) ^ (k[1] as u32).wrapping_mul(19349663) ^ (k[2] as u32).wrapping_mul(83492791);
    h as usize & (room - 1)
}

impl Chunks {
    fn apply(&mut self, ch: &Change) {
        let k = ch.cell.map(|v| v >> 4);
        if ch.material == 0 {
            let Some(chunk) = self.map.get_mut(&k) else { return };
            let old = std::mem::replace(&mut chunk.cells[local(ch.cell)], 0);
            if old != 0 {
                chunk.solid -= 1;
                if chunk.solid == 0 {
                    self.map.remove(&k);
                }
            }
            if self.map.is_empty() {
                (self.min, self.max) = ([0; 3], [0; 3]);
            }
            return;
        }
        if self.map.is_empty() {
            (self.min, self.max) = (ch.cell, ch.cell.map(|v| v + 1));
        } else {
            self.min = [0, 1, 2].map(|a| self.min[a].min(ch.cell[a]));
            self.max = [0, 1, 2].map(|a| self.max[a].max(ch.cell[a] + 1));
        }
        let chunk = self.map.entry(k).or_insert_with(|| Chunk { cells: vec![0; CELLS], solid: 0 });
        let old = std::mem::replace(&mut chunk.cells[local(ch.cell)], ch.material);
        chunk.solid += u32::from(old == 0);
    }

    fn chunk(&self, k: [i32; 3]) -> Option<&Chunk> {
        self.map.get(&k)
    }

    /// The cursor at chunk `k`, looked up anew unless it is there already.
    fn at(&self, k: [i32; 3], at: &mut Cursor) -> Option<&Chunk> {
        let c: At = at.get();
        if c.known != 0 && c.chunk == k {
            return if c.known == 1 { None } else { self.chunk(k) };
        }
        let found = self.chunk(k);
        at.put(At { chunk: k, known: 1 + u32::from(found.is_some()) });
        found
    }
}

impl VoxelVolume for Chunks {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        (self.min, self.max)
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        self.chunk(cell.map(|v| v >> 4)).map_or(0, |c| c.cells[local(cell)])
    }
    /// Every chunk the box meets inside the bounds is absent.
    fn empty(&self, lo: [i32; 3], hi: [i32; 3]) -> bool {
        let (a, b) = ([0, 1, 2].map(|i| lo[i].max(self.min[i])), [0, 1, 2].map(|i| hi[i].min(self.max[i])));
        if (0..3).any(|i| b[i] <= a[i]) {
            return true;
        }
        let (p, q) = (a.map(|v| v >> 4), b.map(|v| (v - 1) >> 4));
        (p[2]..=q[2]).all(|z| (p[1]..=q[1]).all(|y| (p[0]..=q[0]).all(|x| self.chunk([x, y, z]).is_none())))
    }
    fn material_at(&self, cell: [i32; 3], at: &mut Cursor) -> u16 {
        self.at(cell.map(|v| v >> 4), at).map_or(0, |c| c.cells[local(cell)])
    }
    /// A box meeting the bounds inside one chunk resumes from the cursor; any other is asked
    /// anew.
    fn empty_at(&self, lo: [i32; 3], hi: [i32; 3], at: &mut Cursor) -> bool {
        let k = lo.map(|v| v >> 4);
        let outside = (0..3).any(|i| hi[i].min(self.max[i]) <= lo[i].max(self.min[i]));
        if outside || (0..3).any(|i| (hi[i] - 1) >> 4 != k[i]) {
            return self.empty(lo, hi);
        }
        self.at(k, at).is_none()
    }
}

/// The volume's functions in WGSL from the words [`Node::words`] gives. Bindings: min, max,
/// room (slots, a power of two) and chunks; per slot the chunk's coordinates and 1 + its place
/// in the pool (0: a free slot); the pool, 2048 words per chunk (two materials per word, the
/// even cell in the low half).
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.head: array<i32, 8>;
@group(0) @binding($bind.1) var<storage, read_write> $self.table: array<u32>;
@group(0) @binding($bind.2) var<storage, read_write> $self.pool: array<u32>;
struct $self.volume.cursor { chunk: vec3<i32>, known: u32 }
fn $self.hash(c: vec3<i32>) -> u32 {
    let u = bitcast<vec3<u32>>(c);
    return (u.x * 73856093u) ^ (u.y * 19349663u) ^ (u.z * 83492791u);
}
// 1 + the place in the pool of chunk k, 0 if absent; the table is at most half full.
fn $self.find(k: vec3<i32>) -> u32 {
    let room = u32($self.head[6]);
    var s = $self.hash(k) & (room - 1u);
    for (var probe = 0u; probe < room; probe++) {
        let e = $self.table[4u * s + 3u];
        if (e == 0u) { return 0u; }
        if (all(bitcast<vec3<i32>>(vec3<u32>($self.table[4u * s], $self.table[4u * s + 1u], $self.table[4u * s + 2u])) == k)) {
            return e;
        }
        s = (s + 1u) & (room - 1u);
    }
    return 0u;
}
fn $self.cell(e: u32, cell: vec3<i32>) -> u32 {
    if (e == 0u) { return 0u; }
    let l = cell & vec3<i32>(15);
    let i = u32((l.z * 16 + l.y) * 16 + l.x);
    return ($self.pool[(e - 1u) * 2048u + i / 2u] >> (16u * (i & 1u))) & 0xffffu;
}
fn $self.at(k: vec3<i32>, at: ptr<function, $self.volume.cursor>) {
    if ((*at).known == 0u || any((*at).chunk != k)) {
        *at = $self.volume.cursor(k, 1u + $self.find(k));
    }
}
fn $self.volume.bounds_min() -> vec3<i32> {
    return vec3<i32>($self.head[0], $self.head[1], $self.head[2]);
}
fn $self.volume.bounds_max() -> vec3<i32> {
    return vec3<i32>($self.head[3], $self.head[4], $self.head[5]);
}
fn $self.volume.material(cell: vec3<i32>) -> u32 {
    return $self.cell($self.find(cell >> vec3<u32>(4u)), cell);
}
fn $self.volume.empty(lo: vec3<i32>, hi: vec3<i32>) -> bool {
    let a = max(lo, $self.volume.bounds_min());
    let b = min(hi, $self.volume.bounds_max());
    if (any(b <= a)) { return true; }
    let p = a >> vec3<u32>(4u);
    let q = (b - vec3<i32>(1)) >> vec3<u32>(4u);
    for (var z = p.z; z <= q.z; z++) {
        for (var y = p.y; y <= q.y; y++) {
            for (var x = p.x; x <= q.x; x++) {
                if ($self.find(vec3<i32>(x, y, z)) != 0u) { return false; }
            }
        }
    }
    return true;
}
fn $self.volume.material_at(cell: vec3<i32>, at: ptr<function, $self.volume.cursor>) -> u32 {
    $self.at(cell >> vec3<u32>(4u), at);
    return $self.cell((*at).known - 1u, cell);
}
fn $self.volume.empty_at(lo: vec3<i32>, hi: vec3<i32>, at: ptr<function, $self.volume.cursor>) -> bool {
    let k = lo >> vec3<u32>(4u);
    let outside = any(min(hi, $self.volume.bounds_max()) <= max(lo, $self.volume.bounds_min()));
    if (outside || any(((hi - vec3<i32>(1)) >> vec3<u32>(4u)) != k)) { return $self.volume.empty(lo, hi); }
    $self.at(k, at);
    return (*at).known == 1u;
}
";

/// The chunks and a count of the updates that changed them.
pub struct Node(Arc<Chunks>, u64);

/// Its volume, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn volume(node: &Node) -> Arc<Chunks> {
    node.0.clone()
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        match f {
            0 => {
                let changes: &world_changes::Value = io.input(0);
                if !changes.is_empty() {
                    let c = Arc::make_mut(&mut self.0);
                    for ch in changes.iter() {
                        c.apply(ch);
                    }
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
        let c = &self.0;
        let mut keys: Vec<_> = c.map.keys().copied().collect();
        keys.sort_unstable();
        let room = (2 * keys.len()).next_power_of_two().max(16);
        let (mut table, mut pool) = (vec![0u32; 4 * room], Vec::with_capacity(keys.len() * CELLS / 2));
        for (i, k) in keys.iter().enumerate() {
            let mut s = first_slot(*k, room);
            while table[4 * s + 3] != 0 {
                s = (s + 1) & (room - 1);
            }
            table[4 * s..4 * s + 4].copy_from_slice(&[k[0] as u32, k[1] as u32, k[2] as u32, i as u32 + 1]);
            pool.extend(c.map[k].cells.chunks(2).map(|p| p[0] as u32 | (p[1] as u32) << 16));
        }
        if pool.is_empty() {
            pool.push(0);
        }
        let head = c.min.iter().chain(&c.max).map(|&v| v as u32).chain([room as u32, keys.len() as u32]).collect();
        vec![head, table, pool]
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![world_changes::port("changes").asynchronous()],
        outputs: vec![voxel_volume::port("volume").offers("empty").offers("cursor")],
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
            "Dense 16x16x16 chunks in a hash map by chunk, empty chunks absent; lookups resume from a cursor.",
            mr_core::node_maker(|_| Box::new(Node(Arc::default(), 0))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Random changes over a few frames (cells set and emptied, ties of chunk borders and
    /// negative coordinates among them) agree with a map of the cells: every material, the
    /// bounds holding every cell, `empty` never said of a box holding a cell, and the cursor
    /// answering as the lookup without it.
    #[test]
    fn it_agrees_with_a_map_of_the_cells() {
        let mut seed = 7u32;
        let mut next = |n: u32| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed % n
        };
        let mut c = Chunks::default();
        let mut want: HashMap<[i32; 3], u16> = HashMap::new();
        for _ in 0..6 {
            for _ in 0..800 {
                let cell = [0; 3].map(|_: i32| next(80) as i32 - 40);
                let material = if next(3) == 0 { 0 } else { next(5) as u16 + 1 };
                c.apply(&Change { cell, material });
                if material == 0 { want.remove(&cell) } else { want.insert(cell, material) };
            }
            let (lo, hi) = c.bounds();
            let mut at = Cursor::default();
            for _ in 0..3000 {
                let cell = [0; 3].map(|_: i32| next(90) as i32 - 45);
                let m = want.get(&cell).copied().unwrap_or(0);
                assert_eq!(c.material(cell), m, "{cell:?}");
                assert_eq!(c.material_at(cell, &mut at), m, "{cell:?} by the cursor");
                if m != 0 {
                    assert!((0..3).all(|a| lo[a] <= cell[a] && cell[a] < hi[a]), "{cell:?} outside");
                }
                let side = [0; 3].map(|_: i32| next(20) as i32 + 1);
                let top = [0, 1, 2].map(|a| cell[a] + side[a]);
                let holds = want.keys().any(|k| (0..3).all(|a| cell[a] <= k[a] && k[a] < top[a]));
                assert!(!(holds && c.empty(cell, top)), "{cell:?}..{top:?} said empty");
                assert_eq!(c.empty_at(cell, top, &mut at), c.empty(cell, top), "{cell:?}..{top:?} by the cursor");
            }
        }
        assert!(c.empty([200; 3], [216; 3]));
    }
}
