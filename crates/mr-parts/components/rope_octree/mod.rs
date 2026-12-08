//! A storage: a pointer octree with ropes (neighbour links; Havran et al. 1998, Gobbetti,
//! Marton, Iglesias Guitian 2008) built from the world's changes. The root is the smallest
//! cube of 2^L cells a side from the bounds' lowest cell holding the bounds (spans below 2^30
//! cells a side are held; a cell's place in it is its offset from that cell); a node of level
//! k >= 2 names, per octant, the node of level k - 1 or none, and a node of level 1 (a leaf)
//! holds the materials of its 2x2x2 cells. Every node has six rope words (only a leaf's are
//! set), per face (-x, +x, -y, +y, -z, +z): the leaf across the face (its node plus one), 0 if
//! the cube beside it leaves the root, or `EMPTY` if the cube beside it lies in an octant
//! that holds nothing. The cursor holds the last leaf and its lowest offset: a lookup in that
//! leaf reads it, a lookup in the cube beside it across a face follows that rope, any other
//! descends from the root. It offers `empty` (descending only where the box meets non-empty
//! octants) and the cursor.
//! It accepts only changes within 2^29 cells of the origin (`geometry::NEAR_2_29`), so
//! its spans stay below 2^30.
//!
//! It is kept by the changes alone: the nodes as [`PointerTree`] keeps them, the ropes
//! re-linked only at and beside the leaves a batch made, freed or moved (a rope left 0 where
//! the cube beside now lies in the root answers as `EMPTY` would: by descending).
use std::sync::Arc;

use crate::edges::{
    voxel_volume::{
        self, VoxelVolume,
        kept::{self, Kept, Layout, Update},
        pointer_tree::{PointerTree, octant, within},
    },
    the_world::geometry,
};
use mr_core::{Component, Cursor, CursorValue};

/// The nodes, kept by the changes ([`PointerTree`]), and their ropes.
#[derive(Clone, Default)]
pub struct Octree {
    tree: PointerTree,
    /// Six words per node (as above, in the order of the nodes).
    ropes: Vec<u32>,
}

impl std::ops::Deref for Octree {
    type Target = PointerTree;
    fn deref(&self) -> &PointerTree {
        &self.tree
    }
}

impl std::ops::DerefMut for Octree {
    fn deref_mut(&mut self) -> &mut PointerTree {
        &mut self.tree
    }
}

/// A rope word: the cube beside the leaf holds nothing.
const EMPTY: u32 = u32::MAX;

/// Where the last lookup went: the leaf (`a`, 1 + its index; 0: none) with its lowest offset.
/// All zero words: the start.
#[derive(Clone, Copy)]
struct At {
    a_org: [i32; 3],
    a: u32,
}

impl CursorValue for At {
    const WORDS: usize = 4;
    fn load(w: &[u32]) -> At {
        At { a_org: [w[0] as i32, w[1] as i32, w[2] as i32], a: w[3] }
    }
    fn store(self, w: &mut [u32]) {
        w[..3].copy_from_slice(&self.a_org.map(|v| v as u32));
        w[3] = self.a;
    }
}

impl Octree {
    /// The ropes of the leaves at and beside the cubes from `leaves` (their lowest cells),
    /// where nodes were made, freed or moved: at most 42 words a cube.
    fn relink(&mut self, leaves: &[[i32; 3]]) {
        self.ropes.resize(self.nodes.len() / 8 * 6, 0);
        for w in leaves {
            let r = [0, 1, 2].map(|a| w[a] - self.org[a]);
            for f in 0..7 {
                let mut c = r;
                if f < 6 {
                    c[f / 2] += if f % 2 == 1 { 2 } else { -2 };
                }
                let leaf = self.locate(c);
                if leaf == 0 || leaf == EMPTY {
                    continue;
                }
                let leaf = leaf as usize - 1;
                for g in 0..6 {
                    let mut nb = c;
                    nb[g / 2] += if g % 2 == 1 { 2 } else { -2 };
                    let to = self.locate(nb);
                    if self.ropes[leaf * 6 + g] != to {
                        (self.ropes[leaf * 6 + g], self.tree.touched) = (to, self.tree.touched + 1);
                    }
                }
            }
        }
    }

