//! A storage: a pointer octree built from the world's changes. The root is the smallest cube of
//! 2^L cells a side from the bounds' lowest cell holding the bounds (spans below 2^30 cells a
//! side are held; a cell's place in it is its offset from that cell); a node of level k >= 2 names, per octant, the
//! node of level k - 1 or none, and a node of level 1 holds the materials of its 2x2x2 cells.
//! A lookup descends from the root; with its type's cursor it remembers the last node of level
//! 1 and of level 3 it went through, and resumes from the lowest of them holding the next cell.
//! It offers `empty` (descending only where the box meets non-empty octants) and the cursor.
//! It accepts only changes within 2^29 cells of the origin (`world_changes::NEAR_2_29`), so
//! its spans stay below 2^30.
//!
//! It is kept by the changes alone: a set cell descends, making the nodes it lacks (from the
//! nodes no octant names, else at the end), a cleared one frees the nodes it leaves empty, a
//! cell outside the root grows it a level at a time towards the cell (the old root becomes the
//! new one's child). All is made afresh when the root would pass 2^30 cells a side, when no
//! cell is left, or when unused nodes reach half of all.
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use crate::edges::{
    voxel_volume::{self, VoxelVolume},
    world_changes,
};
use mr_core::{Access, Component, Cursor, CursorValue, Domain, DynNode, FnDecl, Io, Out, Read, Write};

#[derive(Clone, Default)]
pub struct Octree {
    /// Every non-empty cell (what the nodes are made from).
    cells: HashMap<[i32; 3], u16>,
    /// The bounds of the cells: lowest cell and cells a side (none: zero).
    min: [i32; 3],
    size: [i32; 3],
    /// The root's lowest cell and its level (0: no cells, no nodes).
    org: [i32; 3],
    levels: u32,
    /// Eight words per node, the root first: octant (x + 2 y + 4 z, from the bit of the cell's
    /// offset below the node's level) to 0 (empty) or 1 + the child's node (level >= 2),
    /// or to the material (level 1).
    nodes: Vec<u32>,
    /// Per axis, how many cells lie at each coordinate: the bounds are its first and last.
    counts: [BTreeMap<i32, u32>; 3],
    /// Nodes no octant names (all their words zero).
    free: Vec<u32>,
    /// Words of nodes written by changes kept without making all afresh.
    touched: u64,
    /// Times all were made afresh.
    made: u64,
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

/// The octant of the offset `r` below the bit `bit`.
fn octant(r: [i32; 3], bit: u32) -> usize {
    (0..3).map(|a| (((r[a] >> bit) & 1) as usize) << a).sum()
}

/// Whether the offset `r` is in the cube of `side` cells from the offset `org`.
fn within(r: [i32; 3], org: [i32; 3], side: i64) -> bool {
    (0..3).all(|a| r[a] >= org[a] && ((r[a] - org[a]) as i64) < side)
}

impl Octree {
    /// The changes applied to the cells, the bounds and the nodes, each by itself where it can
    /// be; else (or where unused nodes grew to half of all) the nodes made afresh.
    fn update(&mut self, changes: &[world_changes::Change]) {
        let mut afresh = false;
        for ch in changes {
            let old = self.cells.get(&ch.cell).copied().unwrap_or(0);
            if old == ch.material {
                continue;
            }
            if ch.material == 0 {
                self.cells.remove(&ch.cell);
            } else {
                self.cells.insert(ch.cell, ch.material);
            }
            if (old == 0) != (ch.material == 0) {
                for a in 0..3 {
                    let n = self.counts[a].entry(ch.cell[a]).or_insert(0);
                    if old == 0 {
                        *n += 1;
                    } else {
                        *n -= 1;
                        if *n == 0 {
                            self.counts[a].remove(&ch.cell[a]);
                        }
                    }
                }
            }
            afresh = afresh || self.levels == 0 || !self.set(ch.cell, ch.material);
        }
        if afresh || self.cells.is_empty() || 2 * 8 * self.free.len() > self.nodes.len() {
            return self.rebuild();
        }
        self.bound();
    }

    /// The bounds from the counts of cells per coordinate.
    fn bound(&mut self) {
        let ends = self.counts.each_ref().map(|c| c.first_key_value().zip(c.last_key_value()));
        if ends.iter().any(|e| e.is_none()) {
            (self.min, self.size) = ([0; 3], [0; 3]);
            return;
        }
        let ends = ends.map(|e| e.map(|(lo, hi)| (*lo.0, *hi.0)).unwrap());
        self.min = ends.map(|e| e.0);
        self.size = ends.map(|e| e.1 - e.0 + 1);
    }

