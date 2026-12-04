//! A storage: the non-empty cells in two cuckoo hash tables (Pagh and Rodler, 2001; on the
//! GPU Alcantara et al., 2009): every cell lies in one of two slots, one per hash function,
//! so a lookup reads at most two slots. Holds full cells: no region, not lossy.
use std::{collections::HashMap, sync::Arc};

use crate::edges::{
    voxel_volume::{self, VoxelVolume},
    world_changes,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

const MULTIPLIERS: [u32; 3] = [73_856_093, 19_349_663, 83_492_791];
const SEEDS: [u32; 2] = [0x5bd1_e995, 0x27d4_eb2f];
const FINAL: u32 = 0x9E37_79B1;

/// Hash function `i` (the card's, with its mixing chained) of a cell for tables of `m` slots (a power of two) and `seed`: its top
/// log2(m) bits (0 when m = 1).
fn hash(i: usize, c: [i32; 3], m: usize, seed: u32) -> usize {
    // Chained, not the plain xor of three products: that gives one value to many cells of a
    // small grid, and no table can part two cells of equal hash values.
    let x = (0..3).fold(SEEDS[i].wrapping_add(seed), |h, a| {
        let h = (h ^ c[a] as u32).wrapping_mul(MULTIPLIERS[a]);
        h ^ (h >> 15)
    });
    let h = x.wrapping_mul(FINAL);
    let bits = m.trailing_zeros();
    if bits == 0 { 0 } else { (h >> (32 - bits)) as usize }
}

#[derive(Clone, Default)]
pub struct Cells {
    /// Every non-empty cell (what the tables are made from).
    cells: HashMap<[i32; 3], u16>,
    /// The bounds of the cells held: lowest cell and cells a side (none: zero).
    min: [i32; 3],
    size: [i32; 3],
    /// Slots per table (a power of two) and the seed of the hash functions.
    m: usize,
    seed: u32,
    /// The two tables, one after the other (2 m slots): cell and material, material 0 free.
    slots: Vec<([i32; 3], u16)>,
}

impl Cells {
    /// Tables of `m` slots with `seed`, or none if some cell found no place in time.
    fn attempt(&self, m: usize, seed: u32) -> Option<Vec<([i32; 3], u16)>> {
        let mut slots = vec![([0; 3], 0u16); 2 * m];
        let limit = 32 + 4 * m.trailing_zeros() as usize;
        for (&c, &mat) in &self.cells {
            let mut cur = (c, mat);
            let mut t = 0;
            let mut placed = false;
            for _ in 0..=limit {
                let at = t * m + hash(t, cur.0, m, seed);
                if slots[at].1 == 0 {
                    slots[at] = cur;
                    placed = true;
                    break;
                }
                cur = std::mem::replace(&mut slots[at], cur);
                t = 1 - t;
            }
            if !placed {
                return None;
            }
        }
        Some(slots)
    }

    /// The tables made afresh from the cells.
    fn rebuild(&mut self) {
        let lo = self.cells.keys().copied().reduce(|a, b| [0, 1, 2].map(|i| a[i].min(b[i])));
        let hi = self.cells.keys().copied().reduce(|a, b| [0, 1, 2].map(|i| a[i].max(b[i])));
        let (Some(lo), Some(hi)) = (lo, hi) else {
            *self = Cells { cells: std::mem::take(&mut self.cells), ..Cells::default() };
            return;
        };
        self.min = lo;
        self.size = [0, 1, 2].map(|a| (hi[a] as i64 - lo[a] as i64 + 1).min(i32::MAX as i64) as i32);
        let mut m = self.cells.len().max(1).next_power_of_two();
        loop {
            for seed in 0..8 {
                if let Some(slots) = self.attempt(m, seed) {
                    (self.m, self.seed, self.slots) = (m, seed, slots);
                    return;
                }
            }
            m *= 2;
            assert!(m <= 1 << 28, "cuckoo_cells: no table found for {} cells", self.cells.len());
        }
    }
}

impl VoxelVolume for Cells {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        (self.min, [0, 1, 2].map(|a| self.min[a].saturating_add(self.size[a])))
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        if self.m == 0 {
            return 0;
        }
        for t in 0..2 {
            let s = &self.slots[t * self.m + hash(t, cell, self.m, self.seed)];
            if s.1 != 0 && s.0 == cell {
                return s.1;
            }
        }
        0
    }
}

