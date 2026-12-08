//! A storage: a pointer octree built from the world's changes. The root is the smallest cube of
//! 2^L cells a side from the bounds' lowest cell holding the bounds (spans below 2^30 cells a
//! side are held; a cell's place in it is its offset from that cell); a node of level k >= 2 names, per octant, the
//! node of level k - 1 or none, and a node of level 1 holds the materials of its 2x2x2 cells.
//! A lookup descends from the root; with its type's cursor it remembers the last node of level
//! 1 and of level 3 it went through, and resumes from the lowest of them holding the next cell.
//! It offers `empty` (descending only where the box meets non-empty octants) and the cursor.
//! It accepts only changes within 2^29 cells of the origin (`geometry::NEAR_2_29`), so
//! its spans stay below 2^30.
//!
//! It is kept by the changes alone ([`PointerTree`]).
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

/// The nodes, kept by the changes ([`PointerTree`]).
#[derive(Clone, Default)]
pub struct Octree(PointerTree);

impl std::ops::Deref for Octree {
    type Target = PointerTree;
    fn deref(&self) -> &PointerTree {
        &self.0
    }
}

impl std::ops::DerefMut for Octree {
    fn deref_mut(&mut self) -> &mut PointerTree {
        &mut self.0
    }
}

/// Where the last lookups went: the node of level 1 (`a`, 1 + its index; 0: none) with its
/// lowest offset, and the node of level 3 (`b`) with its. All zero words: the start.
#[derive(Clone, Copy)]
struct At {
    a_org: [i32; 3],
    a: u32,
    b_org: [i32; 3],
    b: u32,
}

impl CursorValue for At {
    const WORDS: usize = 8;
    fn load(w: &[u32]) -> At {
        At {
            a_org: [w[0] as i32, w[1] as i32, w[2] as i32],
            a: w[3],
            b_org: [w[4] as i32, w[5] as i32, w[6] as i32],
            b: w[7],
        }
    }
    fn store(self, w: &mut [u32]) {
        w[..3].copy_from_slice(&self.a_org.map(|v| v as u32));
        w[3] = self.a;
        w[4..7].copy_from_slice(&self.b_org.map(|v| v as u32));
        w[7] = self.b;
    }
}

impl Octree {
    /// The material at offset `cell`, going down from the node `node` of level `level` (the
    /// root: `(0, self.levels)`) and leaving in `at` the nodes of level 3 and 1 it went through.
    fn descend(&self, cell: [i32; 3], mut node: usize, mut level: u32, at: &mut At) -> u16 {
        loop {
            if level == 3 {
                (at.b, at.b_org) = (node as u32 + 1, cell.map(|v| v & !7));
            }
            let e = self.nodes[node * 8 + octant(cell, level - 1)];
            if level == 1 {
                (at.a, at.a_org) = (node as u32 + 1, cell.map(|v| v & !1));
                return e as u16;
            }
            if e == 0 {
                return 0;
            }
            (node, level) = (e as usize - 1, level - 1);
        }
    }

    fn find(&self, cell: [i32; 3], at: &mut At) -> u16 {
        let cell = [0, 1, 2].map(|a| cell[a].wrapping_sub(self.org[a]));
        if self.levels == 0 || !within(cell, [0; 3], 1 << self.levels) {
            return 0;
        }
        if at.a != 0 && within(cell, at.a_org, 2) {
            return self.nodes[(at.a as usize - 1) * 8 + octant(cell, 0)] as u16;
        }
        if at.b != 0 && within(cell, at.b_org, 8) {
            return self.descend(cell, at.b as usize - 1, 3, at);
        }
        self.descend(cell, 0, self.levels, at)
    }
}

