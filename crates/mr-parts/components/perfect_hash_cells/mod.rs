//! A storage: the non-empty cells in a perfect spatial hash (Lefebvre and Hoppe, 2006): a hash
//! table H with no collisions, made so by a small table Phi of offsets; a lookup reads one
//! entry of Phi and one slot of H. Holds full cells: no region, not lossy.
use std::{collections::HashMap, sync::Arc};

use crate::edges::{
    voxel_volume::{self, VoxelVolume},
    world_changes,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

fn gcd(a: usize, b: usize) -> usize {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// The least integer whose cube is at least `n` (at least 1).
fn cube_root_up(n: usize) -> usize {
    (1..).find(|k| k * k * k >= n).unwrap_or(1)
}

/// The cell's position modulo `n` per axis (never negative).
fn wrap(c: [i32; 3], n: usize) -> [usize; 3] {
    c.map(|v| v.rem_euclid(n as i32) as usize)
}

/// The index of a position in a cube of `n` a side.
fn index(p: [usize; 3], n: usize) -> usize {
    p[0] + n * (p[1] + n * p[2])
}

#[derive(Clone, Default)]
pub struct Cells {
    /// Every non-empty cell (what the tables are made from).
    cells: HashMap<[i32; 3], u16>,
    /// The bounds of the cells held: lowest cell and cells a side (none: zero).
    min: [i32; 3],
    size: [i32; 3],
    /// H is m^3 slots, Phi r^3 offsets.
    m: usize,
    r: usize,
    /// Per entry of Phi the offset of its group, per axis (below m).
    phi: Vec<[u32; 3]>,
    /// H: cell and material, material 0 free.
    slots: Vec<([i32; 3], u16)>,
}

/// The slot in H of `c` for the offset `o`: (c mod m + o) mod m per axis.
fn landing(c: [i32; 3], o: [usize; 3], m: usize) -> usize {
    let p = wrap(c, m);
    index([0, 1, 2].map(|a| (p[a] + o[a]) % m), m)
}

/// A cell and its material.
type Slot = ([i32; 3], u16);

impl Cells {
    /// Phi and H for `m` and `r`, or none where some group finds no offset.
    fn attempt(&self, m: usize, r: usize) -> Option<(Vec<[u32; 3]>, Vec<Slot>)> {
        let mut groups: Vec<Vec<Slot>> = vec![vec![]; r * r * r];
        let mut sorted: Vec<_> = self.cells.iter().map(|(&c, &m)| (c, m)).collect();
        sorted.sort_unstable();
        for (c, mat) in sorted {
            groups[index(wrap(c, r), r)].push((c, mat));
        }
        let mut order: Vec<usize> = (0..groups.len()).filter(|&g| !groups[g].is_empty()).collect();
        order.sort_by_key(|&g| (std::cmp::Reverse(groups[g].len()), g));
        let total = m * m * m;
        let mut phi = vec![[0u32; 3]; r * r * r];
        let mut slots = vec![([0; 3], 0u16); total];
        for g in order {
            let start = (g as u64).wrapping_mul(2_654_435_761) as usize % total;
            let found = (0..total).map(|k| (start + k) % total).find(|&o| {
                let o = [o % m, o / m % m, o / m / m];
                let mut at: Vec<usize> = groups[g].iter().map(|&(c, _)| landing(c, o, m)).collect();
                if at.iter().any(|&s| slots[s].1 != 0) {
                    return false;
                }
                at.sort_unstable();
                at.windows(2).all(|w| w[0] != w[1])
            })?;
            let o = [found % m, found / m % m, found / m / m];
            phi[g] = o.map(|v| v as u32);
            for &(c, mat) in &groups[g] {
                slots[landing(c, o, m)] = (c, mat);
            }
        }
        Some((phi, slots))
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
        let n = self.cells.len();
        let m = cube_root_up(n);
        let mut r = (1..).find(|k| 6 * k * k * k >= n && gcd(*k, m) == 1).unwrap_or(1);
        loop {
            if let Some((phi, slots)) = self.attempt(m, r) {
                (self.m, self.r, self.phi, self.slots) = (m, r, phi, slots);
                return;
            }
            r += 1;
            while gcd(r, m) != 1 {
                r += 1;
            }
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
        let o = self.phi[index(wrap(cell, self.r), self.r)].map(|v| v as usize);
        let s = &self.slots[landing(cell, o, self.m)];
        if s.1 != 0 && s.0 == cell { s.1 } else { 0 }
    }
}

/// The volume's functions in WGSL from the words [`Node::words`] gives. Bindings: min, size,
/// m and r; Phi (an entry: the three offsets, 10 bits each); H (a slot: x, y, z, material).
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.box: array<i32, 8>;
@group(0) @binding($bind.1) var<storage, read_write> $self.phi: array<u32>;
@group(0) @binding($bind.2) var<storage, read_write> $self.slots: array<u32>;
fn $self.wrap(v: vec3<i32>, n: i32) -> vec3<u32> {
    return vec3<u32>(((v % vec3<i32>(n)) + vec3<i32>(n)) % vec3<i32>(n));
}
fn $self.volume.bounds_min() -> vec3<i32> {
    return vec3<i32>($self.box[0], $self.box[1], $self.box[2]);
}
fn $self.volume.bounds_max() -> vec3<i32> {
    return $self.volume.bounds_min() + vec3<i32>($self.box[3], $self.box[4], $self.box[5]);
}
fn $self.volume.material(cell: vec3<i32>) -> u32 {
    let m = $self.box[6];
    let r = $self.box[7];
    if (m == 0) { return 0u; }
    let q = $self.wrap(cell, r);
    let packed = $self.phi[q.x + u32(r) * (q.y + u32(r) * q.z)];
    let o = vec3<u32>(packed & 1023u, (packed >> 10u) & 1023u, (packed >> 20u) & 1023u);
    let p = ($self.wrap(cell, m) + o) % vec3<u32>(u32(m));
    let at = 4u * (p.x + u32(m) * (p.y + u32(m) * p.z));
    let mat = $self.slots[at + 3u];
    if (mat != 0u
        && $self.slots[at] == u32(cell.x)
        && $self.slots[at + 1u] == u32(cell.y)
        && $self.slots[at + 2u] == u32(cell.z)) {
        return mat;
    }
    return 0u;
}
";

/// The tables and a count of the updates that changed it.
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
        head.extend([c.m as u32, c.r as u32]);
        let phi = c.phi.iter().map(|o| o[0] | o[1] << 10 | o[2] << 20).collect();
        let slots = c.slots.iter().flat_map(|&(c, m)| [c[0] as u32, c[1] as u32, c[2] as u32, m as u32]);
        vec![head, phi, slots.collect()]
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
            "The non-empty cells in a perfect spatial hash: a lookup reads one offset and one slot.",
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
    fn it_finds_fifteen_hundred_cells() {
        let mut m = Made::new(1);
        let cells = m.cells([0; 3], [20; 3], 1500, 8000, 5);
        assert!(cells.len() > 1000);
        let t = made(&cells);
        for &(c, mat) in &cells {
            assert_eq!(t.material(c), mat);
        }
        assert_eq!(t.material([20, 0, 0]), 0);
    }
}
