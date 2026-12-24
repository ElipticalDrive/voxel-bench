//! A storage: a hashed octree (Warren and Salmon, "A parallel hashed oct-tree N-body
//! algorithm", 1993): the octree's nodes kept in one hash table keyed by (level, position)
//! instead of linked by pointers. A cell's material is one table lookup at level 0; `empty`
//! descends by computing child keys. A node of level >= 1 holds an eight-bit mask of its
//! non-empty children. It offers `empty`, holds full cells, and accepts only changes within
//! 2^29 cells of the origin (`geometry::NEAR_2_29`), so its spans stay below 2^30.
use crate::edges::voxel_volume::octants::digit;
use std::{collections::HashMap, sync::Arc};

use crate::edges::{
    voxel_volume::{
        self, VoxelVolume,
        kept::{self, Extent, Kept, Layout, Update},
    },
    the_world::geometry,
};
use mr_core::Component;

/// The hash of the key (level, offset x, y, z).
fn hash(l: u32, p: [u32; 3]) -> u32 {
    let mut h = l.wrapping_mul(0x9E37_79B1)
        ^ p[0].wrapping_mul(0x85EB_CA77)
        ^ p[1].wrapping_mul(0xC2B2_AE3D)
        ^ p[2].wrapping_mul(0x27D4_EB2F);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^ (h >> 12)
}

#[derive(Clone, Default)]
pub struct Octree {
    /// Every non-empty cell (what the table is made from).
    cells: HashMap<[i32; 3], u16>,
    /// The bounds of the cells: lowest cell and cells a side (none: zero).
    min: [i32; 3],
    size: [i32; 3],
    /// The root's level.
    levels: u32,
    /// Slots (a power of two) minus one.
    mask: u32,
    /// Five words per slot: level + 1 (0 free, [`GONE`] a key removed), offset x, y, z, entry.
    table: Vec<u32>,
    /// Slots not free (keys and removed keys).
    used: usize,
    /// The cells at each coordinate, per axis.
    extent: Extent,
    /// The table is to be made afresh when the batch is settled.
    stale: bool,
    /// Words of the table and the bounds written by changes since made (made afresh: none).
    touched: u64,
    /// Times made afresh.
    made: u64,
}

/// The tag of a slot whose key was removed: a probe goes past it, no key matches it.
const GONE: u32 = u32::MAX;

impl Octree {
    /// The table made afresh from the cells.
    fn rebuild(&mut self) {
        (self.made, self.stale, self.used) = (self.made + 1, false, 0);
        self.extent = Extent::of(self.cells.keys().copied());
        let Some((lo, hi)) = self.extent.ends() else {
            (self.min, self.size, self.levels, self.mask, self.table) = ([0; 3], [0; 3], 0, 0, vec![]);
            return;
        };
        self.min = lo;
        self.size = [0, 1, 2].map(|i| hi[i] - lo[i] + 1);
        let mut levels = 0;
        while (0..3).any(|a| self.size[a] as i64 > 1 << levels) {
            levels += 1;
        }
        self.levels = levels;
        let mut entries: HashMap<(u32, [i32; 3]), u32> = HashMap::new();
        for (c, &m) in &self.cells {
            let r = [0, 1, 2].map(|a| c[a] - lo[a]);
            entries.insert((0, r), m as u32);
            for l in 1..=levels {
                *entries.entry((l, r.map(|v| v >> l))).or_insert(0) |= 1 << digit(r, l);
            }
        }
        let cap = (2 * entries.len()).next_power_of_two();
        self.mask = cap as u32 - 1;
        self.table = vec![0; 5 * cap];
        for (&(l, p), &e) in &entries {
            let mut slot = (hash(l, p.map(|v| v as u32)) & self.mask) as usize;
            while self.table[5 * slot] != 0 {
                slot = (slot + 1) & self.mask as usize;
            }
            self.table[5 * slot..5 * slot + 5]
                .copy_from_slice(&[l + 1, p[0] as u32, p[1] as u32, p[2] as u32, e]);
        }
        self.used = entries.len();
    }