    /// A node of zeros: one no octant names, else a new one at the end.
    fn alloc(&mut self) -> usize {
        self.touched += 8;
        self.free.pop().map(|n| n as usize).unwrap_or_else(|| {
            self.nodes.extend([0; 8]);
            self.nodes.len() / 8 - 1
        })
    }

    /// The cell `cell` given the material `m` (0: cleared) in the nodes, the root grown to hold
    /// it; false (nothing done) where it would pass 2^30 cells a side.
    fn set(&mut self, cell: [i32; 3], m: u16) -> bool {
        loop {
            let r = [0, 1, 2].map(|a| cell[a] as i64 - self.org[a] as i64);
            let side = 1i64 << self.levels;
            if (0..3).all(|a| r[a] >= 0 && r[a] < side) {
                break;
            }
            if m == 0 {
                return true;
            }
            if self.levels >= 30 {
                return false;
            }
            // The old root goes where the cell is not: below it on an axis the cell is below.
            let mut o = 0;
            for a in 0..3 {
                if r[a] < 0 {
                    self.org[a] -= side as i32;
                    o |= 1 << a;
                }
            }
            let child = self.alloc();
            self.nodes.copy_within(0..8, child * 8);
            self.nodes[..8].fill(0);
            self.nodes[o] = child as u32 + 1;
            self.levels += 1;
            self.touched += 8;
        }
        let c = [0, 1, 2].map(|a| cell[a] - self.org[a]);
        // The slots gone through, the root's first.
        let mut path = [0usize; 32];
        let mut node = 0;
        for level in (2..=self.levels).rev() {
            let slot = node * 8 + octant(c, level - 1);
            path[level as usize] = slot;
            if self.nodes[slot] == 0 {
                if m == 0 {
                    return true;
                }
                let n = self.alloc();
                self.nodes[slot] = n as u32 + 1;
                self.touched += 1;
            }
            node = self.nodes[slot] as usize - 1;
        }
        self.nodes[node * 8 + octant(c, 0)] = m as u32;
        self.touched += 1;
        // A cleared cell frees the nodes it leaves empty, going up.
        let mut level = 2;
        while m == 0 && node != 0 && self.nodes[node * 8..node * 8 + 8].iter().all(|&w| w == 0) {
            self.free.push(node as u32);
            self.nodes[path[level]] = 0;
            self.touched += 1;
            node = path[level] / 8;
            level += 1;
        }
        true
    }

