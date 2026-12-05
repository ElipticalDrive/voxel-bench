//! A storage: a dense box of cells (x fastest, then y, then z) holding in each word the
//! material (low 16 bits) and, for an empty cell, the Chebyshev distance to the nearest
//! non-empty cell of the box (high 16 bits, held at 65535 beyond; an occupied cell: 0). It
//! offers `empty` from the distance of the box's middle cell: if the cube of that radius around
//! it holds the box, the box is empty; otherwise it answers non-empty (a bound, not exact).
use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap, VecDeque},
    sync::Arc,
};

use crate::edges::{
    voxel_volume::{
        self, VoxelVolume,
        kept::{self, Extent, Kept, Layout, Update},
    },
    world_changes,
};
use mr_core::Component;

/// The distance held beyond (and at) its reach.
const CAP: u32 = 0xffff;
/// A cell whose distance is being found again (no word of a cell: an occupied cell's
/// distance is 0).
const FREE: u32 = u32::MAX;

/// Kept by the changes as the dynamic distance maps of Lau, Sprunk and Burgard (2010) keep
/// theirs: a cell set lowers the cells around it outwards; a cell cleared raises the cells
/// whose every shortest way to a non-empty cell went through it, and those are found again
/// from their neighbours. Only cells whose distance changes are written; the box grows and
/// shrinks with the cells' bounds (copied whole into the new box, its new cells found from
/// their neighbours).
#[derive(Clone, Default)]
pub struct Grid {
    /// Every non-empty cell.
    cells: HashMap<[i32; 3], u16>,
    /// Their bounds, kept by the changes.
    extent: Extent,
    /// The box: lowest cell and cells a side (none: zero).
    min: [i32; 3],
    size: [i32; 3],
    /// Per cell of the box: distance << 16 | material.
    words: Vec<u32>,
    /// Cells whose word the waves wrote, all updates together (copies into a new box aside).
    touched: u64,
}

impl Grid {
    fn index(&self, r: [i32; 3]) -> usize {
        ((r[2] * self.size[1] + r[1]) * self.size[0] + r[0]) as usize
    }

    /// The cells of the box around cell `i` (its 26 neighbours inside the box).
    fn around(&self, i: usize) -> impl Iterator<Item = usize> + use<> {
        let s = self.size;
        let i = i as i32;
        let r = [i % s[0], i / s[0] % s[1], i / (s[0] * s[1])];
        (0..27).filter(|&k| k != 13).filter_map(move |k| {
            let n = [r[0] + k % 3 - 1, r[1] + k / 3 % 3 - 1, r[2] + k / 9 - 1];
            let inside = (0..3).all(|a| n[a] >= 0 && n[a] < s[a]);
            inside.then(|| ((n[2] * s[1] + n[1]) * s[0] + n[0]) as usize)
        })
    }

    /// Cell `i` holds `material` (non-zero); its neighbours lowered outwards as far as it is
    /// now their nearest.
    fn set(&mut self, i: usize, material: u16) {
        let was = self.words[i];
        self.words[i] = material as u32;
        self.touched += 1;
        if was & 0xffff != 0 {
            return;
        }
        let mut queue = VecDeque::from([i]);
        while let Some(c) = queue.pop_front() {
            let d = (self.words[c] >> 16).saturating_add(1).min(CAP);
            for n in self.around(c) {
                let w = self.words[n];
                if w & 0xffff == 0 && w >> 16 > d {
                    self.words[n] = d << 16;
                    self.touched += 1;
                    queue.push_back(n);
                }
            }
        }
    }

