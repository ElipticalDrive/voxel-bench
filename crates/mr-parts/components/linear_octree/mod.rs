//! A storage: a linear octree, the leaves of an octree over the cube of 2^21 cells a side from
//! cell (-2^20, -2^20, -2^20) kept as an array (no pointers) sorted by the Morton code of each
//! leaf's lowest cell (the bits of the cell's offset from that corner, interleaved, 21 per
//! axis), each with its level (2^level cells a side) and its one material. Eight sibling leaves
//! of one material merge into their parent; empty space has no leaf. A leaf's cells are the
//! codes from its own to its own + 8^level, so a lookup is a binary search for the last leaf at
//! or below the cell's code. The array is a [`Gapped`] one kept by the changes: a change
//! splits the leaf holding its cell down to the cell (at most 7 L + 1 leaves for a leaf of
//! level L) and merges eight siblings of one material up as far as they go, each leaf put
//! into a gap; spread afresh only where gaps run out. Lossy by design: a cell outside the cube is
//! not held, so it states that it accepts only changes within 2^20 of the origin
//! (`geometry::NEAR_2_20`). It offers `empty` for aligned cubes up to 2^20 a side (one
//! range of codes: no leaf meets it); of any other box it cannot say.
use std::sync::Arc;

use crate::edges::{
    voxel_volume::{
        self, VoxelVolume,
        gapped::{Gapped, Slot},
        kept::{self, Extent, Kept, Layout, Update},
    },
    the_world::geometry,
};
use mr_core::Component;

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

impl Slot for Leaf {
    /// A code past every cell's, of the gaps after the last leaf.
    const END: Self = Leaf { key: u64::MAX, level: 0, material: 0 };
    fn key(&self) -> u64 {
        self.key
    }
}

/// The levels of the cube: a leaf of level [`LEVELS`] is the whole cube.
const LEVELS: u32 = 21;

#[derive(Clone, Default)]
pub struct Octree {
    /// The bounds of the cells held, kept by the changes and as the code reads them (none:
    /// zero).
    extent: Extent,
    min: [i32; 3],
    max: [i32; 3],
    leaves: Gapped<Leaf>,
}

/// The cell's offset from the cube's corner, if it lies in the cube.
fn offset(cell: [i32; 3]) -> Option<[i32; 3]> {
    let r = cell.map(|v| v.wrapping_add(HALF));
    r.iter().all(|&v| (0..2 * HALF).contains(&v)).then_some(r)
}

/// The code of the lowest cell of the leaf of `level` holding code `c`.
fn base(c: u64, level: u32) -> u64 {
    c & !((1u64 << (3 * level)) - 1)
}

impl Octree {
    /// The last leaf whose code is at or below `c`.
    fn last_at(&self, c: u64) -> Option<Leaf> {
        self.leaves.last_at(c)
    }

