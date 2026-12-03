//! A storage: a hash map from cell to material, holding only non-empty cells, with their
//! bounding box kept as changes arrive. On a GPU: an open-addressing table, at most half full,
//! grown by readback.
use std::{collections::HashMap, sync::Arc};

use crate::edges::{
    voxel_volume::{self, VoxelVolume},
    world_changes,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

#[derive(Clone, Default)]
pub struct Cells {
    map: HashMap<[i32; 3], u16>,
    /// The bounds of `map`'s cells; may be loose after cells are emptied.
    min: [i32; 3],
    max: [i32; 3],
}

impl VoxelVolume for Cells {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        (self.min, self.max)
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        self.map.get(&cell).copied().unwrap_or(0)
    }
}

/// The table's slot for `cell` to start probing at; `room` is a power of two. The WGSL `hash`
/// is the same.
fn first_slot(cell: [i32; 3], room: usize) -> usize {
    let h = (cell[0] as u32).wrapping_mul(73856093) ^ (cell[1] as u32).wrapping_mul(19349663) ^ (cell[2] as u32).wrapping_mul(83492791);
    h as usize & (room - 1)
}

/// The GPU table holding `cells` with room for `more`, in the bindings [`WGSL`] declares.
fn table(cells: &[([i32; 3], u16)], min: [i32; 3], max: [i32; 3], more: usize) -> Vec<Vec<u32>> {
    let room = (4 * (cells.len() + more)).next_power_of_two().max(64);
    let mut state = vec![0u32; room];
    let mut words = vec![0u32; 4 * room];
    for &(cell, material) in cells {
        let mut s = first_slot(cell, room);
        while state[s] != 0 {
            s = (s + 1) & (room - 1);
        }
        state[s] = 2;
        words[4 * s..4 * s + 4].copy_from_slice(&[cell[0] as u32, cell[1] as u32, cell[2] as u32, material as u32]);
    }
    let head = min.iter().chain(&max).map(|&v| v as u32).chain([cells.len() as u32, 0]).collect();
    vec![head, state, words]
}

/// The table in WGSL. Bindings: the bounds (min, max), the number of claimed slots and the
/// number of cells that found no room (which [`Node::grow`] reads); per slot its state (0
/// free, 1 being claimed, 2 holding a cell); per slot the cell and its material (0 = emptied).
/// A slot claimed during this call never holds the caller's cell (a frame's changes are a
/// set), so probing skips slots in state 1 without waiting for them.
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.head: array<atomic<i32>, 8>;
@group(0) @binding($bind.1) var<storage, read_write> $self.state: array<atomic<u32>>;
@group(0) @binding($bind.2) var<storage, read_write> $self.cells: array<i32>;
fn $self.hash(c: vec3<i32>) -> u32 {
    let u = bitcast<vec3<u32>>(c);
    return (u.x * 73856093u) ^ (u.y * 19349663u) ^ (u.z * 83492791u);
}
fn $self.holds(s: u32, c: vec3<i32>) -> bool {
    return $self.cells[4u * s] == c.x && $self.cells[4u * s + 1u] == c.y && $self.cells[4u * s + 2u] == c.z;
}
fn $self.include(c: vec3<i32>) {
    atomicMin(&$self.head[0], c.x);
    atomicMin(&$self.head[1], c.y);
    atomicMin(&$self.head[2], c.z);
    atomicMax(&$self.head[3], c.x + 1);
    atomicMax(&$self.head[4], c.y + 1);
    atomicMax(&$self.head[5], c.z + 1);
}
fn $self.update(i: u32, count: u32, screen: vec2<u32>, ch: Change) {
    let cell = vec3<i32>(ch.cx, ch.cy, ch.cz);
    let room = $len.1;
    var s = $self.hash(cell) & (room - 1u);
    var counted = false;
    // At most half the slots are claimed, so a free one comes within `room` probes; a weak
    // exchange failing spuriously retries the same slot, within the bound too.
    for (var probe = 0u; probe < 2u * room; probe++) {
        let st = atomicLoad(&$self.state[s]);
        if (st == 2u && $self.holds(s, cell)) {
            $self.cells[4u * s + 3u] = i32(ch.material);
            if (ch.material != 0u) { $self.include(cell); }
            return;
        }
        if (st == 0u) {
            if (ch.material == 0u) { return; }
            if (!counted) {
                if (u32(atomicAdd(&$self.head[6], 1)) >= room / 2u) {
                    atomicSub(&$self.head[6], 1);
                    atomicAdd(&$self.head[7], 1);
                    return;
                }
                counted = true;
            }
            let r = atomicCompareExchangeWeak(&$self.state[s], 0u, 1u);
            if (r.exchanged) {
                $self.cells[4u * s] = cell.x;
                $self.cells[4u * s + 1u] = cell.y;
                $self.cells[4u * s + 2u] = cell.z;
                $self.cells[4u * s + 3u] = i32(ch.material);
                atomicStore(&$self.state[s], 2u);
                $self.include(cell);
                return;
            }
            if (r.old_value == 0u) { continue; }
        }
        s = (s + 1u) & (room - 1u);
    }
    if (counted) { atomicSub(&$self.head[6], 1); }
    atomicAdd(&$self.head[7], 1);
}
fn $self.volume.bounds_min() -> vec3<i32> {
    return vec3<i32>(atomicLoad(&$self.head[0]), atomicLoad(&$self.head[1]), atomicLoad(&$self.head[2]));
}
fn $self.volume.bounds_max() -> vec3<i32> {
    return vec3<i32>(atomicLoad(&$self.head[3]), atomicLoad(&$self.head[4]), atomicLoad(&$self.head[5]));
}
fn $self.volume.material(cell: vec3<i32>) -> u32 {
    if (any(cell < $self.volume.bounds_min()) || any(cell >= $self.volume.bounds_max())) { return 0u; }
    let room = $len.1;
    var s = $self.hash(cell) & (room - 1u);
    for (var probe = 0u; probe < room; probe++) {
        let st = atomicLoad(&$self.state[s]);
        if (st == 0u) { return 0u; }
        if (st == 2u && $self.holds(s, cell)) { return u32($self.cells[4u * s + 3u]); }
        s = (s + 1u) & (room - 1u);
    }
    return 0u;
}
";

