//! A storage in two levels: a top grid over the bricks (aligned cubes of 8 cells a side) the
//! bounds touch, each entry empty or naming a brick in a pool; a brick is a 512-bit occupancy
//! mask (one bit per cell, x fastest, then y, then z) followed by the materials of its set
//! cells only, in order of bit, two to a word: a cell's material is found by its rank (the bits
//! set below its own, by popcount). A change touches only its brick's mask and materials (the
//! materials after it shift by one when a cell is set or emptied), so an update costs the
//! changes alone; the top grid and pool (the GPU's copy) are laid out anew after each update,
//! the top grid growing with the bounds' volume / 512. It offers `empty`, exact, from the
//! masks (the bits of the box's rows in each brick it meets).
use std::{collections::HashMap, sync::Arc};

use crate::edges::{
    voxel_volume::{self, VoxelVolume},
    world_changes::{self, Change},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

#[derive(Clone, Default)]
struct Brick {
    mask: [u32; 16],
    /// The materials of the set cells, in order of bit.
    materials: Vec<u16>,
}

/// A cell's bit inside its brick.
fn local(c: [i32; 3]) -> usize {
    let l = c.map(|v| (v & 7) as usize);
    (l[2] * 8 + l[1]) * 8 + l[0]
}

impl Brick {
    /// The bits set below bit `l`, and whether `l` is set.
    fn rank(&self, l: usize) -> (usize, bool) {
        let (w, b) = (l >> 5, l & 31);
        let below: u32 = self.mask[..w].iter().map(|m| m.count_ones()).sum();
        ((below + (self.mask[w] & ((1u32 << b) - 1)).count_ones()) as usize, self.mask[w] >> b & 1 == 1)
    }

    fn material(&self, cell: [i32; 3]) -> u16 {
        let (r, set) = self.rank(local(cell));
        if set { self.materials[r] } else { 0 }
    }

    /// Whether no cell of the box `a..b` (local coordinates, 0..=8) is set.
    fn clear(&self, a: [i32; 3], b: [i32; 3]) -> bool {
        let row = (0xffu32 >> (8 - (b[0] - a[0]))) << a[0];
        (a[2]..b[2]).all(|z| (a[1]..b[1]).all(|y| {
            let r = (z * 8 + y) as usize;
            self.mask[r >> 2] >> ((r & 3) * 8) & row == 0
        }))
    }
}

#[derive(Clone, Default)]
pub struct Bricks {
    map: HashMap<[i32; 3], Brick>,
    /// A box holding every non-empty cell, loose after cells are emptied (none: zero).
    min: [i32; 3],
    max: [i32; 3],
}

impl Bricks {
    fn apply(&mut self, ch: &Change) {
        let k = ch.cell.map(|v| v >> 3);
        let l = local(ch.cell);
        if ch.material == 0 {
            let Some(b) = self.map.get_mut(&k) else { return };
            let (r, set) = b.rank(l);
            if set {
                b.materials.remove(r);
                b.mask[l >> 5] &= !(1 << (l & 31));
                if b.materials.is_empty() {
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
        let b = self.map.entry(k).or_default();
        let (r, set) = b.rank(l);
        if set {
            b.materials[r] = ch.material;
        } else {
            b.materials.insert(r, ch.material);
            b.mask[l >> 5] |= 1 << (l & 31);
        }
    }
}

impl VoxelVolume for Bricks {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        (self.min, self.max)
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        self.map.get(&cell.map(|v| v >> 3)).map_or(0, |b| b.material(cell))
    }
    /// Every brick the box meets inside the bounds is absent or has no bit set in the box.
    fn empty(&self, lo: [i32; 3], hi: [i32; 3]) -> bool {
        let (a, b) = ([0, 1, 2].map(|i| lo[i].max(self.min[i])), [0, 1, 2].map(|i| hi[i].min(self.max[i])));
        if (0..3).any(|i| b[i] <= a[i]) {
            return true;
        }
        let (p, q) = (a.map(|v| v >> 3), b.map(|v| (v - 1) >> 3));
        (p[2]..=q[2]).all(|z| (p[1]..=q[1]).all(|y| (p[0]..=q[0]).all(|x| {
            let k = [x, y, z];
            self.map.get(&k).is_none_or(|br| {
                let org = k.map(|v| v << 3);
                br.clear([0, 1, 2].map(|i| (a[i] - org[i]).max(0)), [0, 1, 2].map(|i| (b[i] - org[i]).min(8)))
            })
        })))
    }
}

/// The volume's functions in WGSL from the words [`Node::words`] gives. Bindings: min, max,
/// the lowest brick and the bricks a side; per brick of the top grid, row by row, 0 if empty,
/// else 1 + where it starts in the pool; the pool: per brick its 16 mask words, then its
/// materials, two to a word (the even rank in the low half).
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.head: array<i32, 12>;
@group(0) @binding($bind.1) var<storage, read_write> $self.top: array<u32>;
@group(0) @binding($bind.2) var<storage, read_write> $self.pool: array<u32>;
fn $self.entry(k: vec3<i32>) -> u32 {
    let r = k - vec3<i32>($self.head[6], $self.head[7], $self.head[8]);
    let n = vec3<i32>($self.head[9], $self.head[10], $self.head[11]);
    if (any(r < vec3<i32>(0)) || any(r >= n)) { return 0u; }
    return $self.top[u32((r.z * n.y + r.y) * n.x + r.x)];
}
// Whether no cell of the box a..b (local coordinates, 0..=8) of the brick at e is set.
fn $self.clear(e: u32, a: vec3<i32>, b: vec3<i32>) -> bool {
    let row = (0xffu >> u32(8 - (b.x - a.x))) << u32(a.x);
    for (var z = a.z; z < b.z; z++) {
        for (var y = a.y; y < b.y; y++) {
            let r = u32(z * 8 + y);
            if ((($self.pool[e - 1u + (r >> 2u)] >> ((r & 3u) * 8u)) & row) != 0u) { return false; }
        }
    }
    return true;
}
fn $self.volume.bounds_min() -> vec3<i32> {
    return vec3<i32>($self.head[0], $self.head[1], $self.head[2]);
}
fn $self.volume.bounds_max() -> vec3<i32> {
    return vec3<i32>($self.head[3], $self.head[4], $self.head[5]);
}
fn $self.volume.material(cell: vec3<i32>) -> u32 {
    let e = $self.entry(cell >> vec3<u32>(3u));
    if (e == 0u) { return 0u; }
    let l = cell & vec3<i32>(7);
    let i = u32((l.z * 8 + l.y) * 8 + l.x);
    let w = i >> 5u;
    let m = $self.pool[e - 1u + w];
    if (((m >> (i & 31u)) & 1u) == 0u) { return 0u; }
    var r = countOneBits(m & ((1u << (i & 31u)) - 1u));
    for (var j = 0u; j < w; j++) { r += countOneBits($self.pool[e - 1u + j]); }
    return ($self.pool[e - 1u + 16u + r / 2u] >> (16u * (r & 1u))) & 0xffffu;
}
fn $self.volume.empty(lo: vec3<i32>, hi: vec3<i32>) -> bool {
    let a = max(lo, $self.volume.bounds_min());
    let b = min(hi, $self.volume.bounds_max());
    if (any(b <= a)) { return true; }
    let p = a >> vec3<u32>(3u);
    let q = (b - vec3<i32>(1)) >> vec3<u32>(3u);
    for (var z = p.z; z <= q.z; z++) {
        for (var y = p.y; y <= q.y; y++) {
            for (var x = p.x; x <= q.x; x++) {
                let k = vec3<i32>(x, y, z);
                let e = $self.entry(k);
                let org = k << vec3<u32>(3u);
                if (e != 0u && !$self.clear(e, max(a - org, vec3<i32>(0)), min(b - org, vec3<i32>(8)))) {
                    return false;
                }
            }
        }
    }
    return true;
}
";

/// The bricks and a count of the updates that changed them.
pub struct Node(Arc<Bricks>, u64);

/// Its volume, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn volume(node: &Node) -> Arc<Bricks> {
    node.0.clone()
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        match f {
            0 => {
                let changes: &world_changes::Value = io.input(0);
                if !changes.is_empty() {
                    let b = Arc::make_mut(&mut self.0);
                    for ch in changes.iter() {
                        b.apply(ch);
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
        let b = &self.0;
        let (bmin, bsize) = if b.map.is_empty() {
            ([0; 3], [0; 3])
        } else {
            let bmin = b.min.map(|v| v >> 3);
            (bmin, [0, 1, 2].map(|i| ((b.max[i] - 1) >> 3) - bmin[i] + 1))
        };
        let mut top = vec![0u32; (bsize[0] * bsize[1] * bsize[2]).max(1) as usize];
        let mut keys: Vec<_> = b.map.keys().copied().collect();
        keys.sort_unstable();
        let mut pool = vec![];
        for k in keys {
            let r = [0, 1, 2].map(|i| k[i] - bmin[i]);
            top[((r[2] * bsize[1] + r[1]) * bsize[0] + r[0]) as usize] = pool.len() as u32 + 1;
            let br = &b.map[&k];
            pool.extend(br.mask);
            pool.extend(br.materials.chunks(2).map(|p| p[0] as u32 | p.get(1).map_or(0, |&m| (m as u32) << 16)));
        }
        if pool.is_empty() {
            pool.push(0);
        }
        let head = [b.min, b.max, bmin, bsize].concat().into_iter().map(|v| v as u32).collect();
        vec![head, top, pool]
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
            "A top grid of 8x8x8 bricks, each a 512-bit occupancy mask and the materials of its set cells, found by rank.",
            mr_core::node_maker(|_| Box::new(Node(Arc::default(), 0))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Random changes over a few frames (cells set and emptied, brick borders and negative
    /// coordinates among them) agree with a map of the cells: every material, the bounds
    /// holding every cell, and `empty` exact (said of a box if and only if it holds no cell).
    #[test]
    fn it_agrees_with_a_map_of_the_cells() {
        let mut seed = 11u32;
        let mut next = |n: u32| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed % n
        };
        let mut b = Bricks::default();
        let mut want: HashMap<[i32; 3], u16> = HashMap::new();
        for _ in 0..6 {
            for _ in 0..600 {
                let cell = [0; 3].map(|_: i32| next(40) as i32 - 20);
                let material = if next(3) == 0 { 0 } else { next(300) as u16 + 1 };
                b.apply(&Change { cell, material });
                if material == 0 { want.remove(&cell) } else { want.insert(cell, material) };
            }
            let (lo, hi) = b.bounds();
            for _ in 0..3000 {
                let cell = [0; 3].map(|_: i32| next(50) as i32 - 25);
                let m = want.get(&cell).copied().unwrap_or(0);
                assert_eq!(b.material(cell), m, "{cell:?}");
                if m != 0 {
                    assert!((0..3).all(|a| lo[a] <= cell[a] && cell[a] < hi[a]), "{cell:?} outside");
                }
                let side = [0; 3].map(|_: i32| next(12) as i32 + 1);
                let top = [0, 1, 2].map(|a| cell[a] + side[a]);
                let holds = want.keys().any(|k| (0..3).all(|a| cell[a] <= k[a] && k[a] < top[a]));
                assert_eq!(b.empty(cell, top), !holds, "{cell:?}..{top:?}");
            }
        }
    }
}