impl VoxelVolume for Octree {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        (self.min, [0, 1, 2].map(|a| self.min[a] + self.size[a]))
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        self.find(cell, &mut At { a_org: [0; 3], a: 0, b_org: [0; 3], b: 0 })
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
/// the root's lowest cell and level (and two spare words); the nodes.
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.box: array<i32, 12>;
@group(0) @binding($bind.1) var<storage, read_write> $self.nodes: array<u32>;
struct $self.volume.cursor { a_org: vec3<i32>, a: u32, b_org: vec3<i32>, b: u32 }
fn $self.octant(cell: vec3<i32>, bit: u32) -> u32 {
    let o = (vec3<u32>(cell) >> vec3<u32>(bit)) & vec3<u32>(1u);
    return o.x | (o.y << 1u) | (o.z << 2u);
}
fn $self.within(cell: vec3<i32>, org: vec3<i32>, side: i32) -> bool {
    let r = cell - org;
    return all(r >= vec3<i32>(0)) && all(r < vec3<i32>(side));
}
fn $self.descend(cell: vec3<i32>, start: u32, first: u32, at: ptr<function, $self.volume.cursor>) -> u32 {
    var node = start;
    var level = first;
    loop {
        if (level == 3u) {
            (*at).b = node + 1u;
            (*at).b_org = cell & vec3<i32>(-8);
        }
        let e = $self.nodes[node * 8u + $self.octant(cell, level - 1u)];
        if (level == 1u) {
            (*at).a = node + 1u;
            (*at).a_org = cell & vec3<i32>(-2);
            return e;
        }
        if (e == 0u) { return 0u; }
        node = e - 1u;
        level = level - 1u;
    }
    return 0u;
}
fn $self.find(world: vec3<i32>, at: ptr<function, $self.volume.cursor>) -> u32 {
    let levels = u32($self.box[9]);
    let cell = world - vec3<i32>($self.box[6], $self.box[7], $self.box[8]);
    if (levels == 0u || !$self.within(cell, vec3<i32>(0), 1 << levels)) { return 0u; }
    if ((*at).a != 0u && $self.within(cell, (*at).a_org, 2)) {
        return $self.nodes[((*at).a - 1u) * 8u + $self.octant(cell, 0u)];
    }
    if ((*at).b != 0u && $self.within(cell, (*at).b_org, 8)) {
        return $self.descend(cell, (*at).b - 1u, 3u, at);
    }
    return $self.descend(cell, 0u, levels, at);
}
fn $self.volume.bounds_min() -> vec3<i32> {
    return vec3<i32>($self.box[0], $self.box[1], $self.box[2]);
}
fn $self.volume.bounds_max() -> vec3<i32> {
    return $self.volume.bounds_min() + vec3<i32>($self.box[3], $self.box[4], $self.box[5]);
}
fn $self.volume.material(cell: vec3<i32>) -> u32 {
    var at = $self.volume.cursor(vec3<i32>(0), 0u, vec3<i32>(0), 0u);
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
    fn settle(&mut self, _: &Self::By) {
        self.settled();
    }
    fn words(&self) -> Vec<Vec<u32>> {
        vec![self.header(), self.nodes.clone()]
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
        "A pointer octree of the non-empty cells; lookups resume from a cursor.",
        crate::edges::the_world::port("changes").reads("geometry").asynchronous().within(geometry::NEAR_2_29, &[]),
        voxel_volume::port("volume").offers("empty").offers("cursor"),
        Update::Once,
        vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{volume}"))],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// At the bound of the region its input states: cells at both ends of it are held (the
    /// widest span it accepts), a cell one past either end lies outside it.
    #[test]
    fn it_holds_the_ends_of_its_region() {
        let made = |cells: &[([i32; 3], u16)]| {
            let mut t = Octree::default();
            t.cells.extend(cells.iter().copied());
            t.rebuild();
            t
        };
        let ends = voxel_volume::agree::holds_the_ends_of_its_region;
        ends(&component(), geometry::of_cells, made);
    }

    /// The nodes kept by the changes answer as made afresh ([`PointerTree`]'s
    /// `kept_as_made_afresh`); a change writes at most nine words per level it goes through
    /// and sixteen per level the root grows.
    #[test]
    fn kept_by_the_changes_as_made_afresh() {
        crate::edges::voxel_volume::pointer_tree::kept_as_made_afresh(29, 0, |cells| {
            let mut t = Octree::default();
            t.cells.extend(cells.iter().map(|(&c, &m)| (c, m)));
            t.rebuild();
            t
        });
    }
}