    /// The nodes made afresh from the cells.
    fn rebuild(&mut self) {
        self.made += 1;
        self.free.clear();
        self.counts = Default::default();
        for c in self.cells.keys() {
            for a in 0..3 {
                *self.counts[a].entry(c[a]).or_insert(0) += 1;
            }
        }
        let mut cells: Vec<_> = self.cells.iter().map(|(&c, &m)| (c, m)).collect();
        cells.sort_unstable();
        let lo = cells.iter().map(|c| c.0).reduce(|a, b| [0, 1, 2].map(|i| a[i].min(b[i])));
        let hi = cells.iter().map(|c| c.0).reduce(|a, b| [0, 1, 2].map(|i| a[i].max(b[i])));
        let (Some(lo), Some(hi)) = (lo, hi) else {
            (self.min, self.size, self.org, self.levels, self.nodes) = ([0; 3], [0; 3], [0; 3], 0, vec![]);
            return;
        };
        self.min = lo;
        self.size = [0, 1, 2].map(|i| hi[i] - lo[i] + 1);
        let mut levels = 1;
        while (0..3).any(|a| self.size[a] as i64 > 1 << levels) {
            levels += 1;
        }
        self.levels = levels;
        self.org = lo;
        self.nodes = vec![0; 8];
        for (c, m) in cells {
            let c = [0, 1, 2].map(|a| c[a] - lo[a]);
            let mut node = 0;
            for level in (2..=levels).rev() {
                let slot = node * 8 + octant(c, level - 1);
                if self.nodes[slot] == 0 {
                    self.nodes.extend([0; 8]);
                    self.nodes[slot] = (self.nodes.len() / 8) as u32;
                }
                node = self.nodes[slot] as usize - 1;
            }
            self.nodes[node * 8 + octant(c, 0)] = m as u32;
        }
    }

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
    /// Every octant the box meets is empty, found by going down where one is not.
    fn empty(&self, lo: [i32; 3], hi: [i32; 3]) -> bool {
        if self.levels == 0 {
            return true;
        }
        let mut stack = vec![(self.org, 0usize, self.levels)];
        while let Some((org, node, level)) = stack.pop() {
            let half = 1 << (level - 1);
            for i in 0..8 {
                let at = [0, 1, 2].map(|a| org[a] + if i >> a & 1 == 1 { half } else { 0 });
                if (0..3).any(|a| at[a] >= hi[a] || at[a] + half <= lo[a]) {
                    continue;
                }
                let e = self.nodes[node * 8 + i];
                if e == 0 {
                    continue;
                }
                if level == 1 {
                    return false;
                }
                stack.push((at, e as usize - 1, level - 1));
            }
        }
        true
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

/// The nodes and a count of the updates that changed them.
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
                    Arc::make_mut(&mut self.0).update(changes);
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
        let mut header: Vec<u32> = [t.min, t.size, t.org].concat().into_iter().map(|v| v as u32).collect();
        header.extend([t.levels, 0, 0]);
        vec![header, t.nodes.clone()]
    }
}

pub fn component() -> Component {
    Component {
        // It accepts only worlds spanning less than it holds.
        inputs: vec![
            world_changes::port("changes").asynchronous().within(world_changes::NEAR_2_29, &[]),
        ],
        outputs: vec![voxel_volume::port("volume").offers("empty").offers("cursor")],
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
            "A pointer octree of the non-empty cells; lookups resume from a cursor.",
            mr_core::node_maker(|_| Box::new(Node(Arc::default(), 0))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::world_changes::Change;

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
        let mut t = Octree::default();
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

    fn next(s: &mut u64) -> u32 {
        *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (*s >> 33) as u32
    }

    /// After random batches of cells set and cleared, in boxes across zero that widen as it
    /// goes (the root growing, now and then by far cells), the nodes kept by the changes answer
    /// every lookup, the bounds and `empty` as nodes made afresh; a change writes at most nine
    /// words per level it goes through and sixteen per level the root grows, and all is made
    /// afresh in few batches.
    #[test]
    fn kept_by_the_changes_as_made_afresh() {
        let mut s = 29u64;
        for round in 0..30 {
            let mut kept = Octree::default();
            let mut made = 0;
            for batch in 0..40 {
                let mut r = |m: i32| (next(&mut s) % (2 * m as u32 + 1)) as i32 - m;
                let reach = 2 + batch / 2 + round / 3;
                let mut changes = vec![];
                for _ in 0..r(10) + 10 {
                    let far = r(30) == 30;
                    let cell = [0; 3].map(|_| if far { r(1 << 12) } else { r(reach) });
                    let material = if r(2) < 0 { 0 } else { 1 + r(2).unsigned_abs() as u16 };
                    changes.push(Change { cell, material });
                }
                for ch in &changes {
                    let (before, levels) = (kept.touched, kept.levels);
                    let made_before = kept.made;
                    kept.update(std::slice::from_ref(ch));
                    if kept.made == made_before {
                        let grown = (kept.levels - levels) as u64;
                        let bound = 9 * kept.levels as u64 + 16 * grown;
                        assert!(kept.touched - before <= bound, "round {round}: {}", kept.touched - before);
                    }
                }
                made = kept.made;
                let mut fresh = Octree { cells: kept.cells.clone(), ..Octree::default() };
                fresh.rebuild();
                assert_eq!(kept.bounds(), fresh.bounds(), "round {round}");
                let mut at = Cursor::default();
                let (lo, hi) = fresh.bounds();
                for z in lo[2] - 1..=hi[2] {
                    for y in lo[1] - 1..=hi[1] {
                        for x in (lo[0] - 1..=hi[0]).take(64) {
                            let m = fresh.material([x, y, z]);
                            assert_eq!(kept.material([x, y, z]), m, "round {round}");
                            assert_eq!(kept.material_at([x, y, z], &mut at), m, "round {round}");
                        }
                    }
                    if hi[2] - lo[2] > 64 {
                        break;
                    }
                }
                for _ in 0..20 {
                    let a = [0; 3].map(|_| r(reach + 2));
                    let b = a.map(|v| v + 1 + r(3).abs());
                    assert_eq!(kept.empty(a, b), fresh.empty(a, b), "round {round}");
                }
            }
            assert!(made <= 15, "round {round}: made afresh {made} times");
        }
    }
}
