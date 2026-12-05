//! A storage in two levels: a top grid over the bricks (aligned cubes of 4 cells a side) the
//! bounds touch, each entry empty or naming a brick of 64 cells in a pool. A lookup goes down
//! both levels; with its type's cursor it remembers the brick it went down to last, so lookups
//! along a ray inside one brick skip the top level. It offers `empty` (brick by brick) and the
//! cursor.
use std::sync::Arc;

use crate::edges::{
    voxel_volume::{
        self, VoxelVolume,
        kept::{self, Extent, Kept, Layout, Update},
    },
    world_changes,
};
use mr_core::{Component, Cursor, CursorValue};

#[derive(Clone, Default)]
pub struct Bricks {
    /// A box holding every non-empty cell: lowest cell and cells a side (none: zero). It grows
    /// to hold a batch's changes and shrinks to the cells' bounds after it.
    min: [i32; 3],
    size: [i32; 3],
    /// The bricks the box touches: the lowest (a cell's coordinates divided by 4, rounded
    /// down) and how many a side.
    bmin: [i32; 3],
    bsize: [i32; 3],
    /// Per brick, row by row: 0 if empty, else 1 + its place in `pool`.
    top: Vec<u32>,
    /// 64 materials per place, row by row inside its brick; a free place is all zero.
    pool: Vec<u32>,
    /// Per place in `pool`, its non-empty cells (0: free).
    counts: Vec<u32>,
    /// The free places of `pool`, reused before it grows.
    free: Vec<u32>,
    /// Words of `top` and `pool` written by changes (re-laying the top level not counted).
    touched: u64,
    /// The bounds of the non-empty cells.
    extent: Extent,
}

/// Where the last lookup went down to: the brick and `known` = 1 + its top entry (0: none
/// yet). All zero words: the start.
#[derive(Clone, Copy)]
struct At {
    brick: [i32; 3],
    known: u32,
}

impl CursorValue for At {
    const WORDS: usize = 4;
    fn load(w: &[u32]) -> At {
        At { brick: [w[0] as i32, w[1] as i32, w[2] as i32], known: w[3] }
    }
    fn store(self, w: &mut [u32]) {
        w[..3].copy_from_slice(&self.brick.map(|v| v as u32));
        w[3] = self.known;
    }
}

impl Bricks {
    /// Grows the box to hold the cells from `lo` to `hi` (both included) beside what it holds.
    fn reach(&mut self, lo: [i32; 3], hi: [i32; 3]) {
        let (mut min, mut end) = (lo, hi.map(|v| v + 1));
        if self.size != [0; 3] {
            min = [0, 1, 2].map(|a| min[a].min(self.min[a]));
            end = [0, 1, 2].map(|a| end[a].max(self.min[a] + self.size[a]));
        }
        self.relay(min, [0, 1, 2].map(|a| end[a] - min[a]));
    }

    /// The box set to `min` and `size` (holding every non-empty cell); the top level laid
    /// anew, entry by entry, only where the bricks it touches change. The pool stays as it is.
    fn relay(&mut self, min: [i32; 3], size: [i32; 3]) {
        let bmin = min.map(|v| v >> 2);
        let last = |a: usize| (min[a] + size[a] - 1) >> 2;
        let bsize = [0, 1, 2].map(|a| if size[a] == 0 { 0 } else { last(a) - bmin[a] + 1 });
        (self.min, self.size) = (min, size);
        if (bmin, bsize) == (self.bmin, self.bsize) {
            return;
        }
        let mut top = vec![0; (bsize[0] * bsize[1] * bsize[2]) as usize];
        for z in 0..bsize[2] {
            for y in 0..bsize[1] {
                for x in 0..bsize[0] {
                    let b = [bmin[0] + x, bmin[1] + y, bmin[2] + z];
                    top[((z * bsize[1] + y) * bsize[0] + x) as usize] = self.entry(b);
                }
            }
        }
        (self.bmin, self.bsize, self.top) = (bmin, bsize, top);
    }

