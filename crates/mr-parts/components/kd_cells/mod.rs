//! A storage: a k-d tree over the non-empty cells. A node holds the box of its cells; one of
//! more than 8 cells splits its box's longest axis at the median cell's coordinate (cells below
//! it go left, the rest right; when no cell lies below the median, at the next coordinate
//! above the lowest, so both sides hold cells), one of at most 8 is a leaf listing them. A
//! lookup descends by the splits and scans a leaf. The tree has no room for a change: it is
//! rebuilt from the cells after each update (sorting at every level, O(n log^2 n) for n cells,
//! however few changed). It offers `empty`, exact, by box query (descending only into nodes
//! whose box meets the asked box; on the GPU, a query deeper than its stack of 64 says
//! "cannot say").
use std::{collections::HashMap, sync::Arc};

use crate::edges::{
    voxel_volume::{self, VoxelVolume},
    world_changes,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

/// The most cells a leaf lists.
const LEAF: usize = 8;

/// A node: the box of its cells (max exclusive) and its kind.
#[derive(Clone, Copy)]
struct KdNode {
    lo: [i32; 3],
    hi: [i32; 3],
    kind: Kind,
}

#[derive(Clone, Copy)]
enum Kind {
    /// Cells with `axis` below `at` in the node after this one, the rest in node `right`.
    Split { axis: usize, at: i32, right: u32 },
    /// Cells `first..first + count` of the tree's list.
    Leaf { first: u32, count: u32 },
}

#[derive(Clone, Default)]
pub struct Tree {
    /// Every non-empty cell (what the tree is made from).
    cells: HashMap<[i32; 3], u16>,
    /// The cells in leaf order.
    list: Vec<([i32; 3], u16)>,
    /// The nodes, each before its subtrees, the root first (none without cells).
    nodes: Vec<KdNode>,
}

/// The box of `cells`, max exclusive.
fn bound(cells: &[([i32; 3], u16)]) -> ([i32; 3], [i32; 3]) {
    cells.iter().fold(([i32::MAX; 3], [i32::MIN; 3]), |(lo, hi), (c, _)| {
        ([0, 1, 2].map(|a| lo[a].min(c[a])), [0, 1, 2].map(|a| hi[a].max(c[a] + 1)))
    })
}

/// The subtree of `cells` (starting at `first` of the list) appended to `nodes`.
fn build(cells: &mut [([i32; 3], u16)], first: usize, nodes: &mut Vec<KdNode>) {
    let (lo, hi) = bound(cells);
    if cells.len() <= LEAF {
        nodes.push(KdNode { lo, hi, kind: Kind::Leaf { first: first as u32, count: cells.len() as u32 } });
        return;
    }
    let axis = (0..3).max_by_key(|&a| (hi[a] - lo[a], usize::MAX - a)).unwrap();
    cells.sort_unstable_by_key(|c| c.0[axis]);
    let mut at = cells[cells.len() / 2].0[axis];
    if at == lo[axis] {
        // More than one cell, distinct: the longest axis spans more than one coordinate.
        at = cells.iter().map(|c| c.0[axis]).find(|&v| v > lo[axis]).expect("two coordinates");
    }
    let left = cells.partition_point(|c| c.0[axis] < at);
    let me = nodes.len();
    nodes.push(KdNode { lo, hi, kind: Kind::Leaf { first: 0, count: 0 } });
    let (l, r) = cells.split_at_mut(left);
    build(l, first, nodes);
    let right = nodes.len() as u32;
    build(r, first + left, nodes);
    nodes[me].kind = Kind::Split { axis, at, right };
}

impl Tree {
    /// The tree made afresh from the cells.
    fn rebuild(&mut self) {
        self.list = self.cells.iter().map(|(&c, &m)| (c, m)).collect();
        self.list.sort_unstable();
        self.nodes.clear();
        if !self.list.is_empty() {
            build(&mut self.list, 0, &mut self.nodes);
        }
    }
}

impl VoxelVolume for Tree {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        self.nodes.first().map_or(([0; 3], [0; 3]), |n| (n.lo, n.hi))
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        let mut i = 0;
        loop {
            let Some(n) = self.nodes.get(i) else { return 0 };
            match n.kind {
                Kind::Split { axis, at, right } => i = if cell[axis] < at { i + 1 } else { right as usize },
                Kind::Leaf { first, count } => {
                    let cells = &self.list[first as usize..(first + count) as usize];
                    return cells.iter().find(|c| c.0 == cell).map_or(0, |c| c.1);
                }
            }
        }
    }
    /// No cell of a leaf whose box meets the asked box lies inside it.
    fn empty(&self, lo: [i32; 3], hi: [i32; 3]) -> bool {
        let mut stack = if self.nodes.is_empty() { vec![] } else { vec![0] };
        while let Some(i) = stack.pop() {
            let n = self.nodes[i];
            if (0..3).any(|a| n.hi[a] <= lo[a] || hi[a] <= n.lo[a]) {
                continue;
            }
            match n.kind {
                Kind::Split { right, .. } => stack.extend([right as usize, i + 1]),
                Kind::Leaf { first, count } => {
                    let cells = &self.list[first as usize..(first + count) as usize];
                    if cells.iter().any(|(c, _)| (0..3).all(|a| lo[a] <= c[a] && c[a] < hi[a])) {
                        return false;
                    }
                }
            }
        }
        true
    }
}

