//! A storage: a linear octree, the leaves of an octree over the cube of 2^21 cells a side from
//! cell (-2^20, -2^20, -2^20) kept as an array (no pointers) sorted by the Morton code of each
//! leaf's lowest cell (the bits of the cell's offset from that corner, interleaved, 21 per
//! axis), each with its level (2^level cells a side) and its one material. Eight sibling leaves
//! of one material merge into their parent; empty space has no leaf. A leaf's cells are the
//! codes from its own to its own + 8^level, so a lookup is a binary search for the last leaf at
//! or below the cell's code. The array is made afresh after each update (sorting the cells,
//! O(n log n) for n cells, however few changed). Lossy by design: a cell outside the cube is
//! not held, so it states that it accepts only changes within 2^20 of the origin
//! (`world_changes::NEAR_2_20`). It offers `empty` for aligned cubes up to 2^20 a side (one
//! range of codes: no leaf meets it); of any other box it cannot say.
use std::{collections::HashMap, sync::Arc};

use crate::edges::{
    voxel_volume::{self, VoxelVolume},
    world_changes,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

/// The corner's distance from the origin along each axis; the cube is twice as wide.
const HALF: i32 = 1 << 20;

/// The Morton code of an offset: bit b of axis a at bit 3 b + a.
fn code(r: [i32; 3]) -> u64 {
    (0..21).fold(0, |c, b| (0..3).fold(c, |c, a| c | (((r[a] >> b) as u64 & 1) << (3 * b + a))))
}

/// A leaf: the code of its lowest cell, its level and material.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Leaf {
    key: u64,
    level: u32,
    material: u16,
}

impl Leaf {
    fn holds(&self, c: u64) -> bool {
        (c ^ self.key) >> (3 * self.level) == 0
    }
}

#[derive(Clone, Default)]
pub struct Octree {
    /// Every non-empty cell (what the leaves are made from).
    cells: HashMap<[i32; 3], u16>,
    /// The bounds of the cells held (none: zero).
    min: [i32; 3],
    max: [i32; 3],
    leaves: Vec<Leaf>,
}

/// The cell's offset from the cube's corner, if it lies in the cube.
fn offset(cell: [i32; 3]) -> Option<[i32; 3]> {
    let r = cell.map(|v| v.wrapping_add(HALF));
    r.iter().all(|&v| (0..2 * HALF).contains(&v)).then_some(r)
}

impl Octree {
    /// The leaves made afresh from the cells.
    fn rebuild(&mut self) {
        let mut held: Vec<_> = self.cells.iter().filter(|(c, _)| offset(**c).is_some()).map(|(&c, &m)| (c, m)).collect();
        let lo = held.iter().map(|c| c.0).reduce(|a, b| [0, 1, 2].map(|i| a[i].min(b[i])));
        let hi = held.iter().map(|c| c.0).reduce(|a, b| [0, 1, 2].map(|i| a[i].max(b[i])));
        (self.min, self.max) = match (lo, hi) {
            (Some(lo), Some(hi)) => (lo, hi.map(|v| v + 1)),
            _ => ([0; 3], [0; 3]),
        };
        held.sort_unstable_by_key(|&(c, _)| code(offset(c).unwrap()));
        self.leaves.clear();
        for (c, m) in held {
            self.leaves.push(Leaf { key: code(offset(c).unwrap()), level: 0, material: m });
            // Eight siblings of one material at the top, in order: their parent instead.
            while let [.., first, _, _, _, _, _, _, _] = self.leaves[..] {
                let n = self.leaves.len();
                let (l, size) = (first.level, 1u64 << (3 * first.level));
                let siblings = l < 21 && first.key % (size << 3) == 0
                    && (0..8).all(|i| self.leaves[n - 8 + i] == Leaf { key: first.key + i as u64 * size, ..first });
                if !siblings {
                    break;
                }
                self.leaves.truncate(n - 8);
                self.leaves.push(Leaf { level: l + 1, ..first });
            }
        }
    }

    /// The last leaf whose code is at or below `c`.
    fn last_at(&self, c: u64) -> Option<&Leaf> {
        let i = self.leaves.partition_point(|l| l.key <= c);
        i.checked_sub(1).map(|i| &self.leaves[i])
    }
}

