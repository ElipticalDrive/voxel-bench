//! A storage: the non-empty cells as an array sorted by Morton code (the bits of a cell's offset
//! from the lowest cell, interleaved, 21 per axis), looked up by binary search. Lossy by
//! design: a cell 2^21 or more from the lowest cell along an axis is not held, so it states
//! that it accepts only changes within 2^20 of the origin (`world_changes::NEAR_2_20`).
use std::{collections::HashMap, sync::Arc};

use crate::edges::{
    voxel_volume::{self, VoxelVolume},
    world_changes,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

/// The most an offset may be, exclusive (21 bits).
const SPAN: i32 = 1 << 21;

/// The Morton code of an offset: bit b of axis a at bit 3 b + a.
fn code(r: [i32; 3]) -> u64 {
    (0..21).fold(0, |c, b| (0..3).fold(c, |c, a| c | (((r[a] >> b) as u64 & 1) << (3 * b + a))))
}

#[derive(Clone, Default)]
pub struct Cells {
    /// Every non-empty cell (what the array is made from).
    cells: HashMap<[i32; 3], u16>,
    /// The bounds of the cells held: lowest cell and cells a side (none: zero).
    min: [i32; 3],
    size: [i32; 3],
    /// The cells held by Morton code: the code and the material.
    sorted: Vec<(u64, u16)>,
}

impl Cells {
    /// The array made afresh from the cells.
    fn rebuild(&mut self) {
        let lo = self.cells.keys().copied().reduce(|a, b| [0, 1, 2].map(|i| a[i].min(b[i])));
        let Some(lo) = lo else {
            (self.min, self.size, self.sorted) = ([0; 3], [0; 3], vec![]);
            return;
        };
        let held: Vec<_> = self
            .cells
            .iter()
            .map(|(c, &m)| ([0, 1, 2].map(|a| c[a] as i64 - lo[a] as i64), m))
            .filter(|(r, _)| r.iter().all(|&v| v < SPAN as i64))
            .map(|(r, m)| (r.map(|v| v as i32), m))
            .collect();
        let hi = held.iter().map(|c| c.0).fold([0; 3], |a, b| [0, 1, 2].map(|i| a[i].max(b[i])));
        self.min = lo;
        self.size = hi.map(|v| v + 1);
        self.sorted = held.iter().map(|&(r, m)| (code(r), m)).collect();
        self.sorted.sort_unstable();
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
        let c = code(r);
        self.sorted.binary_search_by_key(&c, |e| e.0).map_or(0, |i| self.sorted[i].1)
    }
}

/// The volume's functions in WGSL from the words [`Node::words`] gives. Bindings: min, size and
/// the number of cells; per cell its code (high word, low word) and material.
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
    let c = $self.code(vec3<u32>(r));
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

/// The array and a count of the updates that changed it.
pub struct Node(Arc<Cells>, u64);

/// Its volume, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn volume(node: &Node) -> Arc<Cells> {
    node.0.clone()
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        match f {
            0 => {
                let changes: &world_changes::Value = io.input(0);
                if !changes.is_empty() {
                    let c = Arc::make_mut(&mut self.0);
                    for ch in changes.iter() {
                        if ch.material == 0 {
                            c.cells.remove(&ch.cell);
                        } else {
                            c.cells.insert(ch.cell, ch.material);
                        }
                    }
                    c.rebuild();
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
        let c = &self.0;
        let mut head: Vec<u32> = [c.min, c.size].concat().into_iter().map(|v| v as u32).collect();
        head.extend([c.sorted.len() as u32, 0]);
        let sorted = c.sorted.iter().flat_map(|&(k, m)| [(k >> 32) as u32, k as u32, m as u32]).collect();
        vec![head, sorted]
    }
}

pub fn component() -> Component {
    Component {
        // It accepts only worlds spanning less than it holds.
        inputs: vec![
            world_changes::port("changes").asynchronous().within(world_changes::NEAR_2_20, &[]),
        ],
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
            "The non-empty cells sorted by Morton code, found by bisection.",
            mr_core::node_maker(|_| Box::new(Node(Arc::default(), 0))),
        )
    }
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
        t.cells.extend(ends.iter().enumerate().map(|(i, &c)| (c, i as u16 + 1)));
        t.rebuild();
        for (i, &c) in ends.iter().enumerate() {
            assert_eq!(t.material(c), i as u16 + 1, "end {i}");
        }
        assert_eq!(t.material([lo + 1, lo, lo]), 0);
        assert_eq!(t.bounds(), ([lo; 3], [hi + 1; 3]));
    }
}