    /// Cell `i` empty: the raise wave frees, level by level of their old distance, the cells
    /// left with no neighbour one nearer that is not freed; then they are found again.
    fn clear(&mut self, i: usize) {
        if self.words[i] & 0xffff == 0 {
            return;
        }
        self.words[i] = FREE;
        let (mut freed, mut level, mut k) = (vec![i], vec![i], 0);
        while !level.is_empty() && k + 1 < CAP {
            let mut next = vec![];
            for &c in &level {
                for n in self.around(c) {
                    let w = self.words[n];
                    if w == FREE || w & 0xffff != 0 || w >> 16 != k + 1 {
                        continue;
                    }
                    let held = self.around(n).any(|m| {
                        let v = self.words[m];
                        v != FREE && v >> 16 == k
                    });
                    if !held {
                        self.words[n] = FREE;
                        next.push(n);
                    }
                }
            }
            freed.extend_from_slice(&next);
            level = next;
            k += 1;
        }
        self.refill(freed);
    }

    /// The `free` cells found again: each from its neighbours that are not free, then nearest
    /// first through the free ones.
    fn refill(&mut self, free: Vec<usize>) {
        let mut best = HashMap::with_capacity(free.len());
        let mut heap = BinaryHeap::with_capacity(free.len());
        for i in free {
            let near = self.around(i).map(|m| self.words[m]).filter(|&v| v != FREE).map(|v| v >> 16);
            let d = near.min().map_or(CAP, |d| (d + 1).min(CAP));
            best.insert(i, d);
            heap.push(Reverse((d, i)));
        }
        while let Some(Reverse((d, c))) = heap.pop() {
            if self.words[c] != FREE {
                continue;
            }
            self.words[c] = d << 16;
            self.touched += 1;
            let e = (d + 1).min(CAP);
            for n in self.around(c) {
                if self.words[n] == FREE && e < best[&n] {
                    best.insert(n, e);
                    heap.push(Reverse((e, n)));
                }
            }
        }
    }

    /// The box made `min` and `size`: the cells both hold copied, the new ones found from
    /// their neighbours (distances do not depend on the box: no other cell changes).
    fn relay(&mut self, min: [i32; 3], size: [i32; 3]) {
        if (min, size) == (self.min, self.size) {
            return;
        }
        let (old_min, old_size, old) = (self.min, self.size, std::mem::take(&mut self.words));
        (self.min, self.size) = (min, size);
        self.words = vec![FREE; size.iter().map(|&s| s as usize).product()];
        let lo = [0, 1, 2].map(|a| min[a].max(old_min[a]));
        let hi = [0, 1, 2].map(|a| (min[a] + size[a]).min(old_min[a] + old_size[a]));
        if (0..3).all(|a| lo[a] < hi[a]) {
            let run = (hi[0] - lo[0]) as usize;
            for z in lo[2]..hi[2] {
                for y in lo[1]..hi[1] {
                    let from = (((z - old_min[2]) * old_size[1] + y - old_min[1]) * old_size[0]
                        + lo[0]
                        - old_min[0]) as usize;
                    let to = self.index([lo[0] - min[0], y - min[1], z - min[2]]);
                    self.words[to..to + run].copy_from_slice(&old[from..from + run]);
                }
            }
        }
        let free = (0..self.words.len()).filter(|&i| self.words[i] == FREE).collect();
        self.refill(free);
    }
}

impl VoxelVolume for Grid {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        (self.min, [0, 1, 2].map(|a| self.min[a] + self.size[a]))
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        let r = [0, 1, 2].map(|a| cell[a].wrapping_sub(self.min[a]));
        if (0..3).any(|a| r[a] < 0 || r[a] >= self.size[a]) {
            return 0;
        }
        self.words[self.index(r)] as u16
    }
    /// The middle cell of the box inside the bounds is empty and its distance reaches the box.
    fn empty(&self, lo: [i32; 3], hi: [i32; 3]) -> bool {
        let (blo, bhi) = self.bounds();
        let (a, b) = ([0, 1, 2].map(|i| lo[i].max(blo[i])), [0, 1, 2].map(|i| hi[i].min(bhi[i])));
        if (0..3).any(|i| b[i] <= a[i]) {
            return true;
        }
        let c = [0, 1, 2].map(|i| ((a[i] as i64 + b[i] as i64 - 1) / 2) as i32);
        let w = self.words[self.index([0, 1, 2].map(|i| c[i] - self.min[i]))];
        let reach = (0..3).map(|i| (c[i] - a[i]).max(b[i] - 1 - c[i])).max().unwrap();
        w & 0xffff == 0 && (w >> 16) as i32 > reach
    }
}

