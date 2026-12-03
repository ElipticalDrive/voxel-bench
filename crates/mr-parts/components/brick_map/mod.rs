//! A storage in two levels: a top grid over the bricks (aligned cubes of 4 cells a side) the
//! bounds touch, each entry empty or naming a brick of 64 cells in a pool. A lookup goes down
//! both levels; with its type's cursor it remembers the brick it went down to last, so lookups
//! along a ray inside one brick skip the top level. It offers `empty` (brick by brick) and the
//! cursor.
use std::{collections::HashMap, sync::Arc};

use crate::edges::{
    voxel_volume::{self, VoxelVolume},
    world_changes,
};
use mr_core::{Access, Component, Cursor, CursorValue, Domain, DynNode, FnDecl, Io, Out, Read, Write};

#[derive(Clone, Default)]
pub struct Bricks {
    /// Every non-empty cell (what the levels are made from).
    cells: HashMap<[i32; 3], u16>,
    /// The bounds of the cells: lowest cell and cells a side (none: zero).
    min: [i32; 3],
    size: [i32; 3],
    /// The bricks the bounds touch: the lowest (a cell's coordinates divided by 4, rounded
    /// down) and how many a side.
    bmin: [i32; 3],
    bsize: [i32; 3],
    /// Per brick, row by row: 0 if empty, else 1 + its place in `pool`.
    top: Vec<u32>,
    /// 64 materials per non-empty brick, row by row inside it.
    pool: Vec<u32>,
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
    /// The levels made afresh from the cells.
    fn rebuild(&mut self) {
        let mut cells: Vec<_> = self.cells.iter().map(|(&c, &m)| (c, m)).collect();
        cells.sort_unstable();
        let lo = cells.iter().map(|c| c.0).reduce(|a, b| [0, 1, 2].map(|i| a[i].min(b[i])));
        let hi = cells.iter().map(|c| c.0).reduce(|a, b| [0, 1, 2].map(|i| a[i].max(b[i])));
        let (Some(lo), Some(hi)) = (lo, hi) else {
            (self.min, self.size, self.bmin, self.bsize, self.top, self.pool) = ([0; 3], [0; 3], [0; 3], [0; 3], vec![], vec![]);
            return;
        };
        self.min = lo;
        self.size = [0, 1, 2].map(|i| hi[i] - lo[i] + 1);
        self.bmin = lo.map(|v| v >> 2);
        self.bsize = [0, 1, 2].map(|i| (hi[i] >> 2) - self.bmin[i] + 1);
        self.top = vec![0; (self.bsize[0] * self.bsize[1] * self.bsize[2]) as usize];
        self.pool = vec![];
        for (c, m) in cells {
            let b = self.brick_index(c.map(|v| v >> 2)).expect("inside the bricks");
            if self.top[b] == 0 {
                self.pool.extend([0; 64]);
                self.top[b] = (self.pool.len() / 64) as u32;
            }
            self.pool[(self.top[b] as usize - 1) * 64 + local(c)] = m as u32;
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
                    for ch in changes.iter() {
                        if ch.material == 0 {
                            b.cells.remove(&ch.cell);
                        } else {
                            b.cells.insert(ch.cell, ch.material);
                        }
                    }
                    b.rebuild();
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
        doc: "Two levels: a top grid of 4x4x4 bricks, each empty or one of a pool; lookups resume from a cursor.",
        inputs: vec![world_changes::port("changes").asynchronous()],
        outputs: vec![voxel_volume::port("volume").offers("empty").offers("cursor")],
        knobs: vec![],
        functions: vec![
            FnDecl {
                name: "update",
                domain: Domain::Once,
                reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::State],
                writes: vec![Write::State],
                pure: true,
                apis: vec!["scalar"],
            },
            FnDecl {
                name: "volume",
                domain: Domain::Open,
                reads: vec![Read::State],
                writes: vec![Write::Output { port: 0, how: Out::Callable }],
                pure: true,
                apis: vec!["scalar", "wgsl"],
            },
        ],
        new: mr_core::node_maker(|_| Box::new(Node(Arc::default(), 0))),
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{volume}"))],
        meta: &[("is", "technique")],
        known: mr_core::known_maker(mr_core::known::none),
        cases: Default::default(),
    }
}
