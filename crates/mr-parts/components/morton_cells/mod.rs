//! A storage: the non-empty cells as an array sorted by Morton code (the bits of a cell's offset
//! from -2^20 on each axis, interleaved, 21 per axis), looked up by binary search. Lossy by
//! design: a cell 2^20 or more from the origin along an axis is not held, so it states that it
//! accepts only changes within 2^20 of the origin (`world_changes::NEAR_2_20`). The array has
//! gaps, each a copy of the next entry (or past the last, a code no cell has), so a search finds
//! an entry's code and material at its first copy; it is kept by the changes alone: a new
//! entry takes the gap it lands on or moves the entries up to the nearest gap within
//! [`REACH`] slots, a removed one turns its run into copies of the next; all is spread afresh
//! (every other slot a gap) where no gap is that near or a run grows longer.
use std::sync::Arc;

use crate::edges::{
    voxel_volume::{
        self, VoxelVolume,
        kept::{self, Extent, Kept, Layout, Update},
    },
    world_changes,
};
use mr_core::Component;

/// The offset of every cell's code (2^20 on each axis: the cells held are those below it from
/// the origin).
const HALF: i32 = 1 << 20;

/// The slots a change may move entries over before all is spread afresh.
const REACH: usize = 64;

/// The code past every cell's, of the gaps after the last entry.
const END: (u64, u16) = (u64::MAX, 0);

/// The Morton code of an offset: bit b of axis a at bit 3 b + a.
fn code(r: [i32; 3]) -> u64 {
    (0..21).fold(0, |c, b| (0..3).fold(c, |c, a| c | (((r[a] >> b) as u64 & 1) << (3 * b + a))))
}

#[derive(Clone, Default)]
pub struct Cells {
    /// The bounds of the cells held, kept by the changes and as the code reads them: lowest
    /// cell and cells a side (none: zero).
    extent: Extent,
    min: [i32; 3],
    size: [i32; 3],
    /// Per slot a code and material, in order of code: an entry, or a gap holding a copy of
    /// the next slot.
    sorted: Vec<(u64, u16)>,
    /// The entries (not gaps), slot entries written (for the tests) and times spread afresh.
    entries: usize,
    touched: u64,
    made: u64,
}

impl Cells {
    /// The slots spread afresh from the entries: every other one a gap.
    fn rebuild(&mut self) {
        self.made += 1;
        let entries = self.entries_held();
        self.sorted = entries.iter().flat_map(|&e| [e, e]).collect();
        self.sorted.push(END);
    }

    /// The entries, without the gaps.
    fn entries_held(&self) -> Vec<(u64, u16)> {
        let s = &self.sorted;
        let entry = |i: usize| s[i] != END && (i + 1 == s.len() || s[i + 1].0 != s[i].0);
        (0..s.len()).filter(|&i| entry(i)).map(|i| s[i]).collect()
    }

    /// The first slot whose code is not below `c`.
    fn find(&self, c: u64) -> usize {
        self.sorted.partition_point(|e| e.0 < c)
    }

    /// Whether slot `i` is a gap.
    fn gap(&self, i: usize) -> bool {
        let s = &self.sorted;
        s[i] == END || (i + 1 < s.len() && s[i + 1].0 == s[i].0)
    }

    /// The slots given `c` holding `m` (0: no entry); false (nothing done) where no gap is
    /// near enough.
    fn set(&mut self, c: u64, m: u16) -> bool {
        let p = self.find(c);
        let mut q = p;
        while q < self.sorted.len() && self.sorted[q].0 == c {
            q += 1;
        }
        if q > p {
            // Held: its run p..q (gaps, then the entry).
            if q - p > REACH {
                return false;
            }
            let to = if m != 0 { (c, m) } else { self.sorted.get(q).copied().unwrap_or(END) };
            self.sorted[p..q].fill(to);
            self.entries -= (m == 0) as usize;
            self.touched += (q - p) as u64;
            return true;
        }
        if m == 0 {
            return true;
        }
        if p < self.sorted.len() && self.gap(p) {
            self.sorted[p] = (c, m);
        } else {
            let right = (p..self.sorted.len().min(p + REACH)).find(|&k| self.gap(k));
            let left = (p.saturating_sub(REACH)..p).rev().find(|&k| self.gap(k));
            match (left, right) {
                (Some(j), r) if r.is_none_or(|k| p - j < k - p) => {
                    self.sorted.copy_within(j + 1..p, j);
                    self.sorted[p - 1] = (c, m);
                    self.touched += (p - j) as u64;
                }
                (_, Some(k)) => {
                    self.sorted.copy_within(p..k, p + 1);
                    self.sorted[p] = (c, m);
                    self.touched += (k - p + 1) as u64;
                }
                _ => return false,
            }
        }
        self.entries += 1;
        self.touched += 1;
        true
    }
}

impl VoxelVolume for Cells {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        (self.min, [0, 1, 2].map(|a| self.min[a] + self.size[a]))
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        let r = [0, 1, 2].map(|a| cell[a].wrapping_sub(self.min[a]));
        if (0..3).any(|a| r[a] < 0 || r[a] >= self.size[a]) {
            return 0;
        }
        let c = code(cell.map(|v| v + HALF));
        self.sorted.get(self.find(c)).filter(|e| e.0 == c).map_or(0, |e| e.1)
    }
}

