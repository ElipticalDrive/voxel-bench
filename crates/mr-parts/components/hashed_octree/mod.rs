//! A storage: a hashed octree (Warren and Salmon, "A parallel hashed oct-tree N-body
//! algorithm", 1993): the octree's nodes kept in one hash table keyed by (level, position)
//! instead of linked by pointers. A cell's material is one table lookup at level 0; `empty`
//! descends by computing child keys. A node of level >= 1 holds an eight-bit mask of its
//! non-empty children. It offers `empty`, holds full cells, and accepts only changes within
//! 2^29 cells of the origin (`world_changes::NEAR_2_29`), so its spans stay below 2^30.
use std::{collections::HashMap, sync::Arc};

use crate::edges::{
    voxel_volume::{self, VoxelVolume},
    world_changes,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

/// The hash of the key (level, offset x, y, z).
fn hash(l: u32, p: [u32; 3]) -> u32 {
    let mut h = l.wrapping_mul(0x9E37_79B1)
        ^ p[0].wrapping_mul(0x85EB_CA77)
        ^ p[1].wrapping_mul(0xC2B2_AE3D)
        ^ p[2].wrapping_mul(0x27D4_EB2F);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^ (h >> 12)
}

/// The digit of the offset `r` at `level` (of the node whose children it picks).
fn digit(r: [i32; 3], level: u32) -> usize {
    let d = |a: usize| ((r[a] >> (level - 1)) & 1) as usize;
    (d(2) * 2 + d(1)) * 2 + d(0)
}

#[derive(Clone, Default)]
pub struct Octree {
    /// Every non-empty cell (what the table is made from).
    cells: HashMap<[i32; 3], u16>,
    /// The bounds of the cells: lowest cell and cells a side (none: zero).
    min: [i32; 3],
    size: [i32; 3],
    /// The root's level.
    levels: u32,
    /// Slots (a power of two) minus one.
    mask: u32,
    /// Five words per slot: level + 1 (0 free), offset x, y, z, entry.
    table: Vec<u32>,
}

impl Octree {
    /// The table made afresh from the cells.
    fn rebuild(&mut self) {
        let lo = self.cells.keys().copied().reduce(|a, b| [0, 1, 2].map(|i| a[i].min(b[i])));
        let hi = self.cells.keys().copied().reduce(|a, b| [0, 1, 2].map(|i| a[i].max(b[i])));
        let (Some(lo), Some(hi)) = (lo, hi) else {
            (self.min, self.size, self.levels, self.mask, self.table) = ([0; 3], [0; 3], 0, 0, vec![]);
            return;
        };
        self.min = lo;
        self.size = [0, 1, 2].map(|i| hi[i] - lo[i] + 1);
        let mut levels = 0;
        while (0..3).any(|a| self.size[a] as i64 > 1 << levels) {
            levels += 1;
        }
        self.levels = levels;
        let mut entries: HashMap<(u32, [i32; 3]), u32> = HashMap::new();
        for (c, &m) in &self.cells {
            let r = [0, 1, 2].map(|a| c[a] - lo[a]);
            entries.insert((0, r), m as u32);
            for l in 1..=levels {
                *entries.entry((l, r.map(|v| v >> l))).or_insert(0) |= 1 << digit(r, l);
            }
        }
        let cap = (2 * entries.len()).next_power_of_two();
        self.mask = cap as u32 - 1;
        self.table = vec![0; 5 * cap];
        for (&(l, p), &e) in &entries {
            let mut slot = (hash(l, p.map(|v| v as u32)) & self.mask) as usize;
            while self.table[5 * slot] != 0 {
                slot = (slot + 1) & self.mask as usize;
            }
            self.table[5 * slot..5 * slot + 5]
                .copy_from_slice(&[l + 1, p[0] as u32, p[1] as u32, p[2] as u32, e]);
        }
    }

    /// The entry of the key (level, offset), 0 where there is none.
    fn find(&self, l: u32, p: [i32; 3]) -> u32 {
        if self.table.is_empty() {
            return 0;
        }
        let q = p.map(|v| v as u32);
        let mut slot = (hash(l, q) & self.mask) as usize;
        loop {
            let s = &self.table[5 * slot..5 * slot + 5];
            if s[0] == 0 {
                return 0;
            }
            if s[0] == l + 1 && s[1..4] == q {
                return s[4];
            }
            slot = (slot + 1) & self.mask as usize;
        }
    }
}

impl VoxelVolume for Octree {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        (self.min, [0, 1, 2].map(|a| self.min[a] + self.size[a]))
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        let r = [0, 1, 2].map(|a| cell[a].wrapping_sub(self.min[a]));
        if (0..3).any(|a| r[a] < 0 || r[a] >= self.size[a]) {
            return 0;
        }
        self.find(0, r) as u16
    }
    /// Every child the box meets that is set is empty, going down into the set ones.
    fn empty(&self, lo: [i32; 3], hi: [i32; 3]) -> bool {
        if self.cells.is_empty() {
            return true;
        }
        if self.levels == 0 {
            return !(0..3).all(|a| lo[a] <= self.min[a] && self.min[a] < hi[a]);
        }
        let mut stack = vec![(self.levels, [0i32; 3])];
        while let Some((l, p)) = stack.pop() {
            let m = self.find(l, p);
            let side = 1i64 << (l - 1);
            for d in 0..8 {
                if m >> d & 1 == 0 {
                    continue;
                }
                let c = [0, 1, 2].map(|a| 2 * p[a] + ((d >> a) & 1) as i32);
                let at = [0, 1, 2].map(|a| self.min[a] as i64 + c[a] as i64 * side);
                if (0..3).any(|a| at[a] >= hi[a] as i64 || at[a] + side <= lo[a] as i64) {
                    continue;
                }
                if l == 1 {
                    return false;
                }
                stack.push((l - 1, c));
            }
        }
        true
    }
}

