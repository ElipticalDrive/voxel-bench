//! A storage: an octree whose subtrees equal up to a mirror along x, y or z are stored once
//! (a symmetry-aware sparse voxel DAG, Villanueva et al. 2016). The
//! root is the smallest cube of 2^L cells a side from the bounds' lowest cell holding the bounds
//! (spans below 2^30 cells a side are held; a cell's place in it is its offset from that cell).
//! A node is eight words, its children in order of digit (z, y, x bits): of a node of level >= 2,
//! `((node + 1) << 3) | m` (0: an empty cube), m three mirror bits (bit a: flip axis a) taking
//! the child's stored contents to the actual ones; of level 1, the cell's material. Of the
//! eight mirrors of a content the least is stored, once however many cubes of its level have
//! it in some mirror. The root is stored as it is (no mirror). It offers `empty`.
//! It accepts only changes within 2^29 cells of the origin (`world_changes::NEAR_2_29`), so
//! its spans stay below 2^30; the pool stays below 2^29 nodes (a reference holds the node plus
//! one in 29 bits).
use std::{collections::HashMap, sync::Arc};

use crate::edges::{
    voxel_volume::{self, VoxelVolume},
    world_changes,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

/// A cell's offset and material.
type Held = ([i32; 3], u16);

#[derive(Clone, Default)]
pub struct Dag {
    /// Every non-empty cell (what the nodes are made from).
    cells: HashMap<[i32; 3], u16>,
    /// The bounds of the cells: lowest cell and cells a side (none: zero).
    min: [i32; 3],
    size: [i32; 3],
    /// The root's level (0: no cells, no nodes).
    levels: u32,
    /// Eight words per node.
    nodes: Vec<u32>,
    /// The root node.
    root: u32,
}

/// The digit of the offset `r` at `level` (of the node whose children it picks).
fn digit(r: [i32; 3], level: u32) -> usize {
    let d = |a: usize| ((r[a] >> (level - 1)) & 1) as usize;
    (d(2) * 2 + d(1)) * 2 + d(0)
}

impl Dag {
    /// The nodes made afresh from the cells.
    fn rebuild(&mut self) {
        let lo = self.cells.keys().copied().reduce(|a, b| [0, 1, 2].map(|i| a[i].min(b[i])));
        let hi = self.cells.keys().copied().reduce(|a, b| [0, 1, 2].map(|i| a[i].max(b[i])));
        let (Some(lo), Some(hi)) = (lo, hi) else {
            (self.min, self.size, self.levels, self.nodes, self.root) = ([0; 3], [0; 3], 0, vec![], 0);
            return;
        };
        self.min = lo;
        self.size = [0, 1, 2].map(|i| hi[i] - lo[i] + 1);
        let mut levels = 1;
        while (0..3).any(|a| self.size[a] as i64 > 1 << levels) {
            levels += 1;
        }
        self.levels = levels;
        let cells: Vec<Held> =
            self.cells.iter().map(|(c, &m)| ([0, 1, 2].map(|a| c[a] - lo[a]), m)).collect();
        self.nodes = vec![];
        let mut seen = HashMap::new();
        self.root = (self.build(&cells, levels, &mut seen, true) >> 3) - 1;
    }

    /// The reference (`((node + 1) << 3) | m`) for the cube of `level` holding `cells`
    /// (offsets): the node shared with every mirror-equal node of the same level, or 0 if it
    /// holds none. The root (`top`) is stored as it is, with m = 0.
    fn build(
        &mut self,
        cells: &[Held],
        level: u32,
        seen: &mut HashMap<(u32, [u32; 8]), u32>,
        top: bool,
    ) -> u32 {
        if cells.is_empty() {
            return 0;
        }
        let mut by_digit: Vec<Vec<Held>> = vec![vec![]; 8];
        for &c in cells {
            by_digit[digit(c.0, level)].push(c);
        }
        let mut words = [0u32; 8];
        for (d, group) in by_digit.iter().enumerate() {
            words[d] = if level == 1 {
                group.first().map_or(0, |c| c.1 as u32)
            } else {
                self.build(group, level - 1, seen, false)
            };
        }
        let (mut best, mut m) = (words, 0);
        if !top {
            for k in 1..8 {
                let w = mirrored(&words, k, level);
                if w < best {
                    (best, m) = (w, k);
                }
            }
        }
        let id = *seen.entry((level, best)).or_insert_with(|| {
            self.nodes.extend(best);
            (self.nodes.len() / 8) as u32
        });
        (id << 3) | m as u32
    }
}

/// The contents `words` of a node of `level` mirrored by `m`: the entry at digit d moves to
/// d ^ m, and (level >= 2) each moved reference's mirror bits are xored with m.
fn mirrored(words: &[u32; 8], m: usize, level: u32) -> [u32; 8] {
    let mut out = [0u32; 8];
    for d in 0..8 {
        let w = words[d];
        out[d ^ m] = if level >= 2 && w != 0 { w ^ m as u32 } else { w };
    }
    out
}

impl VoxelVolume for Dag {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        (self.min, [0, 1, 2].map(|a| self.min[a] + self.size[a]))
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        let r = [0, 1, 2].map(|a| cell[a].wrapping_sub(self.min[a]));
        if (0..3).any(|a| r[a] < 0 || r[a] >= self.size[a]) {
            return 0;
        }
        let (mut node, mut mirror) = (self.root as usize, 0);
        for level in (1..=self.levels).rev() {
            let e = self.nodes[8 * node + (digit(r, level) ^ mirror)];
            if level == 1 {
                return e as u16;
            }
            if e == 0 {
                return 0;
            }
            mirror ^= (e & 7) as usize;
            node = (e >> 3) as usize - 1;
        }
        0
    }
    /// Every child the box meets that is set is empty, going down into the set ones.
    fn empty(&self, lo: [i32; 3], hi: [i32; 3]) -> bool {
        if self.levels == 0 {
            return true;
        }
        let mut stack = vec![(self.min, self.root as usize, self.levels, 0usize)];
        while let Some((org, node, level, mirror)) = stack.pop() {
            let side = 1i64 << (level - 1);
            for d in 0..8 {
                let e = self.nodes[8 * node + (d ^ mirror)];
                if e == 0 {
                    continue;
                }
                let at = [0, 1, 2].map(|a| org[a] as i64 + side * ((d >> a) & 1) as i64);
                if (0..3).any(|a| at[a] >= hi[a] as i64 || at[a] + side <= lo[a] as i64) {
                    continue;
                }
                if level == 1 {
                    return false;
                }
                stack.push((
                    at.map(|v| v as i32),
                    (e >> 3) as usize - 1,
                    level - 1,
                    mirror ^ (e & 7) as usize,
                ));
            }
        }
        true
    }
}