    /// Code `c` holding `material` (0: empty): the leaf holding it split down to it, its own
    /// leaf put, eight siblings of one material merged up as far as they go.
    fn put(&mut self, c: u64, material: u16) {
        if let Some(leaf) = self.last_at(c).filter(|l| l.holds(c) && l.level > 0) {
            self.leaves.put(leaf.key, None);
            for level in 0..leaf.level {
                let (at, size) = (base(c, level + 1), 1u64 << (3 * level));
                for key in (0..8).map(|i| at + i * size).filter(|&k| base(c, level) != k) {
                    self.leaves.put(key, Some(Leaf { key, level, ..leaf }));
                }
            }
        }
        if material == 0 {
            self.leaves.put(c, None);
            return;
        }
        self.leaves.put(c, Some(Leaf { key: c, level: 0, material }));
        for level in 0..LEVELS {
            let (at, size) = (base(c, level + 1), 1u64 << (3 * level));
            let leaf = |key| Some(Leaf { key, level, material });
            if !(0..8).map(|i| at + i * size).all(|k| self.leaves.get(k) == leaf(k)) {
                break;
            }
            for k in (1..8).map(|i| at + i * size) {
                self.leaves.put(k, None);
            }
            self.leaves.put(at, Some(Leaf { key: at, level: level + 1, material }));
        }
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

impl Layout for Octree {
    type By = geometry::Value;
    fn apply(&mut self, cell: [i32; 3], material: u16) {
        let Some(r) = offset(cell) else { return };
        let old = self.material(cell);
        if old == material {
            return;
        }
        if (old == 0) != (material == 0) {
            self.extent.count(cell, old == 0);
            (self.min, self.max) = self.extent.ends().map_or(([0; 3], [0; 3]), |(lo, hi)| (lo, hi.map(|v| v + 1)));
        }
        self.put(code(r), material);
    }
    fn words(&self) -> Vec<Vec<u32>> {
        let t = self;
        let mut head: Vec<u32> = [t.min, t.max].concat().into_iter().map(|v| v as u32).collect();
        head.extend([t.leaves.slots().len() as u32, 0]);
        let mut leaves: Vec<u32> =
            t.leaves.slots().iter().flat_map(|l| [(l.key >> 32) as u32, l.key as u32, l.level << 16 | l.material as u32]).collect();
        if leaves.is_empty() {
            leaves = vec![0; 3];
        }
        vec![head, leaves]
    }
}

/// The leaves and a count of the updates that changed them.
pub type Node = Kept<Octree>;

/// Its volume, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn volume(node: &Node) -> Arc<Octree> {
    node.volume()
}

pub fn component() -> Component {
    // It accepts only worlds inside the cube it holds.
    kept::component::<Octree>(
        "A linear octree: leaves of one material sorted by Morton code with their level, found by bisection.",
        crate::edges::the_world::port("changes").reads("geometry").asynchronous().within(geometry::NEAR_2_20, &[]),
        voxel_volume::port("volume").offers("empty"),
        Update::Once,
        vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{volume}"))],
    )
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::edges::the_world::geometry::Change;

    /// The leaves made afresh from `cells`: sorted by code, eight siblings of one material at
    /// the top merged into their parent as they come.
    fn afresh(cells: &HashMap<[i32; 3], u16>) -> Vec<Leaf> {
        let mut held: Vec<_> = cells.iter().filter_map(|(&c, &m)| Some((code(offset(c)?), m))).collect();
        held.sort_unstable();
        let mut leaves: Vec<Leaf> = vec![];
        for (key, material) in held {
            leaves.push(Leaf { key, level: 0, material });
            while let [.., first, _, _, _, _, _, _, _] = leaves[..] {
                let n = leaves.len();
                let (l, size) = (first.level, 1u64 << (3 * first.level));
                let siblings = l < LEVELS && first.key % (size << 3) == 0
                    && (0..8).all(|i| leaves[n - 8 + i] == Leaf { key: first.key + i as u64 * size, ..first });
                if !siblings {
                    break;
                }
                leaves.truncate(n - 8);
                leaves.push(Leaf { level: l + 1, ..first });
            }
        }
        leaves
    }

    /// The octree kept by `cells` set in one batch.
    fn of(cells: &HashMap<[i32; 3], u16>) -> Octree {
        let changes: Vec<_> = cells.iter().map(|(&cell, &material)| Change { cell, material }).collect();
        let mut t = Octree::default();
        kept::updated(&mut t, &Arc::new(changes));
        t
    }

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
            let mut cells = HashMap::new();
            for _ in 0..1 + next(1200) {
                let cell = [0; 3].map(|_: i32| next(32) as i32 - 16);
                let m = if round % 2 == 0 { 1 } else { next(3) as u16 + 1 };
                cells.insert(cell, m);
            }
            for _ in 0..next(4) {
                let org = [0; 3].map(|_: i32| (next(4) as i32 - 2) * 8);
                for z in 0..8 {
                    for y in 0..8 {
                        for x in 0..8 {
                            cells.insert([org[0] + x, org[1] + y, org[2] + z], 2);
                        }
                    }
                }
            }
            let t = of(&cells);
            assert_eq!(t.leaves.entries(), afresh(&cells));
            assert!(t.leaves.entries().windows(2).all(|w| w[0].key < w[1].key));
            let want = cells;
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
            Box::new(Arc::new(changes) as geometry::Value)
        };
        assert!(region.contains(&changes(&ends)));
        assert!(!region.contains(&changes(&[[hi + 1, 0, 0]])));
        assert!(!region.contains(&changes(&[[0, lo - 1, 0]])));
        let t = of(&ends.iter().enumerate().map(|(i, &c)| (c, i as u16 + 1)).collect());
        for (i, &c) in ends.iter().enumerate() {
            assert_eq!(t.material(c), i as u16 + 1, "end {i}");
            assert!(!t.empty(c, c.map(|v| v + 1)), "end {i} said empty");
        }
        assert_eq!(t.material([lo + 1, lo, lo]), 0);
        assert_eq!(t.bounds(), ([lo; 3], [hi + 1; 3]));
        assert!(t.empty([0; 3], [1 << 19; 3]));
    }

    /// Random batches of changes (cells set and cleared in a small box, and aligned cubes of
    /// one material filled or cleared, so leaves merge and split): the leaves kept by the
    /// changes are the leaves made afresh from the cells, the bounds and every material the
    /// same; one change adds or removes at most 7 L + 1 leaves (L the levels); spread afresh
    /// in few batches.
    #[test]
    fn kept_by_the_changes_as_made_afresh() {
        let mut s = 53u64;
        let (mut batches, mut remade) = (0, 0);
        for round in 0..12 {
            let mut r = |m: u32| mr_seeded::next(&mut s) % m;
            let mut kept = Octree::default();
            let mut cells = HashMap::new();
            for _ in 0..30 {
                let mut batch = HashMap::new();
                for _ in 0..r(40) {
                    let c = [0; 3].map(|_| r(16) as i32 - 8);
                    batch.insert(c, if r(3) == 0 { 0 } else { 1 + r(2) as u16 });
                }
                for _ in 0..r(3) {
                    let side = 1 << r(3);
                    let org = [0; 3].map(|_| (r(16) as i32 - 8) & -side);
                    let m = r(3) as u16;
                    for i in 0..side * side * side {
                        let d = [i % side, i / side % side, i / side / side];
                        batch.insert([0, 1, 2].map(|a| org[a] + d[a]), m);
                    }
                }
                let changes: Vec<_> =
                    batch.iter().map(|(&cell, &material)| Change { cell, material }).collect();
                let was = kept.leaves.made();
                let mut each = kept.clone();
                for c in &changes {
                    let before = each.leaves.count();
                    each.apply(c.cell, c.material);
                    let moved = each.leaves.count().abs_diff(before);
                    assert!(moved <= 7 * LEVELS as usize + 1, "round {round}");
                }
                kept::updated(&mut kept, &Arc::new(changes));
                remade += (kept.leaves.made() > was) as u32;
                batches += 1;
                batch.iter().for_each(|(&c, &m)| _ = geometry::Cells::set(&mut cells, c, m));
                assert_eq!(kept.leaves.entries(), afresh(&cells), "round {round}");
                assert_eq!(kept.leaves.count(), afresh(&cells).len(), "round {round}");
                let lo = cells.keys().copied().reduce(|a, b| [0, 1, 2].map(|i| a[i].min(b[i])));
                let hi = cells.keys().copied().reduce(|a, b| [0, 1, 2].map(|i| a[i].max(b[i])));
                let ends = lo.zip(hi).map_or(([0; 3], [0; 3]), |(lo, hi)| (lo, hi.map(|v| v + 1)));
                assert_eq!(kept.bounds(), ends, "round {round}");
                for i in 0..20 * 20 * 20 {
                    let c = [i % 20 - 10, i / 20 % 20 - 10, i / 400 - 10];
                    assert_eq!(kept.material(c), cells.get(&c).copied().unwrap_or(0), "round {round}");
                }
            }
        }
        println!("linear_octree spread afresh in {remade} of {batches} batches");
        assert!(remade * 4 < batches, "spread afresh in {remade} of {batches} batches");
    }
}