    /// One change applied: its cell's word in the pool, and the brick's top entry where the
    /// brick becomes empty or non-empty (its place freed or taken).
    fn apply(&mut self, cell: [i32; 3], m: u16) {
        if m != 0 {
            self.reach(cell, cell);
        }
        let Some(b) = self.brick_index(cell.map(|v| v >> 2)) else { return };
        let e = self.top[b];
        let old = self.cell(e, cell);
        if old == m {
            return;
        }
        if (old == 0) != (m == 0) {
            self.extent.count(cell, m != 0);
        }
        let place = if e != 0 {
            e as usize - 1
        } else {
            let place = self.free.pop().map_or_else(
                || {
                    self.pool.extend([0; 64]);
                    self.counts.push(0);
                    self.counts.len() - 1
                },
                |p| p as usize,
            );
            self.top[b] = place as u32 + 1;
            self.touched += 1;
            place
        };
        self.pool[place * 64 + local(cell)] = m as u32;
        self.touched += 1;
        if old == 0 {
            self.counts[place] += 1;
        } else if m == 0 {
            self.counts[place] -= 1;
            if self.counts[place] == 0 {
                self.top[b] = 0;
                self.free.push(place as u32);
                self.touched += 1;
            }
        }
    }

    fn brick_index(&self, b: [i32; 3]) -> Option<usize> {
        let r = [0, 1, 2].map(|i| b[i] - self.bmin[i]);
        (0..3)
            .all(|i| r[i] >= 0 && r[i] < self.bsize[i])
            .then(|| ((r[2] * self.bsize[1] + r[1]) * self.bsize[0] + r[0]) as usize)
    }

    /// The top level's entry of brick `b` (0: empty).
    fn entry(&self, b: [i32; 3]) -> u32 {
        self.brick_index(b).map_or(0, |i| self.top[i])
    }

    /// The material of `cell` in the brick of entry `e`.
    fn cell(&self, e: u32, cell: [i32; 3]) -> u16 {
        if e == 0 { 0 } else { self.pool[(e as usize - 1) * 64 + local(cell)] as u16 }
    }

    /// The cursor at brick `b`, gone down to anew unless it is there already.
    fn at(&self, b: [i32; 3], at: &mut Cursor) -> At {
        let c: At = at.get();
        if c.known != 0 && c.brick == b {
            return c;
        }
        let c = At { brick: b, known: 1 + self.entry(b) };
        at.put(c);
        c
    }
}

/// A cell's place inside its brick.
fn local(c: [i32; 3]) -> usize {
    let l = c.map(|v| (v & 3) as usize);
    (l[2] * 4 + l[1]) * 4 + l[0]
}

impl VoxelVolume for Bricks {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        (self.min, [0, 1, 2].map(|a| self.min[a] + self.size[a]))
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        self.cell(self.entry(cell.map(|v| v >> 2)), cell)
    }
    /// Every brick the box meets inside the bounds is empty.
    fn empty(&self, lo: [i32; 3], hi: [i32; 3]) -> bool {
        let (blo, bhi) = self.bounds();
        let (a, b) = ([0, 1, 2].map(|i| lo[i].max(blo[i])), [0, 1, 2].map(|i| hi[i].min(bhi[i])));
        if (0..3).any(|i| b[i] <= a[i]) {
            return true;
        }
        let (p, q) = (a.map(|v| v >> 2), b.map(|v| (v - 1) >> 2));
        (p[2]..=q[2]).all(|z| (p[1]..=q[1]).all(|y| (p[0]..=q[0]).all(|x| self.entry([x, y, z]) == 0)))
    }
    fn material_at(&self, cell: [i32; 3], at: &mut Cursor) -> u16 {
        let c = self.at(cell.map(|v| v >> 2), at);
        self.cell(c.known - 1, cell)
    }
    /// A box that is one brick resumes from the cursor; any other is asked anew.
    fn empty_at(&self, lo: [i32; 3], hi: [i32; 3], at: &mut Cursor) -> bool {
        let b = lo.map(|v| v >> 2);
        if (0..3).any(|i| hi[i] - lo[i] != 4 || b[i] << 2 != lo[i]) {
            return self.empty(lo, hi);
        }
        self.at(b, at).known == 1
    }
}