    /// The slot of the key (level, offset): `Ok` where it is, else `Err` of the slot it goes
    /// in (the first removed or free one on its probe).
    fn slot(&self, l: u32, p: [i32; 3]) -> Result<usize, usize> {
        let q = p.map(|v| v as u32);
        let (mut slot, mut gone) = ((hash(l, q) & self.mask) as usize, None);
        loop {
            let s = &self.table[5 * slot..5 * slot + 5];
            if s[0] == 0 {
                return Err(gone.unwrap_or(slot));
            }
            if s[0] == l + 1 && s[1..4] == q {
                return Ok(slot);
            }
            if s[0] == GONE && gone.is_none() {
                gone = Some(slot);
            }
            slot = (slot + 1) & self.mask as usize;
        }
    }

    /// The key (level, offset) given `entry`, where it is or in a new slot (1 or 5 words);
    /// `false`: no room left (the table is to be made afresh).
    fn set(&mut self, l: u32, p: [i32; 3], entry: u32) -> bool {
        match self.slot(l, p) {
            Ok(at) => {
                self.table[5 * at + 4] = entry;
                self.touched += 1;
            }
            Err(at) => {
                // At most three quarters of the slots taken, removed keys counted.
                if 4 * (self.used + 1) > 3 * (self.mask as usize + 1) {
                    self.stale = true;
                    return false;
                }
                if self.table[5 * at] == 0 {
                    self.used += 1;
                }
                let q = p.map(|v| v as u32);
                self.table[5 * at..5 * at + 5].copy_from_slice(&[l + 1, q[0], q[1], q[2], entry]);
                self.touched += 5;
            }
        }
        true
    }

    /// One change on the table's path from the cell to the root: a new key per level until
    /// one exists with the child's bit set; a cleared cell's key removed, and each node left
    /// with no child (1 word a level).
    fn edit(&mut self, cell: [i32; 3], material: u16) {
        let r = [0, 1, 2].map(|a| cell[a] - self.min[a]);
        if material == 0 {
            let Ok(at) = self.slot(0, r) else { return };
            (self.table[5 * at], self.touched) = (GONE, self.touched + 1);
            for l in 1..=self.levels {
                let Ok(at) = self.slot(l, r.map(|v| v >> l)) else { return };
                let e = self.table[5 * at + 4] & !(1 << digit(r, l));
                let w = if e == 0 { 5 * at } else { 5 * at + 4 };
                (self.table[w], self.touched) = (if e == 0 { GONE } else { e }, self.touched + 1);
                if e != 0 {
                    return;
                }
            }
            return;
        }
        // Higher roots over the old one, where the cell lies past the tree.
        while (0..3).any(|a| r[a] as i64 >= 1 << self.levels) {
            (self.levels, self.touched) = (self.levels + 1, self.touched + 1);
            let had = self.find(self.levels - 1, [0; 3]) != 0;
            if had && !self.set(self.levels, [0; 3], 1) {
                return;
            }
        }
        if !self.set(0, r, material as u32) {
            return;
        }
        for l in 1..=self.levels {
            let p = r.map(|v| v >> l);
            let e = self.find(l, p);
            let bit = 1 << digit(r, l);
            if e & bit != 0 || !self.set(l, p, e | bit) {
                return;
            }
        }
    }

    /// The entry of the key (level, offset), 0 where there is none.
    fn find(&self, l: u32, p: [i32; 3]) -> u32 {
        if self.table.is_empty() {
            return 0;
        }
        let q = p.map(|v| v as u32);
        let mut slot = (hash(l, q) & self.mask) as usize;
        loop {
            let s = &self.table[5 * slot..5 * slot + 5];
            if s[0] == 0 {
                return 0;
            }
            if s[0] == l + 1 && s[1..4] == q {
                return s[4];
            }
            slot = (slot + 1) & self.mask as usize;
        }
    }
}

impl VoxelVolume for Octree {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        (self.min, [0, 1, 2].map(|a| self.min[a] + self.size[a]))
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        let Some(r) = voxel_volume::within(cell, self.min, self.size) else { return 0 };
        self.find(0, r) as u16
    }
    /// Every child the box meets that is set is empty, going down into the set ones.
    fn empty(&self, lo: [i32; 3], hi: [i32; 3]) -> bool {
        if self.cells.is_empty() {
            return true;
        }
        if self.levels == 0 {
            return !(0..3).all(|a| lo[a] <= self.min[a] && self.min[a] < hi[a]);
        }
        let mut stack = vec![(self.levels, [0i32; 3])];
        while let Some((l, p)) = stack.pop() {
            let m = self.find(l, p);
            let side = 1i64 << (l - 1);
            for d in 0..8 {
                if m >> d & 1 == 0 {
                    continue;
                }
                let c = [0, 1, 2].map(|a| 2 * p[a] + ((d >> a) & 1));
                let at = [0, 1, 2].map(|a| self.min[a] as i64 + c[a] as i64 * side);
                if (0..3).any(|a| at[a] >= hi[a] as i64 || at[a] + side <= lo[a] as i64) {
                    continue;
                }
                if l == 1 {
                    return false;
                }
                stack.push((l - 1, c));
            }
        }
        true
    }
}