impl VoxelVolume for Octree {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        (self.min, self.max)
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        let Some(r) = offset(cell) else { return 0 };
        let c = code(r);
        self.last_at(c).filter(|l| l.holds(c)).map_or(0, |l| l.material)
    }
    /// An aligned cube up to 2^20 a side: no leaf meets its codes (the last leaf below their
    /// end lies inside them or holds their start). Any other box: cannot say, unless it misses
    /// the bounds.
    fn empty(&self, lo: [i32; 3], hi: [i32; 3]) -> bool {
        if (0..3).any(|i| hi[i].min(self.max[i]) <= lo[i].max(self.min[i])) {
            return true;
        }
        let side = hi[0] as i64 - lo[0] as i64;
        let cube = (0..3).all(|i| hi[i] as i64 - lo[i] as i64 == side) && side > 0 && side <= HALF as i64;
        let (Some(r), true) = (offset(lo), cube && (side & (side - 1)) == 0) else { return false };
        if r.iter().any(|&v| v as i64 & (side - 1) != 0) {
            return false;
        }
        let (start, k) = (code(r), side.trailing_zeros());
        match self.last_at(start + (1u64 << (3 * k)) - 1) {
            None => true,
            Some(l) => l.key < start && !l.holds(start),
        }
    }
}

/// The volume's functions in WGSL from the words [`Node::words`] gives. Bindings: min, max and
/// the number of leaves; per leaf its code (high word, low word) and its level (high half) and
/// material (low half).
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.head: array<i32, 8>;
@group(0) @binding($bind.1) var<storage, read_write> $self.leaves: array<u32>;
fn $self.code(r: vec3<u32>) -> vec2<u32> {
    var c = vec2<u32>(0u);
    for (var b = 0u; b < 21u; b++) {
        for (var a = 0u; a < 3u; a++) {
            let bit = (r[a] >> b) & 1u;
            let at = 3u * b + a;
            if (at < 32u) { c.y |= bit << at; } else { c.x |= bit << (at - 32u); }
        }
    }
    return c;
}
// Whether code a is at or below code b (high word, low word).
fn $self.le(a: vec2<u32>, b: vec2<u32>) -> bool {
    return a.x < b.x || (a.x == b.x && a.y <= b.y);
}
fn $self.key(i: u32) -> vec2<u32> {
    return vec2<u32>($self.leaves[3u * i], $self.leaves[3u * i + 1u]);
}
// Whether leaf i holds code c: they agree above the leaf's 3 level bits.
fn $self.holds(i: u32, c: vec2<u32>) -> bool {
    let x = $self.key(i) ^ c;
    let s = 3u * ($self.leaves[3u * i + 2u] >> 16u);
    if (s >= 32u) { return (x.x >> (s - 32u)) == 0u; }
    return x.x == 0u && (x.y >> s) == 0u;
}
// 1 + the last leaf whose code is at or below c, 0 if none.
fn $self.last_at(c: vec2<u32>) -> u32 {
    var a = 0u;
    var b = u32($self.head[6]);
    while (a < b) {
        let m = (a + b) / 2u;
        if ($self.le($self.key(m), c)) { a = m + 1u; } else { b = m; }
    }
    return a;
}
fn $self.offset(cell: vec3<i32>) -> vec3<u32> {
    return bitcast<vec3<u32>>(cell) + vec3<u32>(1048576u);
}
fn $self.volume.bounds_min() -> vec3<i32> {
    return vec3<i32>($self.head[0], $self.head[1], $self.head[2]);
}
fn $self.volume.bounds_max() -> vec3<i32> {
    return vec3<i32>($self.head[3], $self.head[4], $self.head[5]);
}
fn $self.volume.material(cell: vec3<i32>) -> u32 {
    let r = $self.offset(cell);
    if (any(r >= vec3<u32>(2097152u))) { return 0u; }
    let c = $self.code(r);
    let i = $self.last_at(c);
    if (i == 0u || !$self.holds(i - 1u, c)) { return 0u; }
    return $self.leaves[3u * (i - 1u) + 2u] & 0xffffu;
}
fn $self.volume.empty(lo: vec3<i32>, hi: vec3<i32>) -> bool {
    if (any(min(hi, $self.volume.bounds_max()) <= max(lo, $self.volume.bounds_min()))) { return true; }
    let side = hi.x - lo.x;
    if (any(hi - lo != vec3<i32>(side)) || side <= 0 || side > 1048576 || (side & (side - 1)) != 0) { return false; }
    let r = $self.offset(lo);
    if (any(r >= vec3<u32>(2097152u)) || any((r & vec3<u32>(u32(side - 1))) != vec3<u32>(0u))) { return false; }
    let start = $self.code(r);
    // The cube's last code: its start with the low 3 k bits set.
    let bits = 3u * countTrailingZeros(u32(side));
    var last = start;
    if (bits >= 32u) {
        last = vec2<u32>(start.x | ((1u << (bits - 32u)) - 1u), 0xffffffffu);
    } else {
        last.y = start.y | ((1u << bits) - 1u);
    }
    let i = $self.last_at(last);
    if (i == 0u) { return true; }
    return !$self.le(start, $self.key(i - 1u)) && !$self.holds(i - 1u, start);
}
";

/// The leaves and a count of the updates that changed them.
pub struct Node(Arc<Octree>, u64);