/// The cells and a count of the updates that changed them.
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
                if changes.is_empty() {
                    return;
                }
                self.1 += 1;
                let cells = Arc::make_mut(&mut self.0);
                for ch in changes.iter() {
                    if ch.material == 0 {
                        cells.map.remove(&ch.cell);
                        continue;
                    }
                    if cells.map.is_empty() {
                        (cells.min, cells.max) = (ch.cell, ch.cell.map(|v| v + 1));
                    }
                    cells.min = [0, 1, 2].map(|a| cells.min[a].min(ch.cell[a]));
                    cells.max = [0, 1, 2].map(|a| cells.max[a].max(ch.cell[a] + 1));
                    cells.map.insert(ch.cell, ch.material);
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
        let cells: Vec<_> = c.map.iter().map(|(&k, &v)| (k, v)).collect();
        // An empty map's bounds: an empty box that any cell widens.
        let (min, max) = if cells.is_empty() { ([i32::MAX; 3], [i32::MIN; 3]) } else { (c.min, c.max) };
        table(&cells, min, max, 0)
    }
    fn grow(&mut self, read: &mut dyn FnMut(usize) -> Vec<u32>) -> Option<Vec<Vec<u32>>> {
        let head: Vec<i32> = read(0).into_iter().map(|w| w as i32).collect();
        if head[7] == 0 {
            return None;
        }
        // The cells as the GPU has them, in a table with room for those that found none.
        let cells = held(&read(1), &read(2));
        self.1 += 1;
        Some(table(&cells, [head[0], head[1], head[2]], [head[3], head[4], head[5]], head[7] as usize))
    }
    fn grow_reads(&self) -> Vec<usize> {
        vec![0]
    }
    fn takes_words(&self) -> bool {
        true
    }
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        let head: Vec<i32> = words[0].iter().map(|&w| w as i32).collect();
        let map: HashMap<_, _> = held(&words[1], &words[2]).into_iter().collect();
        let (min, max) = ([head[0], head[1], head[2]], [head[3], head[4], head[5]]);
        self.0 = Arc::new(Cells { map, min, max });
        self.1 += 1;
    }
}

/// The non-empty cells a table holds, from its slot states and slots.
fn held(state: &[u32], words: &[u32]) -> Vec<([i32; 3], u16)> {
    (0..state.len())
        .filter(|&s| state[s] == 2 && words[4 * s + 3] != 0)
        .map(|s| ([0, 1, 2].map(|a| words[4 * s + a] as i32), words[4 * s + 3] as u16))
        .collect()
}

pub fn component() -> Component {
    Component {
        doc: "A hash map of the non-empty cells.",
        inputs: vec![world_changes::port("changes").asynchronous()],
        outputs: vec![voxel_volume::port("volume")],
        knobs: vec![],
        functions: vec![
            FnDecl {
                name: "update",
                domain: Domain::Items { input: 0 },
                reads: vec![Read::Input { input: 0, how: Access::AtOwn }, Read::State],
                writes: vec![Write::State],
                pure: true,
                apis: vec!["scalar", "wgsl"],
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
