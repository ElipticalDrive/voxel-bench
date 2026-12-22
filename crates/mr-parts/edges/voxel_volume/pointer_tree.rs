//! A pointer octree of cells kept by the changes alone, the nodes as storages of pointer
//! octrees share them (eight words a node, the root first: per octant 0 or 1 + the child's
//! node, at level 1 the material). The root is the smallest cube of 2^L cells a side from the
//! bounds' lowest cell holding the bounds, as made afresh; kept, a set cell descends, making
//! the nodes it lacks (from the nodes no octant names, else at the end), a cleared one frees
//! the nodes it leaves empty, a cell outside the root grows it a level at a time towards the
//! cell (the old root becomes the new one's child). All is made afresh when the root would
//! pass 2^30 cells a side, when no cell is left, or when unused nodes reach half of all.
use std::collections::HashMap;

use super::kept::Extent;

#[derive(Clone, Default)]
pub struct PointerTree {
    /// Every non-empty cell (what the nodes are made from).
    pub cells: HashMap<[i32; 3], u16>,
    /// The bounds of the cells: lowest cell and cells a side (none: zero).
    pub min: [i32; 3],
    pub size: [i32; 3],
    /// The root's lowest cell and its level (0: no cells, no nodes).
    pub org: [i32; 3],
    pub levels: u32,
    /// Eight words per node, the root first: octant (x + 2 y + 4 z, from the bit of the cell's
    /// offset below the node's level) to 0 (empty) or 1 + the child's node (level >= 2),
    /// or to the material (level 1).
    pub nodes: Vec<u32>,
    /// Per axis, how many cells lie at each coordinate: the bounds are its first and last.
    counts: Extent,
    /// Nodes no octant names (all their words zero).
    free: Vec<u32>,
    /// Words written by changes kept without making all afresh (a storage adds its own).
    pub touched: u64,
    /// Times all were made afresh.
    pub made: u64,
    /// A change of the batch could not be applied in place: settle makes it afresh.
    afresh: bool,
    /// The lowest cells of the leaves' cubes the batch made, freed or moved.
    leaves: Vec<[i32; 3]>,
}

impl PointerTree {
    /// A node of zeros: one no octant names, else a new one at the end.
    fn alloc(&mut self) -> usize {
        self.touched += 8;
        self.free.pop().map(|n| n as usize).unwrap_or_else(|| {
            self.nodes.extend([0; 8]);
            self.nodes.len() / 8 - 1
        })
    }

    /// The cell `cell` given the material `m` (0: cleared) in the nodes, the root grown to hold
    /// it; false (nothing done) where it would pass 2^30 cells a side.
    fn set(&mut self, cell: [i32; 3], m: u16) -> bool {
        loop {
            let r = [0, 1, 2].map(|a| cell[a] as i64 - self.org[a] as i64);
            let side = 1i64 << self.levels;
            if (0..3).all(|a| r[a] >= 0 && r[a] < side) {
                break;
            }
            if m == 0 {
                return true;
            }
            if self.levels >= 30 {
                return false;
            }
            if self.levels == 1 {
                // The root is the leaf: it moves.
                self.leaves.push(self.org);
            }
            // The old root goes where the cell is not: below it on an axis the cell is below.
            let mut o = 0;
            for a in 0..3 {
                if r[a] < 0 {
                    self.org[a] -= side as i32;
                    o |= 1 << a;
                }
            }
            let child = self.alloc();
            self.nodes.copy_within(0..8, child * 8);
            self.nodes[..8].fill(0);
            self.nodes[o] = child as u32 + 1;
            self.levels += 1;
            self.touched += 8;
        }
        let c = [0, 1, 2].map(|a| cell[a] - self.org[a]);
        let leaf = [0, 1, 2].map(|a| self.org[a] + (c[a] & !1));
        // The slots gone through, the root's first.
        let mut path = [0usize; 32];
        let mut node = 0;
        for level in (2..=self.levels).rev() {
            let slot = node * 8 + octant(c, level - 1);
            path[level as usize] = slot;
            if self.nodes[slot] == 0 {
                if m == 0 {
                    return true;
                }
                let n = self.alloc();
                self.nodes[slot] = n as u32 + 1;
                self.touched += 1;
                if level == 2 {
                    self.leaves.push(leaf);
                }
            }
            node = self.nodes[slot] as usize - 1;
        }
        self.nodes[node * 8 + octant(c, 0)] = m as u32;
        self.touched += 1;
        // A cleared cell frees the nodes it leaves empty, going up.
        let mut level = 2;
        while m == 0 && node != 0 && self.nodes[node * 8..node * 8 + 8].iter().all(|&w| w == 0) {
            if level == 2 {
                self.leaves.push(leaf);
            }
            self.free.push(node as u32);
            self.nodes[path[level]] = 0;
            self.touched += 1;
            node = path[level] / 8;
            level += 1;
        }
        true
    }

