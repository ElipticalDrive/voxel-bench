//! A storage: a k-d tree over the non-empty cells. A node holds the box of its cells; one of
//! more than 8 cells splits its box's longest axis at the median cell's coordinate (cells below
//! it go left, the rest right; when no cell lies below the median, at the next coordinate
//! above the lowest, so both sides hold cells), one of at most 8 is a leaf listing them. A
//! lookup descends by the splits and scans a leaf. Each leaf owns [`SLOTS`] places of the list,
//! so the tree is kept by the changes alone: a change descends to its leaf and writes there (a
//! material 1 word; a new cell its place and the leaf's count, 5, plus 6 per box on the path it
//! grows; a cleared one the leaf's last cell moved into its place and the count, 5); boxes grow
//! but do not shrink (the root's follows the cells' extent, 6 words when it moves). It is made
//! afresh (sorting at every level, O(n log^2 n) for n cells) only when a new cell's leaf is
//! full or fewer than half the cells it was made from are left. It offers `empty`, exact, by
//! box query (descending only into nodes whose box meets the asked box; on the GPU, a query
//! deeper than its stack of 64 says "cannot say").
use std::{collections::HashMap, sync::Arc};

use crate::edges::{
    voxel_volume::{
        self, VoxelVolume,
        kept::{self, Extent, Kept, Layout, Update},
    },
    the_world::geometry,
};
use mr_core::Component;

/// The most cells a leaf lists.
const LEAF: usize = 8;
/// The places of the list a leaf owns: room for as many cells again as it is made with.
const SLOTS: usize = 2 * LEAF;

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
    /// Cells `first..first + count` of the tree's list (`first` a multiple of [`SLOTS`]).
    Leaf { first: u32, count: u32 },
}