/// The volume's functions in WGSL from the words [`Node::words`] gives. Bindings: min, size,
/// slots per table and the seed; the two tables, a slot being x, y, z and the material.
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.box: array<i32, 8>;
@group(0) @binding($bind.1) var<storage, read_write> $self.slots: array<u32>;
fn $self.hash(i: u32, c: vec3<i32>) -> u32 {
    let m = u32($self.box[6]);
    var s = 0x5bd1e995u;
    if (i == 1u) { s = 0x27d4eb2fu; }
    let u = vec3<u32>(c);
    var x = s + u32($self.box[7]);
    x = (x ^ u.x) * 73856093u;
    x = x ^ (x >> 15u);
    x = (x ^ u.y) * 19349663u;
    x = x ^ (x >> 15u);
    x = (x ^ u.z) * 83492791u;
    x = x ^ (x >> 15u);
    let h = x * 0x9E3779B1u;
    let bits = countTrailingZeros(m);
    if (bits == 0u) { return 0u; }
    return h >> (32u - bits);
}
fn $self.volume.bounds_min() -> vec3<i32> {
    return vec3<i32>($self.box[0], $self.box[1], $self.box[2]);
}
fn $self.volume.bounds_max() -> vec3<i32> {
    return $self.volume.bounds_min() + vec3<i32>($self.box[3], $self.box[4], $self.box[5]);
}
fn $self.volume.material(cell: vec3<i32>) -> u32 {
    let m = u32($self.box[6]);
    if (m == 0u) { return 0u; }
    for (var t = 0u; t < 2u; t++) {
        let at = 4u * (t * m + $self.hash(t, cell));
        let mat = $self.slots[at + 3u];
        if (mat != 0u
            && $self.slots[at] == u32(cell.x)
            && $self.slots[at + 1u] == u32(cell.y)
            && $self.slots[at + 2u] == u32(cell.z)) {
            return mat;
        }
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
        head.extend([c.m as u32, c.seed]);
        let slots = c.slots.iter().flat_map(|&(c, m)| [c[0] as u32, c[1] as u32, c[2] as u32, m as u32]);
        vec![head, slots.collect()]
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
            "The non-empty cells in two cuckoo hash tables: a lookup reads at most two slots.",
            mr_core::node_maker(|_| Box::new(Node(Arc::default(), 0))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mr_testing::same_bits::{Made, same_bits};

    fn made(cells: &[([i32; 3], u16)]) -> Cells {
        let mut t = Cells::default();
        t.cells.extend(cells.iter().copied());
        t.rebuild();
        t
    }

    #[test]
    fn it_gives_the_materials_of_the_reference() {
        let answers = same_bits(
            200,
            5,
            |m: &mut Made, _| {
                let cells = m.cells([-4; 3], [5; 3], 1, 3, 7);
                let asked: Vec<[i32; 3]> =
                    (0..64).map(|_| [0, 1, 2].map(|_| m.below(11) as i32 - 5)).collect();
                (cells, asked)
            },
            |(cells, asked)| {
                let t = made(cells);
                (t.bounds(), asked.iter().map(|&c| t.material(c)).collect::<Vec<_>>())
            },
            |(cells, asked)| {
                let g = voxel_volume::Given { bounds: ([-4; 3], [5; 3]), cells: cells.clone() };
                let ours = made(cells).bounds();
                // The reference's bounds may be larger; ours must hold every cell.
                let (lo, hi) = ours;
                assert!(cells.iter().all(|(c, _)| (0..3).all(|a| lo[a] <= c[a] && c[a] < hi[a])));
                (ours, asked.iter().map(|&c| g.material(c)).collect::<Vec<_>>())
            },
        );
        assert!(answers.iter().any(|a| a.1.iter().any(|&m| m != 0)));
        assert!(answers.iter().any(|a| a.1.contains(&0)));
    }

    #[test]
    fn it_says_empty_only_where_it_is() {
        let mut m = Made::new(9);
        for _ in 0..200 {
            let cells = m.cells([-4; 3], [5; 3], 1, 6, 3);
            let given = voxel_volume::Given { bounds: ([-4; 3], [5; 3]), cells: cells.clone() };
            let t = made(&cells);
            let c: Vec<[i32; 3]> = (0..2).map(|_| [0, 1, 2].map(|_| m.below(11) as i32 - 5)).collect();
            let lo = [0, 1, 2].map(|a| c[0][a].min(c[1][a]));
            let hi = [0, 1, 2].map(|a| c[0][a].max(c[1][a]));
            assert!(!(t.empty(lo, hi) && !voxel_volume::empty_adapted(&given, lo, hi)));
        }
    }

    #[test]
    fn it_holds_no_cells_at_all() {
        let t = made(&[]);
        let (lo, hi) = t.bounds();
        assert!((0..3).any(|a| hi[a] <= lo[a]));
        assert_eq!(t.material([0; 3]), 0);
    }

    #[test]
    fn it_holds_one_cell_and_the_far_ends() {
        let t = made(&[([-1, 0, 0], 3), ([0, 0, 0], 4)]);
        assert_eq!((t.material([-1, 0, 0]), t.material([0, 0, 0]), t.material([1, 0, 0])), (3, 4, 0));
        let t = made(&[([0; 3], 1)]);
        assert_eq!((t.material([0; 3]), t.material([1, 0, 0])), (1, 0));
        let (lo, hi) = (-(1 << 20), (1 << 20) - 1);
        let ends = [[lo; 3], [hi; 3], [lo, hi, 0]];
        let t = made(&ends.iter().enumerate().map(|(i, &c)| (c, i as u16 + 1)).collect::<Vec<_>>());
        for (i, &c) in ends.iter().enumerate() {
            assert_eq!(t.material(c), i as u16 + 1);
        }
        assert_eq!(t.bounds(), ([lo; 3], [hi + 1; 3]));
    }

    #[test]
    fn it_finds_five_thousand_cells() {
        let mut m = Made::new(1);
        let cells = m.cells([0; 3], [20; 3], 5000, 8000, 5);
        assert!(cells.len() > 4000);
        let t = made(&cells);
        for &(c, mat) in &cells {
            assert_eq!(t.material(c), mat);
        }
        assert_eq!(t.material([20, 0, 0]), 0);
    }
}
