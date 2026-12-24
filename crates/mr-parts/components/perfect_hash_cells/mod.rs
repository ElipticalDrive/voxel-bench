//! A storage: the non-empty cells in a perfect spatial hash (Lefebvre and Hoppe, 2006): a hash
//! table H with no collisions, made so by a small table Phi of offsets; a lookup reads one
//! entry of Phi and one slot of H. Holds full cells: no region, not lossy. Kept by the changes
//! alone: a cleared or changed cell writes its slot's material; a new one its free slot, or, if
//! taken, its group of Phi is placed again at a new offset (its old slots freed). Made afresh,
//! with room for half as many cells again, only where H has no room left or no offset fits the
//! group.
use std::{collections::HashMap, sync::Arc};

use crate::edges::{
    voxel_volume::{
        self, VoxelVolume,
        kept::{self, Extent, Kept, Layout, Update},
    },
    the_world::geometry,
};
use mr_core::Component;

fn gcd(a: usize, b: usize) -> usize {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// The least integer whose cube is at least `n` (at least 1).
fn cube_root_up(n: usize) -> usize {
    (1..).find(|k| k * k * k >= n).unwrap_or(1)
}

/// Cells a side from `lo` to `hi` (both included), at most i32::MAX.
fn span(lo: [i32; 3], hi: [i32; 3]) -> [i32; 3] {
    [0, 1, 2].map(|a| (hi[a] as i64 - lo[a] as i64 + 1).min(i32::MAX as i64) as i32)
}

/// The cell's position modulo `n` per axis (never negative).
fn wrap(c: [i32; 3], n: usize) -> [usize; 3] {
    c.map(|v| v.rem_euclid(n as i32) as usize)
}

/// The index of a position in a cube of `n` a side.
fn index(p: [usize; 3], n: usize) -> usize {
    p[0] + n * (p[1] + n * p[2])
}

#[derive(Clone, Default)]
pub struct Cells {
    /// Every non-empty cell (what the tables are made from).
    cells: HashMap<[i32; 3], u16>,
    /// The bounds of the cells held: lowest cell and cells a side (none: zero).
    min: [i32; 3],
    size: [i32; 3],
    /// H is m^3 slots, Phi r^3 offsets.
    m: usize,
    r: usize,
    /// Per entry of Phi the offset of its group, per axis (below m).
    phi: Vec<[u32; 3]>,
    /// H: cell and material, material 0 free.
    slots: Vec<([i32; 3], u16)>,
    /// Per entry of Phi the cells of its group held in H.
    groups: Vec<Vec<[i32; 3]>>,
    /// The extent of the cells (what the bounds are kept by).
    extent: Extent,
    /// Words written by changes kept without making all afresh.
    touched: u64,
    /// Times all were made afresh.
    made: u64,
}

/// The slot in H of `c` for the offset `o`: (c mod m + o) mod m per axis.
fn landing(c: [i32; 3], o: [usize; 3], m: usize) -> usize {
    let p = wrap(c, m);
    index([0, 1, 2].map(|a| (p[a] + o[a]) % m), m)
}

/// A cell and its material.
type Slot = ([i32; 3], u16);

/// Phi, H and the groups of Phi's entries.
type Tables = (Vec<[u32; 3]>, Vec<Slot>, Vec<Vec<[i32; 3]>>);

/// The first offset, from one set by the group `g`, at which every cell of the group lands on
/// a free slot of H and no two on one; none where there is none.
fn offset(slots: &[Slot], g: usize, cells: &[[i32; 3]], m: usize) -> Option<[usize; 3]> {
    let total = m * m * m;
    let start = (g as u64).wrapping_mul(2_654_435_761) as usize % total;
    let found = (0..total).map(|k| (start + k) % total).find(|&o| {
        let o = [o % m, o / m % m, o / m / m];
        let mut at: Vec<usize> = cells.iter().map(|&c| landing(c, o, m)).collect();
        if at.iter().any(|&s| slots[s].1 != 0) {
            return false;
        }
        at.sort_unstable();
        at.windows(2).all(|w| w[0] != w[1])
    })?;
    Some([found % m, found / m % m, found / m / m])
}

impl Cells {
    /// Phi, H and the groups for `m` and `r`, or none where some group finds no offset.
    fn attempt(&self, m: usize, r: usize) -> Option<Tables> {
        let mut groups: Vec<Vec<Slot>> = vec![vec![]; r * r * r];
        let mut sorted: Vec<_> = self.cells.iter().map(|(&c, &m)| (c, m)).collect();
        sorted.sort_unstable();
        for (c, mat) in sorted {
            groups[index(wrap(c, r), r)].push((c, mat));
        }
        let mut order: Vec<usize> = (0..groups.len()).filter(|&g| !groups[g].is_empty()).collect();
        order.sort_by_key(|&g| (std::cmp::Reverse(groups[g].len()), g));
        let total = m * m * m;
        let mut phi = vec![[0u32; 3]; r * r * r];
        let mut slots = vec![([0; 3], 0u16); total];
        for g in order {
            let cells: Vec<[i32; 3]> = groups[g].iter().map(|h| h.0).collect();
            let o = offset(&slots, g, &cells, m)?;
            phi[g] = o.map(|v| v as u32);
            for &(c, mat) in &groups[g] {
                slots[landing(c, o, m)] = (c, mat);
            }
        }
        let groups = groups.into_iter().map(|g| g.into_iter().map(|h| h.0).collect()).collect();
        Some((phi, slots, groups))
    }

    /// The tables made afresh from the cells, H with at least `room` slots.
    fn rebuild(&mut self, room: usize) {
        self.made += 1;
        self.extent = Extent::of(self.cells.keys().copied());
        let lo = self.cells.keys().copied().reduce(|a, b| [0, 1, 2].map(|i| a[i].min(b[i])));
        let hi = self.cells.keys().copied().reduce(|a, b| [0, 1, 2].map(|i| a[i].max(b[i])));
        let (Some(lo), Some(hi)) = (lo, hi) else {
            let (cells, made) = (std::mem::take(&mut self.cells), self.made);
            *self = Cells { cells, made, ..Cells::default() };
            return;
        };
        (self.min, self.size) = (lo, span(lo, hi));
        let n = self.cells.len();
        let m = cube_root_up(room.max(n));
        let mut r = (1..).find(|k| 6 * k * k * k >= n && gcd(*k, m) == 1).unwrap_or(1);
        loop {
            if let Some((phi, slots, groups)) = self.attempt(m, r) {
                (self.m, self.r, self.phi, self.slots, self.groups) = (m, r, phi, slots, groups);
                return;
            }
            r += 1;
            while gcd(r, m) != 1 {
                r += 1;
            }
        }
    }

    /// The group of `cell` and the slot it lands on.
    fn place(&self, cell: [i32; 3]) -> (usize, usize) {
        let g = index(wrap(cell, self.r), self.r);
        (g, landing(cell, self.phi[g].map(|v| v as usize), self.m))
    }

    /// One change kept in H: `false` where it cannot be (made afresh then). Writes the slot's
    /// material (one word) for a cell held; for a new one its slot (four), or where that is
    /// taken its group again: 5 g + 1 words at most, g the cells of the group with it.
    fn keep(&mut self, cell: [i32; 3], material: u16) -> bool {
        let (g, at) = self.place(cell);
        if self.slots[at].1 != 0 && self.slots[at].0 == cell {
            self.slots[at].1 = material;
            self.touched += 1;
            if material == 0 {
                self.groups[g].retain(|&c| c != cell);
                self.extent.count(cell, false);
            }
            return true;
        }
        if material == 0 {
            return true;
        }
        let mut cells = self.groups[g].clone();
        if self.slots[at].1 == 0 {
            self.slots[at] = (cell, material);
            self.touched += 4;
        } else {
            let m = self.m;
            let old: Vec<usize> = cells.iter().map(|&c| self.place(c).1).collect();
            let held: Vec<Slot> = old.iter().map(|&s| self.slots[s]).collect();
            old.iter().for_each(|&s| self.slots[s].1 = 0);
            cells.push(cell);
            let Some(o) = offset(&self.slots, g, &cells, m) else {
                old.iter().zip(&held).for_each(|(&s, &h)| self.slots[s] = h);
                return false;
            };
            self.phi[g] = o.map(|v| v as u32);
            for (&c, mat) in cells.iter().zip(held.iter().map(|h| h.1).chain([material])) {
                self.slots[landing(c, o, m)] = (c, mat);
            }
            self.touched += old.len() as u64 + 4 * cells.len() as u64 + 1;
            cells.pop();
        }
        cells.push(cell);
        self.groups[g] = cells;
        self.extent.count(cell, true);
        true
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
        let o = self.phi[index(wrap(cell, self.r), self.r)].map(|v| v as usize);
        let s = &self.slots[landing(cell, o, self.m)];
        if s.1 != 0 && s.0 == cell { s.1 } else { 0 }
    }
}

/// The volume's functions in WGSL from the words [`Node::words`] gives. Bindings: min, size,
/// m and r; Phi (an entry: the three offsets, 10 bits each); H (a slot: x, y, z, material).
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.box: array<i32, 8>;
@group(0) @binding($bind.1) var<storage, read_write> $self.phi: array<u32>;
@group(0) @binding($bind.2) var<storage, read_write> $self.slots: array<u32>;
fn $self.wrap(v: vec3<i32>, n: i32) -> vec3<u32> {
    return vec3<u32>(((v % vec3<i32>(n)) + vec3<i32>(n)) % vec3<i32>(n));
}
fn $self.volume.bounds_min() -> vec3<i32> {
    return vec3<i32>($self.box[0], $self.box[1], $self.box[2]);
}
fn $self.volume.bounds_max() -> vec3<i32> {
    return $self.volume.bounds_min() + vec3<i32>($self.box[3], $self.box[4], $self.box[5]);
}
fn $self.volume.material(cell: vec3<i32>) -> u32 {
    let m = $self.box[6];
    let r = $self.box[7];
    if (m == 0) { return 0u; }
    let q = $self.wrap(cell, r);
    let packed = $self.phi[q.x + u32(r) * (q.y + u32(r) * q.z)];
    let o = vec3<u32>(packed & 1023u, (packed >> 10u) & 1023u, (packed >> 20u) & 1023u);
    let p = ($self.wrap(cell, m) + o) % vec3<u32>(u32(m));
    let at = 4u * (p.x + u32(m) * (p.y + u32(m) * p.z));
    let mat = $self.slots[at + 3u];
    if (mat != 0u
        && $self.slots[at] == u32(cell.x)
        && $self.slots[at + 1u] == u32(cell.y)
        && $self.slots[at + 2u] == u32(cell.z)) {
        return mat;
    }
    return 0u;
}
";

impl Layout for Cells {
    type By = geometry::Value;
    fn apply(&mut self, cell: [i32; 3], material: u16) {
        geometry::Cells::set(&mut self.cells, cell, material);
    }
    /// Each change kept in H where H has room for the cells and every one is kept; else all
    /// made afresh, H with room for half as many cells again. The bounds follow the cells'
    /// extent.
    fn settle(&mut self, changes: &Self::By) {
        let room = self.cells.len() * 3 / 2;
        if self.m == 0 || self.cells.len() > self.m.pow(3) {
            return self.rebuild(room);
        }
        for ch in changes.iter() {
            if !self.keep(ch.cell, ch.material) {
                return self.rebuild(room);
            }
        }
        let Some((lo, hi)) = self.extent.ends() else { return self.rebuild(room) };
        let n = span(lo, hi);
        if (lo, n) != (self.min, self.size) {
            (self.min, self.size) = (lo, n);
            self.touched += 6;
        }
    }
    fn words(&self) -> Vec<Vec<u32>> {
        let c = self;
        let mut head: Vec<u32> = [c.min, c.size].concat().into_iter().map(|v| v as u32).collect();
        head.extend([c.m as u32, c.r as u32]);
        let phi = c.phi.iter().map(|o| o[0] | o[1] << 10 | o[2] << 20).collect();
        let slots = c.slots.iter().flat_map(|&(c, m)| [c[0] as u32, c[1] as u32, c[2] as u32, m as u32]);
        vec![head, phi, slots.collect()]
    }
}

/// The tables and a count of the updates that changed it.
pub type Node = Kept<Cells>;

/// Its volume, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn volume(node: &Node) -> Arc<Cells> {
    node.volume()
}

