//! A storage: an octree whose equal subtrees are stored once (a directed acyclic graph). The
//! root is a cube of 2^L cells a side from its lowest cell (its origin) holding the bounds
//! (spans below 2^30 cells a side are held; a cell's place in it is its offset from the
//! origin). A node is eight words, its children in order of digit (z, y, x bits): of a node of
//! level >= 2, the child's node plus one (0: an empty cube); of level 1, the cell's material. A
//! node is stored once however many cubes of its level have its contents. It offers `empty`.
//! It accepts only changes within 2^29 cells of the origin (`world_changes::NEAR_2_29`), so
//! its spans stay below 2^30.
//!
//! It is kept by the changes alone (HashDAG, Careil et al. 2020): a change copies the path from
//! the root to its cell, each node of it looked up in a kept table of the nodes by level and
//! contents and stored only where no equal node is; each node counts the entries naming it,
//! and one named by none is freed (its children counted down in turn) and reused. A cell
//! outside the root grows it a level at a time towards the cell. All is made afresh (the
//! origin the bounds' lowest cell, the root the smallest cube holding them) when the root
//! would pass 2^30 cells a side, when no cell is left, or when unused nodes reach half of all.
use crate::edges::voxel_volume::octants::digit;
use std::{collections::HashMap, sync::Arc};

use crate::edges::{
    voxel_volume::{
        self, VoxelVolume,
        kept::{self, Extent, Kept, Layout, Update},
    },
    world_changes,
};
use mr_core::Component;

/// A cell's offset and material.
type Held = ([i32; 3], u16);

/// The nodes by level and contents: each one's node plus one.
type Table = HashMap<(u32, [u32; 8]), u32>;

#[derive(Clone, Default)]
pub struct Dag {
    /// Every non-empty cell (what the nodes are made from).
    cells: HashMap<[i32; 3], u16>,
    /// The bounds of the cells: lowest cell and cells a side (none: zero).
    min: [i32; 3],
    size: [i32; 3],
    /// The root's lowest cell.
    org: [i32; 3],
    /// The root's level (0: no cells, no nodes).
    levels: u32,
    /// Eight words per node.
    nodes: Vec<u32>,
    /// The root node.
    root: u32,
    /// Per node, its level (0: free).
    level: Vec<u32>,
    /// Per node, the entries naming it (the root's own counted once).
    refs: Vec<u32>,
    /// The nodes stored, by level and contents.
    table: Table,
    /// Per axis, how many cells lie at each coordinate: the bounds are its first and last.
    counts: Extent,
    /// Nodes no entry names.
    free: Vec<u32>,
    /// Words of nodes written by changes kept without making all afresh.
    touched: u64,
    /// Times all were made afresh.
    made: u64,
    /// A change of the batch could not be applied in place: settle makes it afresh.
    afresh: bool,
}

/// The entry for the cube of `level` holding `cells` (offsets): its node plus one, shared with
/// an equal node of the same level (`seen`), or 0 if it holds none; new nodes go to `nodes`.
fn build(cells: &[Held], level: u32, nodes: &mut Vec<u32>, seen: &mut Table) -> u32 {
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
            build(group, level - 1, nodes, seen)
        };
    }
    *seen.entry((level, words)).or_insert_with(|| {
        nodes.extend(words);
        (nodes.len() / 8) as u32
    })
}

impl Dag {
    /// The nodes made afresh from the cells, the origin and root given (`levels` >= 1, the
    /// cells within).
    fn made_at(&mut self, org: [i32; 3], levels: u32) {
        let cells: Vec<Held> =
            self.cells.iter().map(|(c, &m)| ([0, 1, 2].map(|a| c[a] - org[a]), m)).collect();
        let (mut nodes, mut table) = (vec![], Table::new());
        let root = build(&cells, levels, &mut nodes, &mut table);
        let n = nodes.len() / 8;
        let (mut level, mut refs) = (vec![0; n], vec![0; n]);
        for (&(l, words), &e) in &table {
            level[e as usize - 1] = l;
            if l >= 2 {
                words.iter().filter(|&&w| w != 0).for_each(|&w| refs[w as usize - 1] += 1);
            }
        }
        refs[root as usize - 1] += 1;
        (self.org, self.levels, self.nodes, self.root) = (org, levels, nodes, root - 1);
        (self.level, self.refs, self.table, self.free) = (level, refs, table, vec![]);
    }