/// The volume's functions in WGSL from the words [`Node::words`] gives. Bindings: the number
/// of nodes; per node 8 words: its box (min, max), then the axis it splits (3: a leaf) in the
/// low 2 bits and the right child (a leaf: its first cell) above, then the split coordinate (a
/// leaf: its number of cells); per cell of the list its coordinates and material.
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.head: array<u32, 4>;
@group(0) @binding($bind.1) var<storage, read_write> $self.nodes: array<i32>;
@group(0) @binding($bind.2) var<storage, read_write> $self.list: array<i32>;
fn $self.lo(n: u32) -> vec3<i32> {
    return vec3<i32>($self.nodes[8u * n], $self.nodes[8u * n + 1u], $self.nodes[8u * n + 2u]);
}
fn $self.hi(n: u32) -> vec3<i32> {
    return vec3<i32>($self.nodes[8u * n + 3u], $self.nodes[8u * n + 4u], $self.nodes[8u * n + 5u]);
}
fn $self.volume.bounds_min() -> vec3<i32> {
    if ($self.head[0] == 0u) { return vec3<i32>(0); }
    return $self.lo(0u);
}
fn $self.volume.bounds_max() -> vec3<i32> {
    if ($self.head[0] == 0u) { return vec3<i32>(0); }
    return $self.hi(0u);
}
fn $self.volume.material(cell: vec3<i32>) -> u32 {
    if ($self.head[0] == 0u) { return 0u; }
    var n = 0u;
    for (var depth = 0u; depth < $self.head[0]; depth++) {
        let w = u32($self.nodes[8u * n + 6u]);
        let at = $self.nodes[8u * n + 7u];
        if ((w & 3u) == 3u) {
            let first = w >> 2u;
            for (var i = first; i < first + u32(at); i++) {
                if (all(vec3<i32>($self.list[4u * i], $self.list[4u * i + 1u], $self.list[4u * i + 2u]) == cell)) {
                    return u32($self.list[4u * i + 3u]);
                }
            }
            return 0u;
        }
        if (cell[w & 3u] < at) { n += 1u; } else { n = w >> 2u; }
    }
    return 0u;
}
fn $self.volume.empty(lo: vec3<i32>, hi: vec3<i32>) -> bool {
    if ($self.head[0] == 0u) { return true; }
    var stack: array<u32, 64>;
    stack[0] = 0u;
    var top = 1u;
    while (top > 0u) {
        top -= 1u;
        let n = stack[top];
        if (any($self.hi(n) <= lo) || any(hi <= $self.lo(n))) { continue; }
        let w = u32($self.nodes[8u * n + 6u]);
        if ((w & 3u) == 3u) {
            let first = w >> 2u;
            for (var i = first; i < first + u32($self.nodes[8u * n + 7u]); i++) {
                let c = vec3<i32>($self.list[4u * i], $self.list[4u * i + 1u], $self.list[4u * i + 2u]);
                if (all(lo <= c) && all(c < hi)) { return false; }
            }
            continue;
        }
        if (top + 2u > 64u) { return false; }
        stack[top] = w >> 2u;
        stack[top + 1u] = n + 1u;
        top += 2u;
    }
    return true;
}
";

