//! A storage: the non-empty cells in two cuckoo hash tables (Pagh and Rodler, 2001; on the
//! GPU Alcantara et al., 2009): every cell lies in one of two slots, one per hash function,
//! so a lookup reads at most two slots. Holds full cells: no region, not lossy.
//!
//! It is kept by the changes alone: a cleared or changed cell rewrites its slot, a new one is
//! placed by a cuckoo walk. All is made afresh when no cell is left, when a walk finds no
//! place in time or when a new cell would fill the tables past half.
use std::{collections::HashMap, sync::Arc};

use crate::edges::{
    voxel_volume::{
        self, VoxelVolume,
        kept::{self, Extent, Kept, Layout, Update},
    },
    world_changes,
};
use mr_core::Component;

const MULTIPLIERS: [u32; 3] = [73_856_093, 19_349_663, 83_492_791];
const SEEDS: [u32; 2] = [0x5bd1_e995, 0x27d4_eb2f];
const FINAL: u32 = 0x9E37_79B1;

/// Hash function `i` (the card's, with its mixing chained) of a cell for tables of `m` slots (a power of two) and `seed`: its top
/// log2(m) bits (0 when m = 1).
fn hash(i: usize, c: [i32; 3], m: usize, seed: u32) -> usize {
    // Chained, not the plain xor of three products: that gives one value to many cells of a
    // small grid, and no table can part two cells of equal hash values.
    let x = (0..3).fold(SEEDS[i].wrapping_add(seed), |h, a| {
        let h = (h ^ c[a] as u32).wrapping_mul(MULTIPLIERS[a]);
        h ^ (h >> 15)
    });
    let h = x.wrapping_mul(FINAL);
    let bits = m.trailing_zeros();
    if bits == 0 { 0 } else { (h >> (32 - bits)) as usize }
}

#[derive(Clone, Default)]
pub struct Cells {
    /// Every non-empty cell (what the tables are made from).
    cells: HashMap<[i32; 3], u16>,
    /// The bounds of the cells held: lowest cell and cells a side (none: zero).
    min: [i32; 3],
    size: [i32; 3],
    /// Slots per table (a power of two) and the seed of the hash functions.
    m: usize,
    seed: u32,
    /// The two tables, one after the other (2 m slots): cell and material, material 0 free.
    slots: Vec<([i32; 3], u16)>,
    /// Per axis, how many cells lie at each coordinate: the bounds are its first and last.
    counts: Extent,
    /// Slots written by changes kept without making all afresh.
    touched: u64,
    /// Times all were made afresh.
    made: u64,
    /// A change of the batch could not be applied in place: settle makes it afresh.
    afresh: bool,
}

/// The longest walk of a cell placed in tables of `m` slots each.
fn limit(m: usize) -> usize {
    32 + 4 * m.trailing_zeros() as usize
}

impl Cells {
    /// Tables of `m` slots with `seed`, or none if some cell found no place in time.
    fn attempt(&self, m: usize, seed: u32) -> Option<Vec<([i32; 3], u16)>> {
        let mut slots = vec![([0; 3], 0u16); 2 * m];
        let limit = limit(m);
        for (&c, &mat) in &self.cells {
            let mut cur = (c, mat);
            let mut t = 0;
            let mut placed = false;
            for _ in 0..=limit {
                let at = t * m + hash(t, cur.0, m, seed);
                if slots[at].1 == 0 {
                    slots[at] = cur;
                    placed = true;
                    break;
                }
                cur = std::mem::replace(&mut slots[at], cur);
                t = 1 - t;
            }
            if !placed {
                return None;
            }
        }
        Some(slots)
    }

    /// The tables made afresh from the cells.
    fn rebuild(&mut self) {
        self.made += 1;
        self.counts = Extent::of(self.cells.keys().copied());
        self.bound();
        if self.cells.is_empty() {
            (self.m, self.seed, self.slots) = (0, 0, vec![]);
            return;
        }
        let mut m = self.cells.len().max(1).next_power_of_two();
        loop {
            for seed in 0..8 {
                if let Some(slots) = self.attempt(m, seed) {
                    (self.m, self.seed, self.slots) = (m, seed, slots);
                    return;
                }
            }
            m *= 2;
            assert!(m <= 1 << 28, "cuckoo_cells: no table found for {} cells", self.cells.len());
        }
    }