    /// The nodes made afresh from the cells: the origin the bounds' lowest cell, the root the
    /// smallest cube holding them.
    fn rebuild(&mut self) {
        self.made += 1;
        self.counts = Extent::of(self.cells.keys().copied());
        (self.min, self.size) = self.counts.bounds();
        if self.cells.is_empty() {
            (self.org, self.levels, self.nodes, self.root) = ([0; 3], 0, vec![], 0);
            (self.level, self.refs, self.table, self.free) = (vec![], vec![], Table::new(), vec![]);
            return;
        }
        let mut levels = 1;
        while (0..3).any(|a| self.size[a] as i64 > 1 << levels) {
            levels += 1;
        }
        self.made_at(self.min, levels);
    }

    /// The entry for a node of `level` holding `words`, counted once more: the stored one where
    /// it is, else one stored now (naming its children once more); 0 for no contents.
    fn intern(&mut self, level: u32, words: [u32; 8]) -> u32 {
        if words == [0; 8] {
            return 0;
        }
        if let Some(&e) = self.table.get(&(level, words)) {
            self.refs[e as usize - 1] += 1;
            return e;
        }
        if level >= 2 {
            words.iter().filter(|&&w| w != 0).for_each(|&w| self.refs[w as usize - 1] += 1);
        }
        let n = self.free.pop().map(|n| n as usize).unwrap_or_else(|| {
            self.nodes.extend([0; 8]);
            self.level.push(0);
            self.refs.push(0);
            self.level.len() - 1
        });
        self.nodes[8 * n..8 * n + 8].copy_from_slice(&words);
        (self.level[n], self.refs[n]) = (level, 1);
        self.touched += 8;
        self.table.insert((level, words), n as u32 + 1);
        n as u32 + 1
    }

    /// The entry `e` counted once less: a node named by none leaves the table and is freed,
    /// its children counted down in turn.
    fn release(&mut self, e: u32) {
        let mut gone = vec![e];
        while let Some(e) = gone.pop() {
            if e == 0 {
                continue;
            }
            let n = e as usize - 1;
            self.refs[n] -= 1;
            if self.refs[n] > 0 {
                continue;
            }
            let words: [u32; 8] = self.nodes[8 * n..8 * n + 8].try_into().unwrap();
            let level = std::mem::take(&mut self.level[n]);
            self.table.remove(&(level, words));
            self.free.push(n as u32);
            if level >= 2 {
                gone.extend(words);
            }
        }
    }

    /// The entry of the cube of `level` that `e` was, with the offset `c` holding `m`, counted
    /// once (`e` itself unchanged in count).
    fn put(&mut self, e: u32, level: u32, c: [i32; 3], m: u16) -> u32 {
        let mut words = if e == 0 { [0; 8] } else { self.words(e) };
        let d = digit(c, level);
        if level == 1 {
            words[d] = m as u32;
            return self.intern(level, words);
        }
        let child = self.put(words[d], level - 1, c, m);
        words[d] = child;
        let made = self.intern(level, words);
        self.release(child);
        made
    }

    fn words(&self, e: u32) -> [u32; 8] {
        let n = e as usize - 1;
        self.nodes[8 * n..8 * n + 8].try_into().unwrap()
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
            let mut words = [0; 8];
            words[o] = self.root + 1;
            self.levels += 1;
            let root = self.intern(self.levels, words);
            self.release(self.root + 1);
            self.root = root - 1;
        }
        let c = [0, 1, 2].map(|a| cell[a] - self.org[a]);
        let root = self.put(self.root + 1, self.levels, c, m);
        self.release(self.root + 1);
        if root == 0 {
            return false;
        }
        self.root = root - 1;
        true
    }
}