    /// The rope of a cube of two cells beside a leaf at offset `nb`: the leaf holding it, 0 if
    /// it leaves the root, `EMPTY` if an octant on the way holds nothing.
    fn locate(&self, nb: [i32; 3]) -> u32 {
        if !within(nb, [0; 3], 1 << self.levels) {
            return 0;
        }
        let mut node = 0;
        for level in (1..=self.levels).rev() {
            if level == 1 {
                return node as u32 + 1;
            }
            let e = self.nodes[node * 8 + octant(nb, level - 1)];
            if e == 0 {
                return EMPTY;
            }
            node = e as usize - 1;
        }
        0
    }

    /// The ropes of every leaf.
    fn make_ropes(&mut self) {
        self.ropes = vec![0; self.nodes.len() / 8 * 6];
        if self.levels == 0 {
            return;
        }
        let mut stack = vec![([0i32; 3], 0usize, self.levels)];
        while let Some((org, node, level)) = stack.pop() {
            if level == 1 {
                for f in 0..6 {
                    let mut nb = org;
                    nb[f / 2] += if f % 2 == 1 { 2 } else { -2 };
                    self.ropes[node * 6 + f] = self.locate(nb);
                }
                continue;
            }
            let half = 1 << (level - 1);
            for i in 0..8 {
                let e = self.nodes[node * 8 + i];
                if e != 0 {
                    let at = [0, 1, 2].map(|a| org[a] + if i >> a & 1 == 1 { half } else { 0 });
                    stack.push((at, e as usize - 1, level - 1));
                }
            }
        }
    }

    /// The material at offset `cell`, going down from the root and leaving in `at` the leaf.
    fn descend(&self, cell: [i32; 3], at: &mut At) -> u16 {
        let mut node = 0;
        for level in (1..=self.levels).rev() {
            let e = self.nodes[node * 8 + octant(cell, level - 1)];
            if level == 1 {
                *at = At { a_org: cell.map(|v| v & !1), a: node as u32 + 1 };
                return e as u16;
            }
            if e == 0 {
                return 0;
            }
            node = e as usize - 1;
        }
        0
    }

    fn find(&self, cell: [i32; 3], at: &mut At) -> u16 {
        let cell = [0, 1, 2].map(|a| cell[a].wrapping_sub(self.org[a]));
        if self.levels == 0 || !within(cell, [0; 3], 1 << self.levels) {
            return 0;
        }
        if at.a != 0 {
            let leaf = at.a as usize - 1;
            if within(cell, at.a_org, 2) {
                return self.nodes[leaf * 8 + octant(cell, 0)] as u16;
            }
            for f in 0..6 {
                let mut nb = at.a_org;
                nb[f / 2] += if f % 2 == 1 { 2 } else { -2 };
                if !within(cell, nb, 2) {
                    continue;
                }
                match self.ropes[leaf * 6 + f] {
                    EMPTY => return 0,
                    0 => break,
                    to => {
                        *at = At { a_org: nb, a: to };
                        return self.nodes[(to as usize - 1) * 8 + octant(cell, 0)] as u16;
                    }
                }
            }
        }
        self.descend(cell, at)
    }
}

impl VoxelVolume for Octree {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        (self.min, [0, 1, 2].map(|a| self.min[a] + self.size[a]))
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        self.find(cell, &mut At { a_org: [0; 3], a: 0 })
    }
    fn empty(&self, lo: [i32; 3], hi: [i32; 3]) -> bool {
        voxel_volume::octants::empty(&self.nodes, self.org, self.levels, lo, hi)
    }
    fn material_at(&self, cell: [i32; 3], at: &mut Cursor) -> u16 {
        let mut c: At = at.get();
        let m = self.find(cell, &mut c);
        at.put(c);
        m
    }
    fn empty_at(&self, lo: [i32; 3], hi: [i32; 3], _at: &mut Cursor) -> bool {
        self.empty(lo, hi)
    }
}