/// The volume's functions in WGSL from the words [`Node::words`] gives. Bindings: min, size and
/// the number of slots; per slot its code (high word, low word) and material.
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.box: array<i32, 8>;
@group(0) @binding($bind.1) var<storage, read_write> $self.sorted: array<u32>;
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
    let c = $self.code(vec3<u32>(cell + vec3<i32>(1 << 20)));
    // The first entry whose code is not below c, by bisection.
    var a = 0u;
    var b = u32($self.box[6]);
    while (a < b) {
        let m = (a + b) / 2u;
        let hi = $self.sorted[3u * m];
        let lo = $self.sorted[3u * m + 1u];
        if (hi < c.x || (hi == c.x && lo < c.y)) { a = m + 1u; } else { b = m; }
    }
    if (a < u32($self.box[6]) && $self.sorted[3u * a] == c.x && $self.sorted[3u * a + 1u] == c.y) {
        return $self.sorted[3u * a + 2u];
    }
    return 0u;
}
";

impl Layout for Cells {
    type By = world_changes::Value;
    fn apply(&mut self, cell: [i32; 3], material: u16) {
        if cell.iter().any(|&v| !(-HALF..HALF).contains(&v)) {
            return;
        }
        let c = code(cell.map(|v| v + HALF));
        let p = self.find(c);
        let old = self.sorted.get(p).filter(|e| e.0 == c).map_or(0, |e| e.1);
        if old == material {
            return;
        }
        if (old == 0) != (material == 0) {
            self.extent.count(cell, old == 0);
            (self.min, self.size) = self.extent.bounds();
        }
        if !self.set(c, material) {
            let held = self.entries_held();
            let i = held.partition_point(|e| e.0 < c);
            let mut held = held;
            match (material, held.get(i).is_some_and(|e| e.0 == c)) {
                (0, _) => drop(held.remove(i)),
                (_, true) => held[i].1 = material,
                (_, false) => held.insert(i, (c, material)),
            }
            self.entries = held.len();
            self.sorted = held;
            self.rebuild();
        }
    }
    fn words(&self) -> Vec<Vec<u32>> {
        let c = self;
        let mut head: Vec<u32> = [c.min, c.size].concat().into_iter().map(|v| v as u32).collect();
        head.extend([c.sorted.len() as u32, 0]);
        let sorted = c.sorted.iter().flat_map(|&(k, m)| [(k >> 32) as u32, k as u32, m as u32]).collect();
        vec![head, sorted]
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
    // It accepts only worlds spanning less than it holds.
    kept::component::<Cells>(
        "The non-empty cells sorted by Morton code, found by bisection.",
        world_changes::port("changes").asynchronous().within(world_changes::NEAR_2_20, &[]),
        voxel_volume::port("volume"),
        Update::Once,
        vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{volume}"))],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::world_changes::Change;

    /// At the bound of the region its input states: cells at both ends of it are held (the
    /// widest span it accepts), a cell one past either end lies outside it.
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
        let mut t = Cells::default();
        for (i, &c) in ends.iter().enumerate() {
            t.apply(c, i as u16 + 1);
        }
        for (i, &c) in ends.iter().enumerate() {
            assert_eq!(t.material(c), i as u16 + 1, "end {i}");
        }
        assert_eq!(t.material([lo + 1, lo, lo]), 0);
        assert_eq!(t.bounds(), ([lo; 3], [hi + 1; 3]));
    }

    fn next(s: &mut u64) -> u32 {
        *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (*s >> 33) as u32
    }

    /// After random batches of cells set and cleared in boxes across zero that widen, the
    /// slots kept by the changes answer every lookup and the bounds as the cells say; a
    /// change writes at most REACH + 1 slots (three words each) unless all is spread afresh,
    /// which happens in few changes.
    #[test]
    fn kept_by_the_changes_as_made_afresh() {
        let mut s = 37u64;
        for round in 0..10 {
            let (mut kept, mut cells) = (Cells::default(), std::collections::HashMap::new());
            let mut changed = 0;
            for batch in 0..40 {
                let mut r = |m: i32| (next(&mut s) % (2 * m as u32 + 1)) as i32 - m;
                let reach = 2 + batch / 4 + round;
                for _ in 0..r(10) + 10 {
                    let cell = [0; 3].map(|_| r(reach));
                    let material = if r(2) < 0 { 0 } else { 1 + r(2).unsigned_abs() as u16 };
                    let (before, made) = (kept.touched, kept.made);
                    kept.apply(cell, material);
                    changed += 1;
                    if material == 0 {
                        cells.remove(&cell);
                    } else {
                        cells.insert(cell, material);
                    }
                    if kept.made == made {
                        assert!(kept.touched - before <= REACH as u64 + 1, "round {round}");
                    }
                }
                let lo = cells.keys().copied().reduce(|a, b| [0, 1, 2].map(|i| a[i].min(b[i])));
                let hi = cells.keys().copied().reduce(|a, b| [0, 1, 2].map(|i| a[i].max(b[i])));
                let ends = lo.zip(hi).map_or(([0; 3], [0; 3]), |(lo, hi)| (lo, hi.map(|v| v + 1)));
                assert_eq!(kept.bounds(), ends, "round {round}");
                assert_eq!(kept.entries, cells.len(), "round {round}");
                for z in -reach - 1..=reach + 1 {
                    for y in -reach - 1..=reach + 1 {
                        for x in -reach - 1..=reach + 1 {
                            let m = cells.get(&[x, y, z]).copied().unwrap_or(0);
                            assert_eq!(kept.material([x, y, z]), m, "round {round}");
                        }
                    }
                }
            }
            assert!(kept.made * 20 <= changed, "round {round}: spread afresh {} times", kept.made);
        }
    }
}