/// The volume's functions in WGSL from the words [`Node::words`] gives. Bindings: min, size,
/// the root's level and the slot mask; the table, five words a slot.
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.box: array<i32, 8>;
@group(0) @binding($bind.1) var<storage, read_write> $self.table: array<u32>;
fn $self.hash(l: u32, p: vec3<u32>) -> u32 {
    var h = (l * 0x9E3779B1u) ^ (p.x * 0x85EBCA77u) ^ (p.y * 0xC2B2AE3Du) ^ (p.z * 0x27D4EB2Fu);
    h = h ^ (h >> 15u);
    h = h * 0x2C1B3C6Du;
    return h ^ (h >> 12u);
}
fn $self.find(l: u32, p: vec3<i32>) -> u32 {
    let mask = u32($self.box[7]);
    let q = vec3<u32>(p);
    var slot = $self.hash(l, q) & mask;
    for (var i = 0u; i <= mask; i++) {
        let at = 5u * slot;
        let tag = $self.table[at];
        if (tag == 0u) { return 0u; }
        if (tag == l + 1u && $self.table[at + 1u] == q.x && $self.table[at + 2u] == q.y
            && $self.table[at + 3u] == q.z) {
            return $self.table[at + 4u];
        }
        slot = (slot + 1u) & mask;
    }
    return 0u;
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
    return $self.find(0u, r);
}
fn $self.volume.empty(lo: vec3<i32>, hi: vec3<i32>) -> bool {
    let first = $self.volume.bounds_min();
    let n = vec3<i32>($self.box[3], $self.box[4], $self.box[5]);
    if (any(n <= vec3<i32>(0))) { return true; }
    let levels = u32($self.box[6]);
    if (levels == 0u) { return !(all(lo <= first) && all(first < hi)); }
    // Each entry: a node's offset and its level.
    var stack: array<vec4<i32>, 256>;
    var sp = 1u;
    stack[0] = vec4<i32>(0, 0, 0, i32(levels));
    while (sp > 0u) {
        sp = sp - 1u;
        let top = stack[sp];
        let l = u32(top.w);
        let m = $self.find(l, top.xyz);
        let side = 1 << (l - 1u);
        for (var d = 0u; d < 8u; d++) {
            if (((m >> d) & 1u) == 0u) { continue; }
            let c = top.xyz * 2 + vec3<i32>(i32(d & 1u), i32((d >> 1u) & 1u), i32(d >> 2u));
            let at = first + c * side;
            if (any(at >= hi) || any(at + vec3<i32>(side) <= lo)) { continue; }
            if (l == 1u) { return false; }
            if (sp >= 256u) { return false; }
            stack[sp] = vec4<i32>(c, i32(l - 1u));
            sp = sp + 1u;
        }
    }
    return true;
}
";

/// The tree and a count of the updates that changed it.
pub struct Node(Arc<Octree>, u64);

/// Its volume, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn volume(node: &Node) -> Arc<Octree> {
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
        let mut head: Vec<u32> = [s.min, s.size].concat().into_iter().map(|v| v as u32).collect();
        head.extend([s.levels, s.mask]);
        vec![head, s.table.clone()]
    }
}

pub fn component() -> Component {
    Component {
        // It accepts only worlds spanning less than it holds.
        inputs: vec![
            world_changes::port("changes").asynchronous().within(world_changes::NEAR_2_29, &[]),
        ],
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
            "A hashed octree: the nodes in one hash table keyed by (level, position).",
            mr_core::node_maker(|_| Box::new(Node(Arc::default(), 0))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mr_testing::same_bits::{Made, same_bits};

    fn made(cells: &[([i32; 3], u16)]) -> Octree {
        let mut t = Octree::default();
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
        let (lo, hi) = (-(1 << 29), (1 << 29) - 1);
        let ends = [[lo; 3], [hi; 3], [lo, hi, 0]];
        let t = made(&ends.iter().enumerate().map(|(i, &c)| (c, i as u16 + 1)).collect::<Vec<_>>());
        for (i, &c) in ends.iter().enumerate() {
            assert_eq!(t.material(c), i as u16 + 1);
        }
        assert_eq!(t.bounds(), ([lo; 3], [hi + 1; 3]));
    }

    #[test]
    fn the_hand_cases_hold() {
        let t = made(&[([0; 3], 3)]);
        assert_eq!((t.levels, t.table.len() / 5, t.material([0; 3])), (0, 2, 3));
        assert_eq!(hash(0, [0; 3]), 0);
        assert_eq!(hash(1, [0; 3]), 3356328931);
        let t = made(&[([0; 3], 1), ([1, 0, 0], 2)]);
        assert_eq!(t.levels, 1);
        assert_eq!(t.find(1, [0; 3]), 3);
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