/// The volume's functions in WGSL from the words [`Node::words`] gives. Bindings: min and
/// size; the cells' words.
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.box: array<i32, 6>;
@group(0) @binding($bind.1) var<storage, read_write> $self.words: array<u32>;
fn $self.volume.bounds_min() -> vec3<i32> {
    return vec3<i32>($self.box[0], $self.box[1], $self.box[2]);
}
fn $self.volume.bounds_max() -> vec3<i32> {
    return $self.volume.bounds_min() + vec3<i32>($self.box[3], $self.box[4], $self.box[5]);
}
fn $self.word(r: vec3<i32>) -> u32 {
    return $self.words[(r.z * $self.box[4] + r.y) * $self.box[3] + r.x];
}
fn $self.volume.material(cell: vec3<i32>) -> u32 {
    let r = cell - $self.volume.bounds_min();
    let n = vec3<i32>($self.box[3], $self.box[4], $self.box[5]);
    if (any(r < vec3<i32>(0)) || any(r >= n)) { return 0u; }
    return $self.word(r) & 0xffffu;
}
fn $self.volume.empty(lo: vec3<i32>, hi: vec3<i32>) -> bool {
    let a = max(lo, $self.volume.bounds_min());
    let b = min(hi, $self.volume.bounds_max());
    if (any(b <= a)) { return true; }
    let c = (a + b - vec3<i32>(1)) / 2;
    let w = $self.word(c - $self.volume.bounds_min());
    let m = max(c - a, b - vec3<i32>(1) - c);
    let reach = max(m.x, max(m.y, m.z));
    return (w & 0xffffu) == 0u && i32(w >> 16u) > reach;
}
";
impl Layout for Grid {
    type By = world_changes::Value;
    /// The box widened to hold `lo` to `hi` beside what it holds.
    fn reach(&mut self, lo: [i32; 3], hi: [i32; 3]) {
        let (mut min, mut end) = (lo, hi.map(|v| v + 1));
        if self.size != [0; 3] {
            min = [0, 1, 2].map(|a| min[a].min(self.min[a]));
            end = [0, 1, 2].map(|a| end[a].max(self.min[a] + self.size[a]));
        }
        self.relay(min, [0, 1, 2].map(|a| end[a] - min[a]));
    }
    /// The change by the waves; an empty cell outside the box changes nothing there.
    fn apply(&mut self, cell: [i32; 3], material: u16) {
        let was = if material == 0 { self.cells.remove(&cell) } else { self.cells.insert(cell, material) };
        if was.is_some() != (material != 0) {
            self.extent.count(cell, material != 0);
        }
        let r = [0, 1, 2].map(|a| cell[a].wrapping_sub(self.min[a]));
        if (0..3).any(|a| r[a] < 0 || r[a] >= self.size[a]) {
            return;
        }
        let i = self.index(r);
        if material == 0 { self.clear(i) } else { self.set(i, material) }
    }
    /// The box shrunk to the cells' bounds.
    fn settle(&mut self, _: &Self::By) {
        let (min, size) = self.extent.bounds();
        self.relay(min, size);
    }
    fn words(&self) -> Vec<Vec<u32>> {
        let s = self;
        let head = [s.min, s.size].concat().into_iter().map(|v| v as u32).collect();
        vec![head, s.words.clone()]
    }
}

/// The grid and a count of the updates that changed it.
pub type Node = Kept<Grid>;

/// Its volume, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn volume(node: &Node) -> Arc<Grid> {
    node.volume()
}

