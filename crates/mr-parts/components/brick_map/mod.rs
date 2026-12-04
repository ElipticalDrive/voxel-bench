//! A storage in two levels: a top grid over the bricks (aligned cubes of 4 cells a side) the
//! bounds touch, each entry empty or naming a brick of 64 cells in a pool. A lookup goes down
//! both levels; with its type's cursor it remembers the brick it went down to last, so lookups
//! along a ray inside one brick skip the top level. It offers `empty` (brick by brick) and the
//! cursor.
use std::sync::Arc;

use crate::edges::{
    voxel_volume::{self, VoxelVolume},
    world_changes,
};
use mr_core::{Access, Component, Cursor, CursorValue, Domain, DynNode, FnDecl, Io, Out, Read, Write};

#[derive(Clone, Default)]
pub struct Bricks {
    /// A box holding every non-empty cell: lowest cell and cells a side (none yet: zero). It
    /// grows to hold each change and never shrinks.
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
    /// Words of `top` and `pool` written by changes (growing the box not counted).
    touched: u64,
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
    /// Grows the box to hold the cells from `lo` to `hi` (both included), the top level
    /// copied entry by entry; the pool stays as it is.
    fn reach(&mut self, lo: [i32; 3], hi: [i32; 3]) {
        let (min, max) = if self.size[0] == 0 {
            (lo, hi.map(|v| v + 1))
        } else {
            let max = [0, 1, 2].map(|a| self.min[a] + self.size[a]);
            ([0, 1, 2].map(|a| self.min[a].min(lo[a])), [0, 1, 2].map(|a| max[a].max(hi[a] + 1)))
        };
        if self.size[0] != 0 && min == self.min && (0..3).all(|a| max[a] == self.min[a] + self.size[a]) {
            return;
        }
        let bmin = min.map(|v| v >> 2);
        let bsize = [0, 1, 2].map(|a| ((max[a] - 1) >> 2) - bmin[a] + 1);
        let mut top = vec![0; (bsize[0] * bsize[1] * bsize[2]) as usize];
        for z in 0..self.bsize[2] {
            for y in 0..self.bsize[1] {
                for x in 0..self.bsize[0] {
                    let r = [self.bmin[0] + x - bmin[0], self.bmin[1] + y - bmin[1], self.bmin[2] + z - bmin[2]];
                    top[((r[2] * bsize[1] + r[1]) * bsize[0] + r[0]) as usize] = self.top[((z * self.bsize[1] + y) * self.bsize[0] + x) as usize];
                }
            }
        }
        (self.min, self.size, self.bmin, self.bsize, self.top) = (min, [0, 1, 2].map(|a| max[a] - min[a]), bmin, bsize, top);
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

/// The levels and a count of the updates that changed them.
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
                    // Grow once to hold the whole batch, not once per new extreme.
                    let solid = changes.iter().filter(|c| c.material != 0).map(|c| c.cell);
                    let lo = solid.clone().reduce(|a, b| [0, 1, 2].map(|i| a[i].min(b[i])));
                    let hi = solid.reduce(|a, b| [0, 1, 2].map(|i| a[i].max(b[i])));
                    if let (Some(lo), Some(hi)) = (lo, hi) {
                        b.reach(lo, hi);
                    }
                    for ch in changes.iter() {
                        b.apply(ch.cell, ch.material);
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
        let header = [b.min, b.size, b.bmin, b.bsize].concat().into_iter().map(|v| v as u32).collect();
        vec![header, b.top.clone(), b.pool.clone()]
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![world_changes::port("changes").asynchronous()],
        outputs: vec![voxel_volume::port("volume").offers("empty").offers("cursor")],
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
            "Two levels: a top grid of 4x4x4 bricks, each empty or one of a pool; lookups resume from a cursor.",
            mr_core::node_maker(|_| Box::new(Node(Arc::default(), 0))),
        )
    }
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
    fn rebuilt(cells: &HashMap<[i32; 3], u16>) -> Bricks {
        let mut b = Bricks::default();
        let mut sorted: Vec<_> = cells.iter().map(|(&c, &m)| (c, m)).collect();
        sorted.sort_unstable();
        if let (Some(lo), Some(hi)) = (
            sorted.iter().map(|c| c.0).reduce(|a, b| [0, 1, 2].map(|i| a[i].min(b[i]))),
            sorted.iter().map(|c| c.0).reduce(|a, b| [0, 1, 2].map(|i| a[i].max(b[i]))),
        ) {
            b.reach(lo, hi);
        }
        for (c, m) in sorted {
            b.apply(c, m);
        }
        b
    }

    /// After random batches of changes (cells set, changed, cleared, bricks emptied and
    /// filled again) the levels kept by the changes answer every lookup and every brick's
    /// `empty` as the levels made afresh; each change writes at most two words (its cell's
    /// and its brick's top entry), and the pool grows only by bricks non-empty at once.
    #[test]
    fn kept_by_the_changes_as_made_afresh() {
        let mut s = 11u64;
        for round in 0..20 {
            let mut r = |m: i32| (next(&mut s) % m as u32) as i32;
            let mut node = Node(Arc::default(), 0);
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
                let before = node.0.touched;
                let b = Arc::make_mut(&mut node.0);
                if let (Some(lo), Some(hi)) = (
                    changes.iter().filter(|c| c.material != 0).map(|c| c.cell).reduce(|a, b| [0, 1, 2].map(|i| a[i].min(b[i]))),
                    changes.iter().filter(|c| c.material != 0).map(|c| c.cell).reduce(|a, b| [0, 1, 2].map(|i| a[i].max(b[i]))),
                ) {
                    b.reach(lo, hi);
                }
                for ch in &changes {
                    b.apply(ch.cell, ch.material);
                }
                assert!(node.0.touched - before <= 2 * changes.len() as u64, "round {round}");
                // Within a batch at most the bricks non-empty before or after it are at once.
                let mut bricks: std::collections::HashSet<_> = cells.keys().map(|c| c.map(|v| v >> 2)).collect();
                for (c, m) in batch {
                    if m == 0 { cells.remove(&c) } else { cells.insert(c, m) };
                }
                bricks.extend(cells.keys().map(|c| c.map(|v| v >> 2)));
                most = most.max(bricks.len());
                let bricks: std::collections::HashSet<_> = cells.keys().map(|c| c.map(|v| v >> 2)).collect();
                let fresh = rebuilt(&cells);
                let kept = &node.0;
                assert!(kept.counts.len() <= most, "round {round}: pool of {} places", kept.counts.len());
                let (lo, hi) = kept.bounds();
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