    /// The bounds from the counts (cells a side held below 2^31).
    fn bound(&mut self) {
        let Some((lo, hi)) = self.counts.ends() else {
            (self.min, self.size) = ([0; 3], [0; 3]);
            return;
        };
        self.min = lo;
        self.size = [0, 1, 2].map(|a| (hi[a] as i64 - lo[a] as i64 + 1).min(i32::MAX as i64) as i32);
    }

    /// The slot holding `cell`, if one does.
    fn slot(&self, cell: [i32; 3]) -> Option<usize> {
        (0..2).map(|t| t * self.m + hash(t, cell, self.m, self.seed)).find(|&at| {
            let s = self.slots[at];
            s.1 != 0 && s.0 == cell
        })
    }

    /// `cell` given the material `m` (0: cleared) in the tables; false where a new cell finds
    /// no place in time or the tables are more than half full (some cells then lost: all is
    /// made afresh).
    fn set(&mut self, cell: [i32; 3], m: u16) -> bool {
        if let Some(at) = self.slot(cell) {
            self.slots[at].1 = m;
            self.touched += 1;
            return true;
        }
        if m == 0 {
            return true;
        }
        if self.cells.len() > self.m {
            return false;
        }
        let (mut cur, mut t) = ((cell, m), 0);
        for _ in 0..=limit(self.m) {
            let at = t * self.m + hash(t, cur.0, self.m, self.seed);
            self.touched += 1;
            if self.slots[at].1 == 0 {
                self.slots[at] = cur;
                return true;
            }
            cur = std::mem::replace(&mut self.slots[at], cur);
            t = 1 - t;
        }
        false
    }
}

impl VoxelVolume for Cells {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        (self.min, [0, 1, 2].map(|a| self.min[a].saturating_add(self.size[a])))
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        if self.m == 0 {
            return 0;
        }
        for t in 0..2 {
            let s = &self.slots[t * self.m + hash(t, cell, self.m, self.seed)];
            if s.1 != 0 && s.0 == cell {
                return s.1;
            }
        }
        0
    }
}

/// The volume's functions in WGSL from the words [`Node::words`] gives. Bindings: min, size,
/// slots per table and the seed; the two tables, a slot being x, y, z and the material.
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.box: array<i32, 8>;
@group(0) @binding($bind.1) var<storage, read_write> $self.slots: array<u32>;
fn $self.hash(i: u32, c: vec3<i32>) -> u32 {
    let m = u32($self.box[6]);
    var s = 0x5bd1e995u;
    if (i == 1u) { s = 0x27d4eb2fu; }
    let u = vec3<u32>(c);
    var x = s + u32($self.box[7]);
    x = (x ^ u.x) * 73856093u;
    x = x ^ (x >> 15u);
    x = (x ^ u.y) * 19349663u;
    x = x ^ (x >> 15u);
    x = (x ^ u.z) * 83492791u;
    x = x ^ (x >> 15u);
    let h = x * 0x9E3779B1u;
    let bits = countTrailingZeros(m);
    if (bits == 0u) { return 0u; }
    return h >> (32u - bits);
}
fn $self.volume.bounds_min() -> vec3<i32> {
    return vec3<i32>($self.box[0], $self.box[1], $self.box[2]);
}
fn $self.volume.bounds_max() -> vec3<i32> {
    return $self.volume.bounds_min() + vec3<i32>($self.box[3], $self.box[4], $self.box[5]);
}
fn $self.volume.material(cell: vec3<i32>) -> u32 {
    let m = u32($self.box[6]);
    if (m == 0u) { return 0u; }
    for (var t = 0u; t < 2u; t++) {
        let at = 4u * (t * m + $self.hash(t, cell));
        let mat = $self.slots[at + 3u];
        if (mat != 0u
            && $self.slots[at] == u32(cell.x)
            && $self.slots[at + 1u] == u32(cell.y)
            && $self.slots[at + 2u] == u32(cell.z)) {
            return mat;
        }
    }
    return 0u;
}
";

impl Layout for Cells {
    type By = world_changes::Value;
    fn apply(&mut self, cell: [i32; 3], material: u16) {
        let old = self.cells.get(&cell).copied().unwrap_or(0);
        if old == material {
            return;
        }
        world_changes::put(&mut self.cells, cell, material);
        if (old == 0) != (material == 0) {
            self.counts.count(cell, old == 0);
        }
        self.afresh = self.afresh || self.m == 0 || !self.set(cell, material);
    }
    fn settle(&mut self, _: &Self::By) {
        if std::mem::take(&mut self.afresh) || self.cells.is_empty() {
            return self.rebuild();
        }
        self.bound();
    }
    fn words(&self) -> Vec<Vec<u32>> {
        let c = self;
        let mut head: Vec<u32> = [c.min, c.size].concat().into_iter().map(|v| v as u32).collect();
        head.extend([c.m as u32, c.seed]);
        let slots = c.slots.iter().flat_map(|&(c, m)| [c[0] as u32, c[1] as u32, c[2] as u32, m as u32]);
        vec![head, slots.collect()]
    }
}