pub fn component() -> Component {
    kept::component::<Cells>(
        "The non-empty cells in a perfect spatial hash: a lookup reads one offset and one slot.",
        crate::edges::the_world::port("changes").reads("geometry").asynchronous(),
        voxel_volume::port("volume"),
        Update::Once,
        vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{volume}"))],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::same_bits::Made;
    use geometry::Change;

    fn made(cells: &[([i32; 3], u16)]) -> Cells {
        let mut t = Cells::default();
        t.cells.extend(cells.iter().copied());
        t.rebuild(0);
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
    fn it_finds_fifteen_hundred_cells() {
        let mut m = Made::new(1);
        let cells = m.cells([0; 3], [20; 3], 1500, 8000, 5);
        assert!(cells.len() > 1000);
        let t = made(&cells);
        for &(c, mat) in &cells {
            assert_eq!(t.material(c), mat);
        }
        assert_eq!(t.material([20, 0, 0]), 0);
    }

    /// After random batches of changes in a box (cells set, changed, cleared), the tables kept
    /// by the changes answer every cell of the box and the bounds as the ones made afresh do;
    /// each change writes at most 5 g + 1 words (g the cells of its group of Phi when it is
    /// kept), the bounds 6 a batch; made afresh only now and then.
    #[test]
    fn kept_by_the_changes_as_made_afresh() {
        let mut s = 31u64;
        let (mut batches, mut remade) = (0, 0);
        for round in 0..30 {
            let mut r = |m: i32| (mr_seeded::next(&mut s) % m as u32) as i32;
            let n = [2 + r(12), 2 + r(12), 2 + r(12)];
            let mut kept = Cells::default();
            for _ in 0..30 {
                let mut batch = HashMap::new();
                for _ in 0..r(40) {
                    let c = [r(n[0]) - 1, r(n[1]) - 1, r(n[2]) - 1];
                    batch.insert(c, if r(3) == 0 { 0 } else { 1 + r(3) as u16 });
                }
                let changes: Vec<_> =
                    batch.iter().map(|(&cell, &material)| Change { cell, material }).collect();
                // A group's cells when a change is kept: at most those it held before the
                // batch and every cell the batch sets in it (changes are kept in the batch's
                // order, which is any, and a batch made afresh at its end drops these groups).
                let mut most: Vec<usize> = kept.groups.iter().map(Vec::len).collect();
                for ch in changes.iter().filter(|ch| ch.material != 0 && kept.m != 0) {
                    most[kept.place(ch.cell).0] += 1;
                }
                let (before, was) = (kept.touched, kept.made);
                kept::updated(&mut kept, &Arc::new(changes.clone()));
                let largest = most.into_iter().max().unwrap_or(0) as u64;
                let bound = changes.len() as u64 * (5 * largest + 1) + 6;
                assert!(kept.touched - before <= bound, "round {round}");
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
            }
        }
        assert!(remade * 4 < batches, "made afresh {remade} times in {batches} batches");
    }
}