/// The volume's functions in WGSL from the words [`Node::words`] gives. Bindings: min, size,
/// the root's lowest cell and level (and two spare words); the nodes; the ropes.
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.box: array<i32, 12>;
@group(0) @binding($bind.1) var<storage, read_write> $self.nodes: array<u32>;
@group(0) @binding($bind.2) var<storage, read_write> $self.ropes: array<u32>;
struct $self.volume.cursor { a_org: vec3<i32>, a: u32 }
fn $self.octant(cell: vec3<i32>, bit: u32) -> u32 {
    let o = (vec3<u32>(cell) >> vec3<u32>(bit)) & vec3<u32>(1u);
    return o.x | (o.y << 1u) | (o.z << 2u);
}
fn $self.within(cell: vec3<i32>, org: vec3<i32>, side: i32) -> bool {
    let r = cell - org;
    return all(r >= vec3<i32>(0)) && all(r < vec3<i32>(side));
}
fn $self.descend(cell: vec3<i32>, at: ptr<function, $self.volume.cursor>) -> u32 {
    var node = 0u;
    for (var level = u32($self.box[9]); level >= 1u; level--) {
        let e = $self.nodes[node * 8u + $self.octant(cell, level - 1u)];
        if (level == 1u) {
            (*at).a = node + 1u;
            (*at).a_org = cell & vec3<i32>(-2);
            return e;
        }
        if (e == 0u) { return 0u; }
        node = e - 1u;
    }
    return 0u;
}
fn $self.find(world: vec3<i32>, at: ptr<function, $self.volume.cursor>) -> u32 {
    let levels = u32($self.box[9]);
    let cell = world - vec3<i32>($self.box[6], $self.box[7], $self.box[8]);
    if (levels == 0u || !$self.within(cell, vec3<i32>(0), 1 << levels)) { return 0u; }
    if ((*at).a != 0u) {
        let leaf = (*at).a - 1u;
        if ($self.within(cell, (*at).a_org, 2)) {
            return $self.nodes[leaf * 8u + $self.octant(cell, 0u)];
        }
        for (var f = 0u; f < 6u; f++) {
            var nb = (*at).a_org;
            let step = i32(f & 1u) * 4 - 2;
            if (f < 2u) { nb.x = nb.x + step; } else if (f < 4u) { nb.y = nb.y + step; } else { nb.z = nb.z + step; }
            if (!$self.within(cell, nb, 2)) { continue; }
            let to = $self.ropes[leaf * 6u + f];
            if (to == 0xffffffffu) { return 0u; }
            if (to == 0u) { break; }
            (*at).a = to;
            (*at).a_org = nb;
            return $self.nodes[(to - 1u) * 8u + $self.octant(cell, 0u)];
        }
    }
    return $self.descend(cell, at);
}
fn $self.volume.bounds_min() -> vec3<i32> {
    return vec3<i32>($self.box[0], $self.box[1], $self.box[2]);
}
fn $self.volume.bounds_max() -> vec3<i32> {
    return $self.volume.bounds_min() + vec3<i32>($self.box[3], $self.box[4], $self.box[5]);
}
fn $self.volume.material(cell: vec3<i32>) -> u32 {
    var at = $self.volume.cursor(vec3<i32>(0), 0u);
    return $self.find(cell, &at);
}
fn $self.volume.empty(lo: vec3<i32>, hi: vec3<i32>) -> bool {
    let levels = u32($self.box[9]);
    if (levels == 0u) { return true; }
    // Each entry: the octant's lowest cell, and its node and level packed (node * 32 + level).
    var stack: array<vec4<i32>, 64>;
    var sp = 1u;
    stack[0] = vec4<i32>($self.box[6], $self.box[7], $self.box[8], i32(levels));
    while (sp > 0u) {
        sp = sp - 1u;
        let top = stack[sp];
        let node = u32(top.w) >> 5u;
        let level = u32(top.w) & 31u;
        let half = 1 << (level - 1u);
        for (var i = 0u; i < 8u; i++) {
            let at = top.xyz + vec3<i32>(vec3<u32>(i & 1u, (i >> 1u) & 1u, (i >> 2u) & 1u)) * half;
            if (any(at >= hi) || any(at + vec3<i32>(half) <= lo)) { continue; }
            let e = $self.nodes[node * 8u + i];
            if (e == 0u) { continue; }
            if (level == 1u) { return false; }
            if (sp >= 64u) { return false; }
            stack[sp] = vec4<i32>(at, i32(((e - 1u) << 5u) | (level - 1u)));
            sp = sp + 1u;
        }
    }
    return true;
}
fn $self.volume.material_at(cell: vec3<i32>, at: ptr<function, $self.volume.cursor>) -> u32 {
    return $self.find(cell, at);
}
fn $self.volume.empty_at(lo: vec3<i32>, hi: vec3<i32>, at: ptr<function, $self.volume.cursor>) -> bool {
    return $self.volume.empty(lo, hi);
}
";