    /// The nodes made afresh from the cells.
    pub fn rebuild(&mut self) {
        self.made += 1;
        self.free.clear();
        self.leaves.clear();
        self.counts = Extent::of(self.cells.keys().copied());
        let Some(built) = super::octants::build(self.cells.iter().map(|(&c, &m)| (c, m))) else {
            (self.min, self.size, self.org) = ([0; 3], [0; 3], [0; 3]);
            (self.levels, self.nodes) = (0, vec![]);
            return;
        };
        (self.min, self.size, self.org) = (built.min, built.size, built.min);
        (self.levels, self.nodes) = (built.levels, built.nodes);
    }

    /// One change kept ([`super::kept::Layout::apply`]).
    pub(crate) fn change(&mut self, cell: [i32; 3], material: u16) {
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
            self.counts.count(cell, old == 0);
        }
        self.afresh = self.afresh || self.levels == 0 || !self.set(cell, material);
    }

    /// The batch settled ([`super::kept::Layout::settle`]): `None` where all was made afresh,
    /// else the lowest cells of the leaves' cubes it made, freed or moved.
    pub fn settled(&mut self) -> Option<Vec<[i32; 3]>> {
        let leaves = std::mem::take(&mut self.leaves);
        if std::mem::take(&mut self.afresh)
            || self.cells.is_empty()
            || 2 * 8 * self.free.len() > self.nodes.len()
        {
            self.rebuild();
            return None;
        }
        (self.min, self.size) = self.counts.bounds();
        Some(leaves)
    }

    /// Its first binding: min, size, the root's lowest cell and level, two spare words.
    pub fn header(&self) -> Vec<u32> {
        let mut header: Vec<u32> =
            [self.min, self.size, self.org].concat().into_iter().map(|v| v as u32).collect();
        header.extend([self.levels, 0, 0]);
        header
    }
}

/// The octant of the offset `r` below the bit `bit`.
pub(crate) fn octant(r: [i32; 3], bit: u32) -> usize {
    (0..3).map(|a| (((r[a] >> bit) & 1) as usize) << a).sum()
}

/// Whether the offset `r` is in the cube of `side` cells from the offset `org`.
pub fn within(r: [i32; 3], org: [i32; 3], side: i64) -> bool {
    (0..3).all(|a| r[a] >= org[a] && ((r[a] - org[a]) as i64) < side)
}

/// After random batches of cells set and cleared, in boxes across zero that widen as it goes
/// (the root growing, now and then by far cells), a storage kept by the changes on a
/// [`PointerTree`] answers every lookup (with and without a cursor), the bounds and `empty` as
/// the one `made` afresh from its cells; a change writes at most nine words per level it goes
/// through, sixteen per level the root grows and `more` of the storage's own, and all is made
/// afresh in few batches (for the storages' tests).
#[cfg(test)]
pub(crate) fn kept_as_made_afresh<T>(seed: u64, more: u64, made: impl Fn(&HashMap<[i32; 3], u16>) -> T)
where
    T: super::kept::Layout + std::ops::DerefMut<Target = PointerTree>,
    T::By: Default,
{
    use mr_core::Cursor;
    let mut s = seed;
    for round in 0..30 {
        let mut kept = T::default();
        let mut times = 0;
        for batch in 0..40 {
            let mut r = |m: i32| (mr_seeded::next(&mut s) % (2 * m as u32 + 1)) as i32 - m;
            let reach = 2 + batch / 2 + round / 3;
            let mut changes = vec![];
            for _ in 0..r(10) + 10 {
                let far = r(30) == 30;
                let cell = [0; 3].map(|_| if far { r(1 << 12) } else { r(reach) });
                let material = if r(2) < 0 { 0 } else { 1 + r(2).unsigned_abs() as u16 };
                changes.push((cell, material));
            }
            for &(cell, material) in &changes {
                let (before, levels, made_before) = (kept.touched, kept.levels, kept.made);
                kept.apply(cell, material);
                kept.settle(&Default::default());
                if kept.made == made_before {
                    let grown = (kept.levels - levels) as u64;
                    let bound = 9 * kept.levels as u64 + 16 * grown + more;
                    let written = kept.touched - before;
                    assert!(written <= bound, "round {round}: {written}");
                }
            }
            times = kept.made;
            let fresh = made(&kept.cells);
            assert_eq!(kept.bounds(), fresh.bounds(), "round {round}");
            let mut at = Cursor::default();
            let (lo, hi) = fresh.bounds();
            for z in lo[2] - 1..=hi[2] {
                for y in lo[1] - 1..=hi[1] {
                    for x in (lo[0] - 1..=hi[0]).take(64) {
                        let m = fresh.material([x, y, z]);
                        assert_eq!(kept.material([x, y, z]), m, "round {round}");
                        assert_eq!(kept.material_at([x, y, z], &mut at), m, "round {round}");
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
        assert!(times <= 15, "round {round}: made afresh {times} times");
    }
}
