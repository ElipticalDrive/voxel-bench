//! A storage: a dense box of cells (x fastest, then y, then z) holding in each word the
//! material (low 16 bits) and, for an empty cell, the Chebyshev distance to the nearest
//! non-empty cell of the box (high 16 bits, held at 65535 beyond; an occupied cell: 0). It
//! offers `empty` from the distance of the box's middle cell: if the cube of that radius around
//! it holds the box, the box is empty; otherwise it answers non-empty (a bound, not exact).
use std::{collections::HashMap, sync::Arc};

use crate::edges::{
    voxel_volume::{self, VoxelVolume},
    world_changes,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

#[derive(Clone, Default)]
pub struct Grid {
    /// Every non-empty cell (what the grid is made from).
    cells: HashMap<[i32; 3], u16>,
    /// The bounds of the cells: lowest cell and cells a side (none: zero).
    min: [i32; 3],
    size: [i32; 3],
    /// Per cell of the box: distance << 16 | material.
    words: Vec<u32>,
}

impl Grid {
    fn index(&self, r: [i32; 3]) -> usize {
        ((r[2] * self.size[1] + r[1]) * self.size[0] + r[0]) as usize
    }

    /// The grid made afresh from the cells, the distances by a breadth-first sweep outwards
    /// from the non-empty cells through the 26 neighbours.
    fn rebuild(&mut self) {
        let lo = self.cells.keys().copied().reduce(|a, b| [0, 1, 2].map(|i| a[i].min(b[i])));
        let hi = self.cells.keys().copied().reduce(|a, b| [0, 1, 2].map(|i| a[i].max(b[i])));
        let (Some(lo), Some(hi)) = (lo, hi) else {
            (self.min, self.size, self.words) = ([0; 3], [0; 3], vec![]);
            return;
        };
        self.min = lo;
        self.size = [0, 1, 2].map(|i| hi[i] - lo[i] + 1);
        let mut words = vec![u32::MAX << 16; (self.size[0] * self.size[1] * self.size[2]) as usize];
        let mut frontier = vec![];
        for (c, &m) in &self.cells {
            let r = [0, 1, 2].map(|a| c[a] - lo[a]);
            words[self.index(r)] = m as u32;
            frontier.push(r);
        }
        let mut d = 0u32;
        while !frontier.is_empty() && d < 65535 {
            d += 1;
            let mut next = vec![];
            for r in frontier {
                for k in 0..27 {
                    let n = [r[0] + k % 3 - 1, r[1] + k / 3 % 3 - 1, r[2] + k / 9 - 1];
                    if (0..3).any(|a| n[a] < 0 || n[a] >= self.size[a]) {
                        continue;
                    }
                    let i = self.index(n);
                    if words[i] >> 16 == 0xffff && words[i] & 0xffff == 0 {
                        words[i] = d << 16;
                        next.push(n);
                    }
                }
            }
            frontier = next;
        }
        self.words = words;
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
/// The grid and a count of the updates that changed it.
pub struct Node(Arc<Grid>, u64);

/// Its volume, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn volume(node: &Node) -> Arc<Grid> {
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
let head = [s.min, s.size].concat().into_iter().map(|v| v as u32).collect();
        vec![head, s.words.clone()]
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![world_changes::port("changes").asynchronous()],
        outputs: vec![voxel_volume::port("volume").offers("empty")],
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
            "A dense grid keeping per empty cell its Chebyshev distance to the nearest non-empty cell.",
            mr_core::node_maker(|_| Box::new(Node(Arc::default(), 0))),
        )
    }
}