/// The array and a count of the updates that changed it.
pub type Node = Kept<Cells>;

/// Its volume, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn volume(node: &Node) -> Arc<Cells> {
    node.volume()
}

pub fn component() -> Component {
    kept::component::<Cells>(
        "The non-empty cells in two cuckoo hash tables: a lookup reads at most two slots.",
        world_changes::port("changes").asynchronous(),
        voxel_volume::port("volume"),
        Update::Once,
        vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{volume}"))],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made(cells: &[([i32; 3], u16)]) -> Cells {
        let mut t = Cells::default();
        t.cells.extend(cells.iter().copied());
        t.rebuild();
        t
    }

    #[test]
    fn it_gives_the_materials_of_the_reference() {
        voxel_volume::agree::gives_the_materials_of_the_reference(made);
    }


    #[test]
    fn it_says_empty_only_where_it_is() {
        voxel_volume::agree::says_empty_only_where_it_is(made);
    }

    #[test]
    fn it_holds_no_cells_at_all() {
        let t = made(&[]);
        let (lo, hi) = t.bounds();
        assert!((0..3).any(|a| hi[a] <= lo[a]));
        assert_eq!(t.material([0; 3]), 0);
    }

    #[test]
    fn it_holds_one_cell_and_the_far_ends() {
        voxel_volume::agree::holds_one_cell_and_the_far_ends(20, made);
    }

    #[test]
    fn it_finds_five_thousand_cells() {
        voxel_volume::agree::finds_five_thousand_cells(made);
    }

    fn next(s: &mut u64) -> u32 {
        *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (*s >> 33) as u32
    }

    /// After random batches of cells set and cleared, in boxes across zero that widen as it
    /// goes (now and then a far cell), the tables kept by the changes answer every lookup and
    /// the bounds as tables made afresh; a change writes at most one slot per step of the
    /// longest walk; and all is made afresh in few batches (when the tables are half full, the
    /// cells doubled since, or a walk fails).
    #[test]
    fn kept_by_the_changes_as_made_afresh() {
        let mut s = 37u64;
        for round in 0..30 {
            let mut kept = Cells::default();
            let mut rebuilt = 0;
            for batch in 0..40 {
                let mut r = |m: i32| (next(&mut s) % (2 * m as u32 + 1)) as i32 - m;
                let reach = 2 + batch / 2 + round / 3;
                let mut changes = vec![];
                for _ in 0..r(10) + 10 {
                    let far = r(30) == 30;
                    let cell = [0; 3].map(|_| if far { r(1 << 30) } else { r(reach) });
                    let material = if r(2) < 0 { 0 } else { 1 + r(2).unsigned_abs() as u16 };
                    changes.push(world_changes::Change { cell, material });
                }
                for ch in &changes {
                    let (before, made_before) = (kept.touched, kept.made);
                    kept.apply(ch.cell, ch.material);
                    kept.settle(&Default::default());
                    if kept.made == made_before {
                        let written = kept.touched - before;
                        let bound = limit(kept.m) as u64 + 1;
                        assert!(written <= bound, "round {round}: {written} > {bound}");
                    }
                }
                rebuilt = kept.made;
                let cells: Vec<_> = kept.cells.iter().map(|(&c, &m)| (c, m)).collect();
                let fresh = made(&cells);
                assert_eq!(kept.bounds(), fresh.bounds(), "round {round}");
                for &(c, m) in &cells {
                    assert_eq!(kept.material(c), m, "round {round}");
                }
                for z in -reach - 1..=reach + 1 {
                    for y in -reach - 1..=reach + 1 {
                        for x in -reach - 1..=reach + 1 {
                            let c = [x, y, z];
                            assert_eq!(kept.material(c), fresh.material(c), "round {round}");
                        }
                    }
                }
            }
            // Once per doubling of the cells held (up to some 400: 9) and a few failed walks.
            assert!(rebuilt <= 16, "round {round}: made afresh {rebuilt} times");
        }
    }
}