impl Layout for Octree {
    type By = geometry::Value;
    fn apply(&mut self, cell: [i32; 3], material: u16) {
        self.change(cell, material);
    }
    /// The ropes made afresh with the nodes, else re-linked beside the leaves made, freed or
    /// moved.
    fn settle(&mut self, _: &Self::By) {
        match self.settled() {
            Some(leaves) => self.relink(&leaves),
            None => self.make_ropes(),
        }
    }
    fn words(&self) -> Vec<Vec<u32>> {
        vec![self.header(), self.nodes.clone(), self.ropes.clone()]
    }
}

/// The nodes and a count of the updates that changed them.
pub type Node = Kept<Octree>;

/// Its volume, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn volume(node: &Node) -> Arc<Octree> {
    node.volume()
}

pub fn component() -> Component {
    // It accepts only worlds spanning less than it holds.
    kept::component::<Octree>(
        "A pointer octree with ropes (neighbour links of its leaves); lookups resume from the last leaf.",
        crate::edges::the_world::port("changes").reads("geometry").asynchronous().within(geometry::NEAR_2_29, &[]),
        voxel_volume::port("volume").offers("empty").offers("cursor"),
        Update::Once,
        vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{volume}"))],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn octree_of(cells: &[([i32; 3], u16)]) -> Octree {
        let mut t = Octree::default();
        t.cells.extend(cells.iter().copied());
        t.tree.rebuild();
        t.make_ropes();
        t
    }

    #[test]
    fn it_is_the_reference_over_made_cells_and_boxes() {
        use crate::same_bits::{same_bits, Made};
        for seed in 0..8 {
            let mut m = Made::new(seed);
            let cells = m.cells([-4; 3], [5; 3], 1, 3, 7);
            let t = octree_of(&cells);
            let given = voxel_volume::Given { bounds: ([-4; 3], [5; 3]), cells };
            let asked = |m: &mut Made, _| [0, 1, 2].map(|_| m.below(11) as i32 - 5);
            same_bits(64, seed, asked, |c| t.material(*c), |c| given.material(*c));
            same_bits(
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
            // One cursor along the asked cells in order, then in a shuffled order.
            let mut m2 = Made::new(seed + 100);
            let mut walk: Vec<[i32; 3]> = (0..400).map(|k| asked(&mut m2, k)).collect();
            let mut grid: Vec<[i32; 3]> = vec![];
            for z in -5..6 {
                for y in -5..6 {
                    for x in -5..6 {
                        grid.push([x, y, z]);
                    }
                }
            }
            for _ in 0..2 {
                let mut cursor = Cursor::default();
                for &c in grid.iter().chain(&walk) {
                    assert_eq!(t.material_at(c, &mut cursor), given.material(c), "cell {c:?}");
                }
                for i in (1..walk.len()).rev() {
                    walk.swap(i, m2.below(i as u32 + 1) as usize);
                }
            }
        }
    }

    #[test]
    fn no_cells_have_empty_bounds() {
        let t = octree_of(&[]);
        let (lo, hi) = t.bounds();
        assert!((0..3).any(|a| hi[a] <= lo[a]));
        assert_eq!(t.material([0; 3]), 0);
        assert_eq!(t.material_at([0; 3], &mut Cursor::default()), 0);
    }

    /// At the bound of the region its input states: cells at both ends of it are held (the
    /// widest span it accepts), a cell one past either end lies outside it.
    #[test]
    fn it_holds_the_ends_of_its_region() {
        let ends = voxel_volume::agree::holds_the_ends_of_its_region;
        ends(&component(), geometry::of_cells, octree_of);
    }

    /// The nodes and ropes kept by the changes answer as made afresh ([`PointerTree`]'s
    /// `kept_as_made_afresh`); a change writes at most nine words per level it goes through,
    /// sixteen per level the root grows and 84 of ropes (two leaves' cubes re-linked).
    #[test]
    fn kept_by_the_changes_as_made_afresh() {
        crate::edges::voxel_volume::pointer_tree::kept_as_made_afresh(31, 84, |cells| {
            let mut t = Octree::default();
            t.cells.extend(cells.iter().map(|(&c, &m)| (c, m)));
            t.tree.rebuild();
            t.make_ropes();
            t
        });
    }
}