impl VoxelVolume for Dag {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        (self.min, [0, 1, 2].map(|a| self.min[a] + self.size[a]))
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        if voxel_volume::within(cell, self.min, self.size).is_none() {
            return 0;
        }
        let r = [0, 1, 2].map(|a| cell[a] - self.org[a]);
        let mut node = self.root as usize;
        for level in (1..=self.levels).rev() {
            let e = self.nodes[8 * node + digit(r, level)];
            if level == 1 {
                return e as u16;
            }
            if e == 0 {
                return 0;
            }
            node = e as usize - 1;
        }
        0
    }
    /// Every child the box meets that is set is empty, going down into the set ones.
    fn empty(&self, lo: [i32; 3], hi: [i32; 3]) -> bool {
        let child = |node, d| (self.nodes[8 * node + d] as usize).checked_sub(1);
        let root = self.root as usize;
        voxel_volume::octants::empty_with(self.org, root, self.levels, 1, child, lo, hi)
    }
}

/// The volume's functions in WGSL from the words [`Node::words`] gives. Bindings: min, size,
/// origin, the root's level and the root node; the nodes.
const WGSL: &str = concat!(
    "
@group(0) @binding($bind.0) var<storage, read_write> $self.box: array<i32, 12>;
@group(0) @binding($bind.1) var<storage, read_write> $self.nodes: array<u32>;
",
    crate::edges::voxel_volume::octants::digit_wgsl!(),
    "fn $self.volume.bounds_min() -> vec3<i32> {
    return vec3<i32>($self.box[0], $self.box[1], $self.box[2]);
}
fn $self.org() -> vec3<i32> {
    return vec3<i32>($self.box[6], $self.box[7], $self.box[8]);
}
fn $self.volume.bounds_max() -> vec3<i32> {
    return $self.volume.bounds_min() + vec3<i32>($self.box[3], $self.box[4], $self.box[5]);
}
fn $self.volume.material(cell: vec3<i32>) -> u32 {
    let b = cell - $self.volume.bounds_min();
    let n = vec3<i32>($self.box[3], $self.box[4], $self.box[5]);
    if (any(b < vec3<i32>(0)) || any(b >= n)) { return 0u; }
    let r = cell - $self.org();
    var node = u32($self.box[10]);
    for (var level = u32($self.box[9]); level >= 1u; level--) {
        let e = $self.nodes[8u * node + $self.digit(r, level)];
        if (level == 1u) { return e; }
        if (e == 0u) { return 0u; }
        node = e - 1u;
    }
    return 0u;
}
fn $self.volume.empty(lo: vec3<i32>, hi: vec3<i32>) -> bool {
    let levels = u32($self.box[9]);
    if (levels == 0u) { return true; }
    // Each entry: the child's lowest cell, and its node and level packed (node * 32 + level).
    var stack: array<vec4<i32>, 256>;
    var sp = 1u;
    stack[0] = vec4<i32>($self.org(), i32((u32($self.box[10]) << 5u) | levels));
    while (sp > 0u) {
        sp = sp - 1u;
        let top = stack[sp];
        let node = u32(top.w) >> 5u;
        let level = u32(top.w) & 31u;
        let side = 1 << (level - 1u);
        for (var d = 0u; d < 8u; d++) {
            let e = $self.nodes[8u * node + d];
            if (e == 0u) { continue; }
            let at = top.xyz + vec3<i32>(i32(d & 1u), i32((d >> 1u) & 1u), i32(d >> 2u)) * side;
            if (any(at >= hi) || any(at + vec3<i32>(side) <= lo)) { continue; }
            if (level == 1u) { return false; }
            if (sp >= 256u) { return false; }
            stack[sp] = vec4<i32>(at, i32(((e - 1u) << 5u) | (level - 1u)));
            sp = sp + 1u;
        }
    }
    return true;
}
",
);
impl Layout for Dag {
    type By = world_changes::Value;
    fn apply(&mut self, cell: [i32; 3], material: u16) {
        let old = self.cells.get(&cell).copied().unwrap_or(0);
        if old == material {
            return;
        }
        world_changes::put(&mut self.cells, cell, material);
        if (old == 0) != (material == 0) {
            self.counts.count(cell, old == 0);
        }
        self.afresh = self.afresh || self.levels == 0 || !self.set(cell, material);
    }
    fn settle(&mut self, _: &Self::By) {
        let unused = 2 * self.free.len() > self.level.len();
        if std::mem::take(&mut self.afresh) || self.cells.is_empty() || unused {
            return self.rebuild();
        }
        (self.min, self.size) = self.counts.bounds();
    }
    fn words(&self) -> Vec<Vec<u32>> {
        let s = self;
        let head = [s.min, s.size, s.org].concat().into_iter().map(|v| v as u32);
        let mut head: Vec<u32> = head.collect();
        head.extend([s.levels, s.root, 0]);
        vec![head, s.nodes.clone()]
    }
}