/// The volume's functions in WGSL from the words [`Node::words`] gives. Bindings: min and
/// size, lowest brick and bricks a side; the top level; the pool.
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.box: array<i32, 12>;
@group(0) @binding($bind.1) var<storage, read_write> $self.top: array<u32>;
@group(0) @binding($bind.2) var<storage, read_write> $self.pool: array<u32>;
struct $self.volume.cursor { brick: vec3<i32>, known: u32 }
fn $self.entry(b: vec3<i32>) -> u32 {
    let r = b - vec3<i32>($self.box[6], $self.box[7], $self.box[8]);
    let n = vec3<i32>($self.box[9], $self.box[10], $self.box[11]);
    if (any(r < vec3<i32>(0)) || any(r >= n)) { return 0u; }
    return $self.top[u32((r.z * n.y + r.y) * n.x + r.x)];
}
fn $self.cell(e: u32, cell: vec3<i32>) -> u32 {
    if (e == 0u) { return 0u; }
    let l = cell & vec3<i32>(3);
    return $self.pool[(e - 1u) * 64u + u32((l.z * 4 + l.y) * 4 + l.x)];
}
fn $self.at(b: vec3<i32>, at: ptr<function, $self.volume.cursor>) {
    if ((*at).known == 0u || any((*at).brick != b)) {
        *at = $self.volume.cursor(b, 1u + $self.entry(b));
    }
}
fn $self.volume.bounds_min() -> vec3<i32> {
    return vec3<i32>($self.box[0], $self.box[1], $self.box[2]);
}
fn $self.volume.bounds_max() -> vec3<i32> {
    return $self.volume.bounds_min() + vec3<i32>($self.box[3], $self.box[4], $self.box[5]);
}
fn $self.volume.material(cell: vec3<i32>) -> u32 {
    return $self.cell($self.entry(cell >> vec3<u32>(2u)), cell);
}
fn $self.volume.empty(lo: vec3<i32>, hi: vec3<i32>) -> bool {
    let a = max(lo, $self.volume.bounds_min());
    let b = min(hi, $self.volume.bounds_max());
    if (any(b <= a)) { return true; }
    let p = a >> vec3<u32>(2u);
    let q = (b - vec3<i32>(1)) >> vec3<u32>(2u);
    for (var z = p.z; z <= q.z; z++) {
        for (var y = p.y; y <= q.y; y++) {
            for (var x = p.x; x <= q.x; x++) {
                if ($self.entry(vec3<i32>(x, y, z)) != 0u) { return false; }
            }
        }
    }
    return true;
}
fn $self.volume.material_at(cell: vec3<i32>, at: ptr<function, $self.volume.cursor>) -> u32 {
    $self.at(cell >> vec3<u32>(2u), at);
    return $self.cell((*at).known - 1u, cell);
}
fn $self.volume.empty_at(lo: vec3<i32>, hi: vec3<i32>, at: ptr<function, $self.volume.cursor>) -> bool {
    let b = lo >> vec3<u32>(2u);
    if (any(hi - lo != vec3<i32>(4)) || any((b << vec3<u32>(2u)) != lo)) { return $self.volume.empty(lo, hi); }
    $self.at(b, at);
    return (*at).known == 1u;
}
";

impl Layout for Bricks {
    type By = world_changes::Value;
    fn reach(&mut self, lo: [i32; 3], hi: [i32; 3]) {
        self.reach(lo, hi);
    }
    fn apply(&mut self, cell: [i32; 3], material: u16) {
        self.apply(cell, material);
    }
    /// The box shrunk to the cells' bounds.
    fn settle(&mut self, _: &Self::By) {
        let (min, size) = self.extent.bounds();
        self.relay(min, size);
    }
    fn words(&self) -> Vec<Vec<u32>> {
        let header = [self.min, self.size, self.bmin, self.bsize].concat().into_iter().map(|v| v as u32).collect();
        vec![header, self.top.clone(), self.pool.clone()]
    }
}

/// The levels and a count of the updates that changed them.
pub type Node = Kept<Bricks>;

/// Its volume, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn volume(node: &Node) -> Arc<Bricks> {
    node.volume()
}