/// The tree and a count of the updates that changed it.
pub struct Node(Arc<Tree>, u64);

/// Its volume, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn volume(node: &Node) -> Arc<Tree> {
    node.0.clone()
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        match f {
            0 => {
                let changes: &world_changes::Value = io.input(0);
                if !changes.is_empty() {
                    let t = Arc::make_mut(&mut self.0);
                    for ch in changes.iter() {
                        if ch.material == 0 {
                            t.cells.remove(&ch.cell);
                        } else {
                            t.cells.insert(ch.cell, ch.material);
                        }
                    }
                    t.rebuild();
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
        let t = &self.0;
        let mut nodes: Vec<u32> = t
            .nodes
            .iter()
            .flat_map(|n| {
                let (w, at) = match n.kind {
                    Kind::Split { axis, at, right } => (right << 2 | axis as u32, at as u32),
                    Kind::Leaf { first, count } => (first << 2 | 3, count),
                };
                n.lo.iter().chain(&n.hi).map(|&v| v as u32).chain([w, at])
            })
            .collect();
        let mut list: Vec<u32> = t.list.iter().flat_map(|(c, m)| [c[0] as u32, c[1] as u32, c[2] as u32, *m as u32]).collect();
        if nodes.is_empty() {
            (nodes, list) = (vec![0; 8], vec![0; 4]);
        }
        vec![vec![t.nodes.len() as u32, 0, 0, 0], nodes, list]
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
            "A k-d tree over the non-empty cells, split at the median of the longest axis, leaves of at most 8; rebuilt per update.",
            mr_core::node_maker(|_| Box::new(Node(Arc::default(), 0))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Random worlds (dense and sparse, flat ones with many ties on an axis among them) agree
    /// with a map of the cells: every material, the bounds the cells' box, and `empty` exact.
    #[test]
    fn it_agrees_with_a_map_of_the_cells() {
        let mut seed = 5u32;
        let mut next = |n: u32| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed % n
        };
        for round in 0..8u32 {
            let mut t = Tree::default();
            let span = [4, 30, 30, 1, 60, 8, 2, 30][round as usize];
            let count = 50 + next(1500);
            for _ in 0..count {
                let mut cell = [0; 3].map(|_: i32| next(span) as i32 - span as i32 / 2);
                if round % 3 == 2 {
                    cell[round as usize % 3] = 0;
                }
                t.cells.insert(cell, next(9) as u16 + 1);
            }
            t.rebuild();
            let want = t.cells.clone();
            let lo = want.keys().fold([i32::MAX; 3], |l, c| [0, 1, 2].map(|a| l[a].min(c[a])));
            let hi = want.keys().fold([i32::MIN; 3], |h, c| [0, 1, 2].map(|a| h[a].max(c[a] + 1)));
            assert_eq!(t.bounds(), (lo, hi));
            let s = span as i32 + 4;
            for _ in 0..3000 {
                let cell = [0; 3].map(|_: i32| next(s as u32) as i32 - s / 2);
                assert_eq!(t.material(cell), want.get(&cell).copied().unwrap_or(0), "{cell:?}");
                let side = [0; 3].map(|_: i32| next(10) as i32 + 1);
                let top = [0, 1, 2].map(|a| cell[a] + side[a]);
                let holds = want.keys().any(|k| (0..3).all(|a| cell[a] <= k[a] && k[a] < top[a]));
                assert_eq!(t.empty(cell, top), !holds, "{cell:?}..{top:?}");
            }
        }
        let mut t = Tree::default();
        t.rebuild();
        assert!(t.empty([0; 3], [9; 3]) && t.material([0; 3]) == 0);
    }
}