/// The volume's functions in WGSL from the words [`Node::words`] gives. Bindings: min, size,
/// the root's level and the slot mask; the table, five words a slot.
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.box: array<i32, 8>;
@group(0) @binding($bind.1) var<storage, read_write> $self.table: array<u32>;
fn $self.hash(l: u32, p: vec3<u32>) -> u32 {
    var h = (l * 0x9E3779B1u) ^ (p.x * 0x85EBCA77u) ^ (p.y * 0xC2B2AE3Du) ^ (p.z * 0x27D4EB2Fu);
    h = h ^ (h >> 15u);
    h = h * 0x2C1B3C6Du;
    return h ^ (h >> 12u);
}
fn $self.find(l: u32, p: vec3<i32>) -> u32 {
    let mask = u32($self.box[7]);
    let q = vec3<u32>(p);
    var slot = $self.hash(l, q) & mask;
    for (var i = 0u; i <= mask; i++) {
        let at = 5u * slot;
        let tag = $self.table[at];
        if (tag == 0u) { return 0u; }
        if (tag == l + 1u && $self.table[at + 1u] == q.x && $self.table[at + 2u] == q.y
            && $self.table[at + 3u] == q.z) {
            return $self.table[at + 4u];
        }
        slot = (slot + 1u) & mask;
    }
    return 0u;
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
    return $self.find(0u, r);
}
fn $self.volume.empty(lo: vec3<i32>, hi: vec3<i32>) -> bool {
    let first = $self.volume.bounds_min();
    let n = vec3<i32>($self.box[3], $self.box[4], $self.box[5]);
    if (any(n <= vec3<i32>(0))) { return true; }
    let levels = u32($self.box[6]);
    if (levels == 0u) { return !(all(lo <= first) && all(first < hi)); }
    // Each entry: a node's offset and its level.
    var stack: array<vec4<i32>, 256>;
    var sp = 1u;
    stack[0] = vec4<i32>(0, 0, 0, i32(levels));
    while (sp > 0u) {
        sp = sp - 1u;
        let top = stack[sp];
        let l = u32(top.w);
        let m = $self.find(l, top.xyz);
        let side = 1 << (l - 1u);
        for (var d = 0u; d < 8u; d++) {
            if (((m >> d) & 1u) == 0u) { continue; }
            let c = top.xyz * 2 + vec3<i32>(i32(d & 1u), i32((d >> 1u) & 1u), i32(d >> 2u));
            let at = first + c * side;
            if (any(at >= hi) || any(at + vec3<i32>(side) <= lo)) { continue; }
            if (l == 1u) { return false; }
            if (sp >= 256u) { return false; }
            stack[sp] = vec4<i32>(c, i32(l - 1u));
            sp = sp + 1u;
        }
    }
    return true;
}
";

impl Layout for Octree {
    type By = geometry::Value;
    /// The table kept by the change (at most 5 words a level, 5 more per new root), made
    /// afresh where it was empty or the cell lies below the tree's first cell.
    fn apply(&mut self, cell: [i32; 3], material: u16) {
        let was = self.cells.contains_key(&cell);
        geometry::Cells::set(&mut self.cells, cell, material);
        if was != (material != 0) {
            self.extent.count(cell, !was);
        }
        let below = (0..3).any(|a| cell[a] < self.min[a]);
        if self.table.is_empty() || (below && material != 0) {
            self.stale = true;
        }
        if !self.stale && !below {
            self.edit(cell, material);
        }
    }
    /// The bounds follow the cells (6 words); made afresh where the first cell moved.
    fn settle(&mut self, _: &Self::By) {
        match self.extent.ends() {
            Some((lo, hi)) if !self.stale && lo == self.min => {
                let size = [0, 1, 2].map(|a| hi[a] - lo[a] + 1);
                if size != self.size {
                    (self.size, self.touched) = (size, self.touched + 3);
                }
            }
            _ => self.rebuild(),
        }
    }
    fn words(&self) -> Vec<Vec<u32>> {
        let s = self;
        let mut head: Vec<u32> = [s.min, s.size].concat().into_iter().map(|v| v as u32).collect();
        head.extend([s.levels, s.mask]);
        vec![head, s.table.clone()]
    }
}

