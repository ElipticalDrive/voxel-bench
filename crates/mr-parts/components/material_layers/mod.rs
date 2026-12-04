//! A storage: per material in use, one layer, a hash set of the cells holding it (on the GPU,
//! an open-addressing table per layer, at most half full); a lookup asks the layers one by
//! one, lowest material first, until one holds the cell. The worst case made on purpose for
//! many materials: a lookup costs up to one probe per material in use (every empty cell costs
//! them all), so with few materials it is about a hash of cells and with hundreds it falls far
//! behind every storage whose lookup does not depend on the materials, a case that flips
//! rankings made with few. A change asks the layers for the cell's old material (one probe per
//! layer), then edits two layers, so an update costs the changes alone, times the layers; the
//! GPU's tables are laid out anew after each update. It offers no `empty` (nothing in it knows
//! a box empty but by asking every cell of every layer).
use std::{collections::HashSet, sync::Arc};

use crate::edges::{
    voxel_volume::{self, VoxelVolume},
    world_changes::{self, Change},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

#[derive(Clone, Default)]
pub struct Layers {
    /// Per material in use, lowest first, the cells holding it.
    layers: Vec<(u16, HashSet<[i32; 3]>)>,
    /// A box holding every non-empty cell, loose after cells are emptied (none: zero).
    min: [i32; 3],
    max: [i32; 3],
}

/// The table's slot for `cell` to start probing at; `room` is a power of two. The WGSL `hash`
/// is the same.
fn first_slot(cell: [i32; 3], room: usize) -> usize {
    let h = (cell[0] as u32).wrapping_mul(73856093) ^ (cell[1] as u32).wrapping_mul(19349663) ^ (cell[2] as u32).wrapping_mul(83492791);
    h as usize & (room - 1)
}

impl Layers {
    fn apply(&mut self, ch: &Change) {
        if let Some(i) = self.layers.iter_mut().position(|(_, cells)| cells.remove(&ch.cell))
            && self.layers[i].1.is_empty()
        {
            self.layers.remove(i);
        }
        if ch.material == 0 {
            if self.layers.is_empty() {
                (self.min, self.max) = ([0; 3], [0; 3]);
            }
            return;
        }
        if self.layers.is_empty() {
            (self.min, self.max) = (ch.cell, ch.cell.map(|v| v + 1));
        } else {
            self.min = [0, 1, 2].map(|a| self.min[a].min(ch.cell[a]));
            self.max = [0, 1, 2].map(|a| self.max[a].max(ch.cell[a] + 1));
        }
        let i = match self.layers.binary_search_by_key(&ch.material, |l| l.0) {
            Ok(i) => i,
            Err(i) => {
                self.layers.insert(i, (ch.material, HashSet::new()));
                i
            }
        };
        self.layers[i].1.insert(ch.cell);
    }
}

impl VoxelVolume for Layers {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        (self.min, self.max)
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        self.layers.iter().find(|(_, cells)| cells.contains(&cell)).map_or(0, |l| l.0)
    }
}

/// The volume's functions in WGSL from the words [`Node::words`] gives. Bindings: min, max and
/// the number of layers; per layer its material, its first slot and its room (slots, a power
/// of two); per slot a cell and 1 if it holds one (0: free).
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.head: array<i32, 8>;
@group(0) @binding($bind.1) var<storage, read_write> $self.layers: array<u32>;
@group(0) @binding($bind.2) var<storage, read_write> $self.slots: array<i32>;
fn $self.hash(c: vec3<i32>) -> u32 {
    let u = bitcast<vec3<u32>>(c);
    return (u.x * 73856093u) ^ (u.y * 19349663u) ^ (u.z * 83492791u);
}
// Whether the layer whose table starts at slot `first` with `room` slots holds `cell`.
fn $self.holds(first: u32, room: u32, cell: vec3<i32>) -> bool {
    var s = $self.hash(cell) & (room - 1u);
    for (var probe = 0u; probe < room; probe++) {
        let at = 4u * (first + s);
        if ($self.slots[at + 3u] == 0) { return false; }
        if (all(vec3<i32>($self.slots[at], $self.slots[at + 1u], $self.slots[at + 2u]) == cell)) { return true; }
        s = (s + 1u) & (room - 1u);
    }
    return false;
}
fn $self.volume.bounds_min() -> vec3<i32> {
    return vec3<i32>($self.head[0], $self.head[1], $self.head[2]);
}
fn $self.volume.bounds_max() -> vec3<i32> {
    return vec3<i32>($self.head[3], $self.head[4], $self.head[5]);
}
fn $self.volume.material(cell: vec3<i32>) -> u32 {
    for (var l = 0u; l < u32($self.head[6]); l++) {
        if ($self.holds($self.layers[3u * l + 1u], $self.layers[3u * l + 2u], cell)) { return $self.layers[3u * l]; }
    }
    return 0u;
}
";