pub fn component() -> Component {
    kept::component::<Grid>(
        "A dense grid keeping per empty cell its Chebyshev distance to the nearest non-empty cell.",
        world_changes::port("changes").asynchronous(),
        voxel_volume::port("volume").offers("empty"),
        Update::Once,
        vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{volume}"))],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::world_changes::Change;

    /// The grid made afresh from its cells: the distances by a breadth-first sweep outwards
    /// from the non-empty cells through the 26 neighbours (what the waves must equal).
    fn rebuilt(cells: &HashMap<[i32; 3], u16>) -> Vec<Vec<u32>> {
        let mut g = Grid { extent: Extent::of(cells.keys().copied()), ..Grid::default() };
        (g.min, g.size) = g.extent.bounds();
        let mut words = vec![CAP << 16; g.size.iter().map(|&s| s as usize).product()];
        let mut frontier = vec![];
        for (c, &m) in cells {
            let i = g.index([0, 1, 2].map(|a| c[a] - g.min[a]));
            words[i] = m as u32;
            frontier.push(i);
        }
        g.words = words;
        let mut d = 0;
        while !frontier.is_empty() && d < CAP {
            d += 1;
            let mut next = vec![];
            for c in frontier {
                for n in g.around(c) {
                    if g.words[n] == CAP << 16 {
                        g.words[n] = d << 16;
                        next.push(n);
                    }
                }
            }
            frontier = next;
        }
        g.words()
    }

    fn next(s: &mut u64) -> u32 {
        *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (*s >> 33) as u32
    }

    fn update(kept: &mut Node, changes: Vec<Change>) {
        kept.update(&(Arc::new(changes) as world_changes::Value));
    }

    /// After every batch of random sets and clears (single changes and batches, in boxes that
    /// widen as it goes and now and then by a far cell, emptied at times), the words kept by
    /// the waves equal those of the grid made afresh, bit for bit.
    #[test]
    fn kept_by_the_waves_as_made_afresh() {
        let mut s = 31u64;
        for round in 0..16 {
            let mut kept = Node::default();
            for batch in 0..60 {
                let mut r = |m: i32| (next(&mut s) % (2 * m as u32 + 1)) as i32 - m;
                let reach = 2 + batch / 8 + round / 4;
                let count = if r(1) == 0 { 1 } else { r(6) + 7 };
                let mut changes = vec![];
                for _ in 0..count {
                    let far = r(20) == 20;
                    let cell = [0; 3].map(|_| if far { r(24) } else { r(reach) });
                    let material = if r(3) < 0 { 0 } else { 1 + r(2).unsigned_abs() as u16 };
                    changes.push(Change { cell, material });
                }
                if r(15) == 15 {
                    let cells = kept.volume().cells.keys().copied().collect::<Vec<_>>();
                    changes.extend(cells.into_iter().map(|cell| Change { cell, material: 0 }));
                }
                update(&mut kept, changes);
                let g = kept.volume();
                assert!(g.words() == rebuilt(&g.cells), "round {round}, batch {batch}");
            }
        }
    }

    /// In a box of 65 cells a side holding a cell every 8 along each axis (no empty cell farther
    /// than 4 from one), a cell set midway between them and cleared again each writes at most
    /// the 7 x 7 x 7 cells nearer to it than to the others (made afresh: 274625 cells).
    #[test]
    fn a_change_far_from_the_bounds_writes_only_the_cells_it_is_nearest_to() {
        let mut kept = Node::default();
        let lattice = (0..9 * 9 * 9).map(|k| [k % 9, k / 9 % 9, k / 81].map(|v| v * 8));
        update(&mut kept, lattice.map(|cell| Change { cell, material: 1 }).collect());
        for at in [[4, 4, 4], [28, 36, 52], [60, 4, 30]] {
            for material in [2, 0] {
                let before = kept.volume().touched;
                update(&mut kept, vec![Change { cell: at, material }]);
                let g = kept.volume();
                let n = g.touched - before;
                assert!(n <= 7 * 7 * 7, "{at:?} {material}: {n} cells written");
                assert!(g.words() == rebuilt(&g.cells), "{at:?} {material}");
            }
        }
    }
}