pub fn component() -> Component {
    kept::component::<Bricks>(
        "Two levels: a top grid of 4x4x4 bricks, each empty or one of a pool; lookups resume from a cursor.",
        world_changes::port("changes").asynchronous(),
        voxel_volume::port("volume").offers("empty").offers("cursor"),
        Update::Once,
        vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{volume}"))],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn next(s: &mut u64) -> u32 {
        *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (*s >> 33) as u32
    }

    /// The levels made afresh from every non-empty cell, in one batch in the cells' order:
    /// the box just holding them.
    fn rebuilt(cells: &HashMap<[i32; 3], u16>) -> Arc<Bricks> {
        let change = |(&cell, &material): (&[i32; 3], &u16)| world_changes::Change { cell, material };
        let mut sorted: Vec<_> = cells.iter().map(change).collect();
        sorted.sort_unstable_by_key(|c| c.cell);
        let mut node = Node::default();
        node.update(&Arc::new(sorted));
        node.volume()
    }

    /// After random batches of changes (cells set, changed, cleared, bricks emptied and
    /// filled again) the levels kept by the changes answer every lookup and every brick's
    /// `empty` and the same bounds as the levels made afresh; each change writes at most two
    /// words (its cell's and its brick's top entry; the top level is laid anew only where the
    /// bounds' bricks change), and the pool grows only by bricks non-empty at once.
    #[test]
    fn kept_by_the_changes_as_made_afresh() {
        let mut s = 11u64;
        for round in 0..20 {
            let mut r = |m: i32| (next(&mut s) % m as u32) as i32;
            let mut node = Node::default();
            let mut cells: HashMap<[i32; 3], u16> = HashMap::new();
            let span = 4 + r(20);
            let mut most = 0;
            for _ in 0..30 {
                let mut batch: HashMap<[i32; 3], u16> = HashMap::new();
                for _ in 0..r(40) {
                    let c = [r(span) - span / 2, r(span) - 3, r(span)];
                    batch.insert(c, if r(3) == 0 { 0 } else { 1 + r(5) as u16 });
                }
                let changes: Vec<_> = batch.iter().map(|(&cell, &material)| world_changes::Change { cell, material }).collect();
                let before = node.volume().touched;
                node.update(&Arc::new(changes.clone()));
                assert!(node.volume().touched - before <= 2 * changes.len() as u64, "round {round}");
                // Within a batch at most the bricks non-empty before or after it are at once.
                let mut bricks: std::collections::HashSet<_> = cells.keys().map(|c| c.map(|v| v >> 2)).collect();
                for (c, m) in batch {
                    if m == 0 { cells.remove(&c) } else { cells.insert(c, m) };
                }
                bricks.extend(cells.keys().map(|c| c.map(|v| v >> 2)));
                most = most.max(bricks.len());
                let bricks: std::collections::HashSet<_> = cells.keys().map(|c| c.map(|v| v >> 2)).collect();
                let fresh = rebuilt(&cells);
                let kept = &node.volume();
                assert!(kept.counts.len() <= most, "round {round}: pool of {} places", kept.counts.len());
                let (lo, hi) = kept.bounds();
                if cells.is_empty() {
                    assert_eq!(kept.size, [0; 3], "round {round}");
                } else {
                    assert_eq!((lo, hi), fresh.bounds(), "round {round}");
                }
                for z in lo[2] - 4..hi[2] + 4 {
                    for y in lo[1] - 4..hi[1] + 4 {
                        for x in lo[0] - 4..hi[0] + 4 {
                            let c = [x, y, z];
                            assert_eq!(kept.material(c), fresh.material(c), "round {round} cell {c:?}");
                            assert_eq!(kept.material(c), cells.get(&c).copied().unwrap_or(0));
                            if c.iter().all(|v| v & 3 == 0) {
                                let e = c.map(|v| v + 4);
                                assert_eq!(kept.empty(c, e), fresh.empty(c, e), "round {round} brick {c:?}");
                                assert_eq!(kept.empty(c, e), !bricks.contains(&c.map(|v| v >> 2)));
                            }
                        }
                    }
                }
            }
        }
    }
}