#[derive(Clone, Default)]
pub struct Tree {
    /// Every non-empty cell (what the tree is made from).
    cells: HashMap<[i32; 3], u16>,
    /// The cells in leaf order, [`SLOTS`] places per leaf.
    list: Vec<([i32; 3], u16)>,
    /// The nodes, each before its subtrees, the root first (none without cells).
    nodes: Vec<KdNode>,
    /// The cells' extent (the root's box).
    extent: Extent,
    /// The cells it was last made afresh from.
    built: usize,
    /// A change of this batch did not fit: made afresh when it is settled.
    remake: bool,
    /// Times it was made afresh.
    made: u64,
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
    /// The tree made afresh from the cells, each leaf's cells at the start of its places.
    fn rebuild(&mut self) {
        let mut cells: Vec<_> = self.cells.iter().map(|(&c, &m)| (c, m)).collect();
        cells.sort_unstable();
        self.nodes.clear();
        if !cells.is_empty() {
            build(&mut cells, 0, &mut self.nodes);
        }
        self.list.clear();
        for n in &mut self.nodes {
            if let Kind::Leaf { first, count } = &mut n.kind {
                let at = self.list.len();
                self.list.extend_from_slice(&cells[*first as usize..(*first + *count) as usize]);
                self.list.resize(at + SLOTS, ([0; 3], 0));
                *first = at as u32;
            }
        }
        self.extent = Extent::of(self.cells.keys().copied());
        (self.built, self.remake, self.made) = (self.cells.len(), false, self.made + 1);
    }
    /// The nodes from the root to the leaf `cell` descends to by the splits (the leaf last).
    fn path(&self, cell: [i32; 3]) -> Vec<usize> {
        let mut path = vec![0];
        while let Kind::Split { axis, at, right } = self.nodes[*path.last().unwrap()].kind {
            let i = *path.last().unwrap();
            path.push(if cell[axis] < at { i + 1 } else { right as usize });
        }
        path
    }
    /// One change kept in the tree: `false` where it cannot be (a new cell's leaf full).
    fn keep(&mut self, cell: [i32; 3], was: u16, material: u16) -> bool {
        let path = self.path(cell);
        let leaf = *path.last().unwrap();
        let Kind::Leaf { first, count } = self.nodes[leaf].kind else { unreachable!() };
        let (first, count) = (first as usize, count as usize);
        let slot = (first..first + count).find(|&i| self.list[i].0 == cell);
        match (was, material, slot) {
            (0, _, _) => {
                if count == SLOTS {
                    return false;
                }
                self.list[first + count] = (cell, material);
                for &i in &path {
                    let n = &mut self.nodes[i];
                    n.lo = [0, 1, 2].map(|a| n.lo[a].min(cell[a]));
                    n.hi = [0, 1, 2].map(|a| n.hi[a].max(cell[a] + 1));
                }
                self.nodes[leaf].kind = Kind::Leaf { first: first as u32, count: count as u32 + 1 };
            }
            (_, 0, Some(i)) => {
                self.list[i] = self.list[first + count - 1];
                self.nodes[leaf].kind = Kind::Leaf { first: first as u32, count: count as u32 - 1 };
            }
            (_, _, Some(i)) => self.list[i].1 = material,
            (_, _, None) => unreachable!("a cell held is in its leaf"),
        }
        true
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

impl Layout for Tree {
    type By = geometry::Value;
    fn apply(&mut self, cell: [i32; 3], material: u16) {
        let was = self.cells.get(&cell).copied().unwrap_or(0);
        if was == material {
            return;
        }
        geometry::Cells::set(&mut self.cells, cell, material);
        if (was == 0) != (material == 0) {
            self.extent.count(cell, material != 0);
        }
        if !self.remake && !self.nodes.is_empty() {
            self.remake = !self.keep(cell, was, material);
        } else {
            self.remake = true;
        }
    }
    /// Made afresh where a change did not fit or fewer than half its cells are left; otherwise
    /// the root's box follows the cells' extent.
    fn settle(&mut self, _: &Self::By) {
        if self.remake || self.cells.is_empty() || self.cells.len() * 2 < self.built {
            self.rebuild();
        } else if let Some((lo, hi)) = self.extent.ends() {
            (self.nodes[0].lo, self.nodes[0].hi) = (lo, hi.map(|v| v + 1));
        }
    }
    fn words(&self) -> Vec<Vec<u32>> {
        let t = self;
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

/// The tree and a count of the updates that changed it.
pub type Node = Kept<Tree>;

/// Its volume, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn volume(node: &Node) -> Arc<Tree> {
    node.volume()
}

pub fn component() -> Component {
    kept::component::<Tree>(
        "A k-d tree over the non-empty cells, split at the median of the longest axis, leaves \
         of at most 8 made with room for as many again; kept by the changes, made afresh when a \
         leaf is full.",
        crate::edges::the_world::port("changes").reads("geometry").asynchronous(),
        voxel_volume::port("volume").offers("empty"),
        Update::Once,
        vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{volume}"))],
    )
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

    /// Random batches of changes (new, changed and cleared cells in small boxes): the tree kept
    /// by the changes answers every cell of the box, the bounds and `empty` of boxes as the one
    /// made afresh does; a batch it is not made afresh for writes at most 5 words plus 6 per box
    /// on the path a change, and 6 for the bounds (the words compared); made afresh only now
    /// and then.
    #[test]
    fn kept_by_the_changes_as_made_afresh() {
        use crate::edges::the_world::geometry::Change;
        let mut s = 47u64;
        let (mut batches, mut remade) = (0, 0);
        for round in 0..30 {
            let mut r = |m: i32| (mr_seeded::next(&mut s) % m as u32) as i32;
            let n = [2 + r(14), 2 + r(14), 2 + r(14)];
            let mut kept = Tree::default();
            for _ in 0..30 {
                let mut batch = HashMap::new();
                for _ in 0..r(40) {
                    let c = [r(n[0]) - 1, r(n[1]) - 1, r(n[2]) - 1];
                    batch.insert(c, if r(3) == 0 { 0 } else { 1 + r(3) as u16 });
                }
                let changes: Vec<_> =
                    batch.iter().map(|(&cell, &material)| Change { cell, material }).collect();
                let (before, was) = (kept.words(), kept.made);
                let depth = (0..kept.nodes.len()).map(|i| kept_depth(&kept, i)).max().unwrap_or(0);
                kept::updated(&mut kept, &Arc::new(changes.clone()));
                if kept.made == was {
                    let after = kept.words();
                    let written: usize = before
                        .iter()
                        .zip(&after)
                        .map(|(b, a)| {
                            assert_eq!(b.len(), a.len(), "round {round}");
                            b.iter().zip(a).filter(|(x, y)| x != y).count()
                        })
                        .sum();
                    assert!(written <= changes.len() * (5 + 6 * depth) + 6, "round {round}");
                }
                (batches, remade) = (batches + 1, remade + (kept.made - was));
                let mut fresh = Tree { cells: kept.cells.clone(), ..Tree::default() };
                fresh.rebuild();
                assert_eq!(kept.bounds(), fresh.bounds(), "round {round}");
                for x in -2..n[0] {
                    for y in -2..n[1] {
                        for z in -2..n[2] {
                            let c = [x, y, z];
                            assert_eq!(kept.material(c), fresh.material(c), "round {round}");
                            let top = [x + 1 + r(4), y + 1 + r(4), z + 1 + r(4)];
                            assert_eq!(kept.empty(c, top), fresh.empty(c, top), "round {round}");
                        }
                    }
                }
            }
        }
        assert!(remade * 4 < batches, "made afresh {remade} times in {batches} batches");
    }

    /// The nodes on the path from the root to node `i`, itself included.
    fn kept_depth(t: &Tree, i: usize) -> usize {
        let mut at = 0;
        let mut d = 1;
        while at != i {
            let Kind::Split { right, .. } = t.nodes[at].kind else { return 0 };
            at = if (i as u32) < right { at + 1 } else { right as usize };
            d += 1;
        }
        d
    }
}
