//! A storage: bricks of 4x4x4 cells aligned to multiples of 4, one per brick the bounds touch.
//! A brick holds a palette of its distinct cell values (0 among them for an empty cell) and, per
//! cell (x fastest, then y, then z), the index into it in the fewest bits the palette needs
//! (none for a palette of one), packed across words. Per brick the bricks array holds where
//! its words start in `data` and the palette's length; the palette comes first, then the indices.
use std::{collections::HashMap, sync::Arc};

use crate::edges::{
    voxel_volume::{self, VoxelVolume},
    world_changes,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

/// The side of a brick, in cells.
const BRICK: i32 = 4;

#[derive(Clone, Default)]
pub struct Bricks {
    /// Every non-empty cell (what the bricks are made from).
    cells: HashMap<[i32; 3], u16>,
    /// The bounds of the cells: lowest cell and cells a side (none: zero).
    min: [i32; 3],
    size: [i32; 3],
    /// The lowest brick (a cell's coordinates divided by 4, rounded down) and bricks a side.
    bmin: [i32; 3],
    bsize: [i32; 3],
    /// Per brick, row by row: its start in `data` and its palette's length.
    bricks: Vec<[u32; 2]>,
    /// Each brick's palette, then its packed indices.
    data: Vec<u32>,
}

/// The bits an index into a palette of `len` entries takes.
fn bits(len: u32) -> u32 {
    if len <= 1 { 0 } else { 32 - (len - 1).leading_zeros() }
}

/// A cell's place in its brick.
fn local(c: [i32; 3]) -> u32 {
    (((c[2] & 3) * 4 + (c[1] & 3)) * 4 + (c[0] & 3)) as u32
}

impl Bricks {
    /// The bricks made afresh from the cells.
    fn rebuild(&mut self) {
        let lo = self.cells.keys().copied().reduce(|a, b| [0, 1, 2].map(|i| a[i].min(b[i])));
        let hi = self.cells.keys().copied().reduce(|a, b| [0, 1, 2].map(|i| a[i].max(b[i])));
        let (Some(lo), Some(hi)) = (lo, hi) else {
            (self.min, self.size, self.bmin, self.bsize) = ([0; 3], [0; 3], [0; 3], [0; 3]);
            (self.bricks, self.data) = (vec![], vec![]);
            return;
        };
        self.min = lo;
        self.size = [0, 1, 2].map(|i| hi[i] - lo[i] + 1);
        self.bmin = lo.map(|v| v.div_euclid(BRICK));
        self.bsize = [0, 1, 2].map(|i| hi[i].div_euclid(BRICK) - self.bmin[i] + 1);
        let n = (self.bsize[0] * self.bsize[1] * self.bsize[2]) as usize;
        let mut held = vec![[0u16; 64]; n];
        for (&c, &m) in &self.cells {
            let b = [0, 1, 2].map(|a| c[a].div_euclid(BRICK) - self.bmin[a]);
            held[((b[2] * self.bsize[1] + b[1]) * self.bsize[0] + b[0]) as usize][local(c) as usize] = m;
        }
        let (mut bricks, mut data) = (vec![], vec![]);
        for cells in &held {
            let mut palette: Vec<u16> = vec![];
            let at: Vec<u32> = cells
                .iter()
                .map(|m| palette.iter().position(|p| p == m).unwrap_or_else(|| {
                    palette.push(*m);
                    palette.len() - 1
                }) as u32)
                .collect();
            bricks.push([data.len() as u32, palette.len() as u32]);
            data.extend(palette.iter().map(|&m| m as u32));
            let w = bits(palette.len() as u32);
            let first = data.len();
            data.resize(first + (64 * w as usize).div_ceil(32), 0);
            for (i, &p) in at.iter().enumerate().filter(|_| w > 0) {
                let bit = i * w as usize;
                let v = (p as u64) << (bit % 32);
                data[first + bit / 32] |= v as u32;
                if bit % 32 + w as usize > 32 {
                    data[first + bit / 32 + 1] |= (v >> 32) as u32;
                }
            }
        }
        (self.bricks, self.data) = (bricks, data);
    }
}

impl VoxelVolume for Bricks {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        (self.min, [0, 1, 2].map(|a| self.min[a] + self.size[a]))
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        let r = [0, 1, 2].map(|a| cell[a].wrapping_sub(self.min[a]));
        if (0..3).any(|a| r[a] < 0 || r[a] >= self.size[a]) {
            return 0;
        }
        let b = [0, 1, 2].map(|a| cell[a].div_euclid(BRICK) - self.bmin[a]);
        let [start, len] = self.bricks[((b[2] * self.bsize[1] + b[1]) * self.bsize[0] + b[0]) as usize];
        let w = bits(len) as usize;
        if w == 0 {
            return self.data[start as usize] as u16;
        }
        let bit = local(cell) as usize * w;
        let at = (start + len) as usize + bit / 32;
        let mut v = (self.data[at] >> (bit % 32)) as u64;
        if bit % 32 + w > 32 {
            v |= (self.data[at + 1] as u64) << (32 - bit % 32);
        }
        self.data[start as usize + (v & ((1 << w) - 1)) as usize] as u16
    }
}

/// The volume's functions in WGSL from the words [`Node::words`] gives. Bindings: min, size,
/// the lowest brick and bricks a side; per brick its start and palette length; the data.
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.box: array<i32, 12>;
@group(0) @binding($bind.1) var<storage, read_write> $self.bricks: array<u32>;
@group(0) @binding($bind.2) var<storage, read_write> $self.data: array<u32>;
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
    let b = (cell >> vec3<u32>(2u)) - vec3<i32>($self.box[6], $self.box[7], $self.box[8]);
    let e = u32((b.z * $self.box[10] + b.y) * $self.box[9] + b.x);
    let start = $self.bricks[2u * e];
    let len = $self.bricks[2u * e + 1u];
    if (len <= 1u) { return $self.data[start]; }
    let w = 32u - countLeadingZeros(len - 1u);
    let l = vec3<u32>(cell & vec3<i32>(3));
    let bit = ((l.z * 4u + l.y) * 4u + l.x) * w;
    let sh = bit % 32u;
    let at = start + len + bit / 32u;
    var v = $self.data[at] >> sh;
    if (sh + w > 32u) { v = v | ($self.data[at + 1u] << (32u - sh)); }
    return $self.data[start + (v & ((1u << w) - 1u))];
}
";
/// The bricks and a count of the updates that changed them.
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
                    let s = Arc::make_mut(&mut self.0);
                    for ch in changes.iter() {
                        if ch.material == 0 {
                            s.cells.remove(&ch.cell);
                        } else {
                            s.cells.insert(ch.cell, ch.material);
                        }
                    }
                    s.rebuild();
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
        let s = &self.0;
let head = [s.min, s.size, s.bmin, s.bsize].concat().into_iter().map(|v| v as u32).collect();
        vec![head, s.bricks.concat(), s.data.clone()]
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![world_changes::port("changes").asynchronous()],
        outputs: vec![voxel_volume::port("volume")],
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
            "Bricks of 4x4x4 cells, each a palette of its distinct values and per-cell indices of the fewest bits.",
            mr_core::node_maker(|_| Box::new(Node(Arc::default(), 0))),
        )
    }
}