/// The layers and a count of the updates that changed them.
pub struct Node(Arc<Layers>, u64);

/// Its volume, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn volume(node: &Node) -> Arc<Layers> {
    node.0.clone()
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        match f {
            0 => {
                let changes: &world_changes::Value = io.input(0);
                if !changes.is_empty() {
                    let l = Arc::make_mut(&mut self.0);
                    for ch in changes.iter() {
                        l.apply(ch);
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
        let l = &self.0;
        let (mut layers, mut slots) = (vec![], vec![]);
        for (m, cells) in &l.layers {
            let (first, room) = (slots.len() / 4, (2 * cells.len()).next_power_of_two().max(4));
            layers.extend([*m as u32, first as u32, room as u32]);
            slots.resize(slots.len() + 4 * room, 0u32);
            let mut sorted: Vec<_> = cells.iter().copied().collect();
            sorted.sort_unstable();
            for c in sorted {
                let mut s = first_slot(c, room);
                while slots[4 * (first + s) + 3] != 0 {
                    s = (s + 1) & (room - 1);
                }
                slots[4 * (first + s)..4 * (first + s) + 4].copy_from_slice(&[c[0] as u32, c[1] as u32, c[2] as u32, 1]);
            }
        }
        if layers.is_empty() {
            (layers, slots) = (vec![0; 3], vec![0; 4]);
        }
        let head = l.min.iter().chain(&l.max).map(|&v| v as u32).chain([l.layers.len() as u32, 0]).collect();
        vec![head, layers, slots]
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
            "One hash set of cells per material in use, asked material by material: the worst case for many materials.",
            mr_core::node_maker(|_| Box::new(Node(Arc::default(), 0))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// Random changes over a few frames (cells set, set anew to another material and emptied)
    /// agree with a map of the cells: every material, one layer per material in use, the
    /// bounds holding every cell.
    #[test]
    fn it_agrees_with_a_map_of_the_cells() {
        let mut seed = 13u32;
        let mut next = |n: u32| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed % n
        };
        let mut l = Layers::default();
        let mut want: HashMap<[i32; 3], u16> = HashMap::new();
        for _ in 0..6 {
            for _ in 0..800 {
                let cell = [0; 3].map(|_: i32| next(24) as i32 - 12);
                let material = if next(3) == 0 { 0 } else { next(40) as u16 + 1 };
                l.apply(&Change { cell, material });
                if material == 0 { want.remove(&cell) } else { want.insert(cell, material) };
            }
            let mut used: Vec<u16> = want.values().copied().collect();
            used.sort_unstable();
            used.dedup();
            assert_eq!(l.layers.iter().map(|x| x.0).collect::<Vec<_>>(), used);
            let (lo, hi) = l.bounds();
            for _ in 0..3000 {
                let cell = [0; 3].map(|_: i32| next(30) as i32 - 15);
                let m = want.get(&cell).copied().unwrap_or(0);
                assert_eq!(l.material(cell), m, "{cell:?}");
                if m != 0 {
                    assert!((0..3).all(|a| lo[a] <= cell[a] && cell[a] < hi[a]), "{cell:?} outside");
                }
            }
        }
    }
}