/// The nodes and a count of the updates that changed them.
pub type Node = Kept<Dag>;

/// Its volume, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn volume(node: &Node) -> Arc<Dag> {
    node.volume()
}

pub fn component() -> Component {
    // It accepts only worlds spanning less than it holds.
    kept::component::<Dag>(
        "An octree whose equal subtrees are stored once (a directed acyclic graph).",
        world_changes::port("changes").asynchronous().within(world_changes::NEAR_2_29, &[]),
        voxel_volume::port("volume").offers("empty"),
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
            let mut t = Dag::default();
            t.cells.extend(cells.iter().copied());
            t.rebuild();
            t
        };
        let ends = voxel_volume::agree::holds_the_ends_of_its_region;
        ends(&component(), world_changes::of_cells, made);
    }

    fn next(s: &mut u64) -> u32 {
        *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (*s >> 33) as u32
    }

    /// After random batches of cells set and cleared, in boxes across zero that widen as it
    /// goes (the root growing, now and then by far cells), the nodes kept by the changes answer
    /// every lookup, the bounds and `empty` as nodes made afresh; they are exactly as many as
    /// those made afresh at the same origin and root level (sharing kept: equal subtrees stored
    /// once, none unnamed kept in use); a change writes at most eight words per level of the
    /// root after it and per level it grew; and all is made afresh in few batches.
    #[test]
    fn kept_by_the_changes_as_made_afresh() {
        let mut s = 31u64;
        for round in 0..30 {
            let mut kept = Dag::default();
            let mut made = 0;
            for batch in 0..40 {
                let mut r = |m: i32| (next(&mut s) % (2 * m as u32 + 1)) as i32 - m;
                let reach = 2 + batch / 2 + round / 3;
                let mut changes = vec![];
                for _ in 0..r(10) + 10 {
                    let far = r(30) == 30;
                    let cell = [0; 3].map(|_| if far { r(1 << 12) } else { r(reach) });
                    // Few materials, so that equal subtrees are common.
                    let material = if r(2) < 0 { 0 } else { 1 + (r(1) == 1) as u16 };
                    changes.push(world_changes::Change { cell, material });
                }
                for ch in &changes {
                    let (before, levels, made_before) = (kept.touched, kept.levels, kept.made);
                    kept.apply(ch.cell, ch.material);
                    kept.settle(&Default::default());
                    if kept.made == made_before {
                        let bound = 8 * (2 * kept.levels - levels) as u64;
                        let written = kept.touched - before;
                        assert!(written <= bound, "round {round}: {written} > {bound}");
                    }
                }
                made = kept.made;
                let mut fresh = Dag { cells: kept.cells.clone(), ..Dag::default() };
                fresh.rebuild();
                assert_eq!(kept.bounds(), fresh.bounds(), "round {round}");
                if kept.levels > 0 {
                    let mut same = Dag { cells: kept.cells.clone(), ..Dag::default() };
                    same.made_at(kept.org, kept.levels);
                    let live = kept.level.len() - kept.free.len();
                    assert_eq!(live, same.level.len(), "round {round} batch {batch}");
                    assert_eq!(kept.table.len(), live, "round {round}");
                }
                let (lo, hi) = fresh.bounds();
                for z in lo[2] - 1..=hi[2] {
                    for y in lo[1] - 1..=hi[1] {
                        for x in (lo[0] - 1..=hi[0]).take(64) {
                            let m = fresh.material([x, y, z]);
                            assert_eq!(kept.material([x, y, z]), m, "round {round}");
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