/// The tree and a count of the updates that changed it.
pub type Node = Kept<Octree>;

/// Its volume, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn volume(node: &Node) -> Arc<Octree> {
    node.volume()
}

pub fn component() -> Component {
    // It accepts only worlds spanning less than it holds.
    kept::component::<Octree>(
        "A hashed octree: the nodes in one hash table keyed by (level, position).",
        crate::edges::the_world::port("changes").reads("geometry").asynchronous().within(geometry::NEAR_2_29, &[]),
        voxel_volume::port("volume").offers("empty"),
        Update::Once,
        vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{volume}"))],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made(cells: &[([i32; 3], u16)]) -> Octree {
        let mut t = Octree::default();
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
        voxel_volume::agree::holds_one_cell_and_the_far_ends(29, made);
    }

    #[test]
    fn the_hand_cases_hold() {
        let t = made(&[([0; 3], 3)]);
        assert_eq!((t.levels, t.table.len() / 5, t.material([0; 3])), (0, 2, 3));
        assert_eq!(hash(0, [0; 3]), 0);
        assert_eq!(hash(1, [0; 3]), 3356328931);
        let t = made(&[([0; 3], 1), ([1, 0, 0], 2)]);
        assert_eq!(t.levels, 1);
        assert_eq!(t.find(1, [0; 3]), 3);
    }

    #[test]
    fn it_finds_five_thousand_cells() {
        voxel_volume::agree::finds_five_thousand_cells(made);
    }

    #[test]
    fn kept_by_the_changes_as_made_afresh() {
        let mut s = 37u64;
        let (mut batches, mut remade) = (0, 0);
        for round in 0..30 {
            let mut r = |m: i32| (mr_seeded::next(&mut s) % m as u32) as i32;
            let n = [2 + r(12), 2 + r(12), 2 + r(12)];
            let mut kept = Octree::default();
            for _ in 0..30 {
                let mut batch = HashMap::new();
                for _ in 0..r(40) {
                    let c = [r(n[0]) - 1, r(n[1]) - 1, r(n[2]) - 1];
                    batch.insert(c, if r(3) == 0 { 0 } else { 1 + r(3) as u16 });
                }
                let changes: Vec<_> = batch
                    .iter()
                    .map(|(&cell, &material)| geometry::Change { cell, material })
                    .collect();
                let boxes: Vec<_> = (0..20)
                    .map(|_| {
                        let lo = [r(n[0] + 2) - 2, r(n[1] + 2) - 2, r(n[2] + 2) - 2];
                        (lo, [0, 1, 2].map(|a| lo[a] + 1 + r(4)))
                    })
                    .collect();
                let (before, was) = (kept.touched, kept.made);
                kept::updated(&mut kept, &Arc::new(changes.clone()));
                let l = kept.levels as u64;
                let bound = changes.len() as u64 * 5 * (l + 1) + 6 * l + 3;
                if kept.made == was {
                    assert!(kept.touched - before <= bound, "round {round}");
                }
                (batches, remade) = (batches + 1, remade + (kept.made - was));
                let fresh = made(&kept.cells.iter().map(|(&c, &m)| (c, m)).collect::<Vec<_>>());
                assert_eq!(kept.bounds(), fresh.bounds(), "round {round}");
                for x in -2..n[0] {
                    for y in -2..n[1] {
                        for z in -2..n[2] {
                            let c = [x, y, z];
                            assert_eq!(kept.material(c), fresh.material(c), "round {round}");
                        }
                    }
                }
                for (lo, hi) in boxes {
                    assert_eq!(kept.empty(lo, hi), fresh.empty(lo, hi), "round {round}");
                }
            }
        }
        assert!(remade * 4 < batches, "made afresh {remade} times in {batches} batches");
    }
}