/// The volume's functions in WGSL from the words [`Node::words`] gives. Bindings: min, size,
/// the root's level and the root node; the nodes.
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.box: array<i32, 8>;
@group(0) @binding($bind.1) var<storage, read_write> $self.nodes: array<u32>;
fn $self.digit(r: vec3<i32>, level: u32) -> u32 {
    let d = (vec3<u32>(r) >> vec3<u32>(level - 1u)) & vec3<u32>(1u);
    return (d.z * 2u + d.y) * 2u + d.x;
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
    var node = u32($self.box[7]);
    var mirror = 0u;
    for (var level = u32($self.box[6]); level >= 1u; level--) {
        let e = $self.nodes[8u * node + ($self.digit(r, level) ^ mirror)];
        if (level == 1u) { return e; }
        if (e == 0u) { return 0u; }
        mirror = mirror ^ (e & 7u);
        node = (e >> 3u) - 1u;
    }
    return 0u;
}
fn $self.volume.empty(lo: vec3<i32>, hi: vec3<i32>) -> bool {
    let levels = u32($self.box[6]);
    if (levels == 0u) { return true; }
    // Each entry: the child's lowest cell, and its node and level packed (node * 32 + level).
    var stack: array<vec4<i32>, 256>;
    // The mirror bits accumulated down to each entry.
    var mirrors: array<u32, 256>;
    var sp = 1u;
    mirrors[0] = 0u;
    stack[0] = vec4<i32>($self.volume.bounds_min(), i32((u32($self.box[7]) << 5u) | levels));
    while (sp > 0u) {
        sp = sp - 1u;
        let mir = mirrors[sp];
        let top = stack[sp];
        let node = u32(top.w) >> 5u;
        let level = u32(top.w) & 31u;
        let side = 1 << (level - 1u);
        for (var d = 0u; d < 8u; d++) {
            let e = $self.nodes[8u * node + (d ^ mir)];
            if (e == 0u) { continue; }
            let at = top.xyz + vec3<i32>(i32(d & 1u), i32((d >> 1u) & 1u), i32(d >> 2u)) * side;
            if (any(at >= hi) || any(at + vec3<i32>(side) <= lo)) { continue; }
            if (level == 1u) { return false; }
            if (sp >= 256u) { return false; }
            stack[sp] = vec4<i32>(at, i32((((e >> 3u) - 1u) << 5u) | (level - 1u)));
            mirrors[sp] = mir ^ (e & 7u);
            sp = sp + 1u;
        }
    }
    return true;
}
";
/// The nodes and a count of the updates that changed them.
pub struct Node(Arc<Dag>, u64);