/// Its volume, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn volume(node: &Node) -> Arc<Octree> {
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
        let mut head: Vec<u32> = [t.min, t.max].concat().into_iter().map(|v| v as u32).collect();
        head.extend([t.leaves.len() as u32, 0]);
        let mut leaves: Vec<u32> =
            t.leaves.iter().flat_map(|l| [(l.key >> 32) as u32, l.key as u32, l.level << 16 | l.material as u32]).collect();
        if leaves.is_empty() {
            leaves = vec![0; 3];
        }
        vec![head, leaves]
    }
}

pub fn component() -> Component {
    Component {
        // It accepts only worlds inside the cube it holds.
        inputs: vec![
            world_changes::port("changes").asynchronous().within(world_changes::NEAR_2_20, &[]),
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
            "A linear octree: leaves of one material sorted by Morton code with their level, found by bisection.",
            mr_core::node_maker(|_| Box::new(Node(Arc::default(), 0))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::world_changes::Change;

    /// Random worlds (solid blocks of one material that merge, scattered cells, ties) agree
    /// with a map of the cells: every material, the bounds holding every cell, and `empty`
    /// exact for aligned cubes, never wrong for other boxes.
    #[test]
    fn it_agrees_with_a_map_of_the_cells() {
        let mut seed = 3u32;
        let mut next = |n: u32| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed % n
        };
        for round in 0..8 {
            let mut t = Octree::default();
            for _ in 0..1 + next(1200) {
                let cell = [0; 3].map(|_: i32| next(32) as i32 - 16);
                let m = if round % 2 == 0 { 1 } else { next(3) as u16 + 1 };
                t.cells.insert(cell, m);
            }
            for _ in 0..next(4) {
                let org = [0; 3].map(|_: i32| (next(4) as i32 - 2) * 8);
                for z in 0..8 {
                    for y in 0..8 {
                        for x in 0..8 {
                            t.cells.insert([org[0] + x, org[1] + y, org[2] + z], 2);
                        }
                    }
                }
            }
            t.rebuild();
            assert!(t.leaves.windows(2).all(|w| w[0].key < w[1].key));
            let want = t.cells.clone();
            let (lo, hi) = t.bounds();
            for _ in 0..3000 {
                let cell = [0; 3].map(|_: i32| next(40) as i32 - 20);
                let m = want.get(&cell).copied().unwrap_or(0);
                assert_eq!(t.material(cell), m, "{cell:?}");
                if m != 0 {
                    assert!((0..3).all(|a| lo[a] <= cell[a] && cell[a] < hi[a]), "{cell:?} outside");
                }
                let side = 1 << next(5);
                let c = cell.map(|v| v & -side);
                let top = c.map(|v| v + side);
                let holds = want.keys().any(|k| (0..3).all(|a| c[a] <= k[a] && k[a] < top[a]));
                assert_eq!(t.empty(c, top), !holds, "{c:?}..{top:?}");
                let odd = [0, 1, 2].map(|a| cell[a] + 1 + next(5) as i32);
                let holds = want.keys().any(|k| (0..3).all(|a| cell[a] <= k[a] && k[a] < odd[a]));
                assert!(!(holds && t.empty(cell, odd)), "{cell:?}..{odd:?} said empty");
            }
        }
    }

    /// At the bound of the region its input states: cells at both ends of it are held, a cell
    /// one past either end lies outside it.
    #[test]
    fn it_holds_the_ends_of_its_region() {
        let region = component().inputs[0].within[0].region;
        let (lo, hi) = (-(1 << 20), (1 << 20) - 1);
        let ends = [[lo; 3], [hi; 3], [lo, hi, lo], [hi, lo, 0]];
        let changes = |cells: &[[i32; 3]]| -> mr_core::Value {
            let changes: Vec<_> = cells.iter().map(|&cell| Change { cell, material: 1 }).collect();
            Box::new(Arc::new(changes) as world_changes::Value)
        };
        assert!(region.contains(&changes(&ends)));
        assert!(!region.contains(&changes(&[[hi + 1, 0, 0]])));
        assert!(!region.contains(&changes(&[[0, lo - 1, 0]])));
        let mut t = Octree::default();
        t.cells.extend(ends.iter().enumerate().map(|(i, &c)| (c, i as u16 + 1)));
        t.rebuild();
        for (i, &c) in ends.iter().enumerate() {
            assert_eq!(t.material(c), i as u16 + 1, "end {i}");
            assert!(!t.empty(c, c.map(|v| v + 1)), "end {i} said empty");
        }
        assert_eq!(t.material([lo + 1, lo, lo]), 0);
        assert_eq!(t.bounds(), ([lo; 3], [hi + 1; 3]));
        assert!(t.empty([0; 3], [1 << 19; 3]));
    }
}