/// Its volume, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn volume(node: &Node) -> Arc<Dag> {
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
        head.extend([s.levels, s.root]);
        vec![head, s.nodes.clone()]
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
            "An octree whose equal subtrees are stored once (a directed acyclic graph).",
            mr_core::node_maker(|_| Box::new(Node(Arc::default(), 0))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::world_changes::Change;

    /// Cells and the volume they make, as the reference holds them.
    fn dag_of(cells: &[([i32; 3], u16)]) -> Dag {
        let mut t = Dag::default();
        t.cells.extend(cells.iter().copied());
        t.rebuild();
        t
    }

    #[test]
    fn it_is_the_reference_over_made_cells_and_boxes() {
        for seed in 0..8 {
            let mut m = mr_testing::same_bits::Made::new(seed);
            let cells = m.cells([-4; 3], [5; 3], 1, 3, 7);
            let t = dag_of(&cells);
            let given = voxel_volume::Given { bounds: ([-4; 3], [5; 3]), cells };
            mr_testing::same_bits::same_bits(
                64,
                seed,
                |m, _| [0, 1, 2].map(|_| m.below(11) as i32 - 5),
                |c| t.material(*c),
                |c| given.material(*c),
            );
            mr_testing::same_bits::same_bits(
                64,
                seed,
                |m, _| {
                    let a = [0, 1, 2].map(|_| m.below(11) as i32 - 5);
                    let b = [0, 1, 2].map(|_| m.below(11) as i32 - 5);
                    ([0, 1, 2].map(|i| a[i].min(b[i])), [0, 1, 2].map(|i| a[i].max(b[i])))
                },
                |&(lo, hi)| t.empty(lo, hi) && !voxel_volume::empty_adapted(&given, lo, hi),
                |_| false,
            );
        }
    }

    #[test]
    fn no_cells_have_empty_bounds() {
        let t = dag_of(&[]);
        let (lo, hi) = t.bounds();
        assert!((0..3).any(|a| hi[a] <= lo[a]));
        assert_eq!(t.material([0; 3]), 0);
    }

    #[test]
    fn a_mirror_pair_in_x_is_one_node() {
        let t = dag_of(&[([0, 0, 0], 3), ([1, 0, 0], 3)]);
        assert_eq!(t.material([0, 0, 0]), 3);
        assert_eq!(t.material([1, 0, 0]), 3);
        assert_eq!(t.material([2, 0, 0]), 0);
        // Level 2 root: two children (digits 0 and 1 of level 2 are cells 0..2 and 2..4); a
        // pair of cells 0 and 1 is one level-1 node: a single node and the root.
        let t = dag_of(&[([0, 0, 0], 3), ([3, 0, 0], 3)]);
        assert_eq!(t.nodes.len() / 8, 2, "the two halves share one node");
        let refs: Vec<u32> = t.nodes[8 * t.root as usize..][..8].iter().copied().filter(|&w| w != 0).collect();
        assert_eq!(refs.len(), 2);
        assert_eq!(refs[0] >> 3, refs[1] >> 3);
        assert_eq!((refs[0] ^ refs[1]) & 7, 1);
    }

    /// At the bound of the region its input states: cells at both ends of it are held (the
    /// widest span it accepts), a cell one past either end lies outside it.
    #[test]
    fn it_holds_the_ends_of_its_region() {
        let region = component().inputs[0].within[0].region;
        let (lo, hi) = (-(1 << 29), (1 << 29) - 1);
        let ends = [[lo; 3], [hi; 3], [lo, hi, lo], [hi, lo, 0]];
        let changes = |cells: &[[i32; 3]]| -> mr_core::Value {
            let changes: Vec<_> = cells.iter().map(|&cell| Change { cell, material: 1 }).collect();
            Box::new(Arc::new(changes) as world_changes::Value)
        };
        assert!(region.contains(&changes(&ends)));
        assert!(!region.contains(&changes(&[[hi + 1, 0, 0]])));
        assert!(!region.contains(&changes(&[[0, lo - 1, 0]])));
        let mut t = Dag::default();
        t.cells.extend(ends.iter().enumerate().map(|(i, &c)| (c, i as u16 + 1)));
        t.rebuild();
        for (i, &c) in ends.iter().enumerate() {
            assert_eq!(t.material(c), i as u16 + 1, "end {i}");
        }
        assert_eq!(t.material([lo + 1, lo, lo]), 0);
        assert_eq!(t.bounds(), ([lo; 3], [hi + 1; 3]));
        for (i, &c) in ends.iter().enumerate() {
            assert!(!t.empty(c, c.map(|v| v + 1)), "end {i} said empty");
        }
        assert!(t.empty([lo + 1; 3], [hi; 3]), "the inside between the ends said not empty");
    }
}
