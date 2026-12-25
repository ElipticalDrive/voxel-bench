//! An octree whose equal subtrees are stored once (a directed acyclic graph), kept by the
//! changes alone (HashDAG, Careil et al. 2020), as the storages of such structures share it. The
//! root is a cube of 2^L cells a side from its lowest cell (its origin) holding the bounds. A
//! node is eight words, its children in order of digit (z, y, x bits): of a node of level >= 2,
//! an entry `((node + 1) << S::BITS) | m` (0: an empty cube), m the turn ([`Sharing::turned`])
//! taking the child's stored contents to the actual ones; of level 1, what is shared of the
//! cell's material ([`Sharing::leaf`]: all of it, or less for a storage keeping the rest beside
//! the structure, by the cells' ranks: [`Dag::rank`]). Of the turns of a content the least is
//! stored, once however many cubes of its level have it in some turn; the root is stored as it
//! is.
//!
//! A change copies the path from the root to its cell, each node of it looked up in a kept
//! table of the nodes by level and contents and stored only where no equal node is; each node
//! counts the entries naming it, and one named by none is freed (its children counted down in
//! turn) and reused. A cell outside the root grows it a level at a time towards the cell. All
//! is made afresh (the origin the bounds' lowest cell, the root the smallest cube holding them)
//! when the root would pass 2^30 cells a side, when no cell is left, or when unused nodes reach
//! half of all.
use std::{collections::HashMap, marker::PhantomData};

use super::{
    VoxelVolume,
    kept::{Changes, Extent, Layout},
    octants::digit,
};

/// How the contents of a node may be turned into others stored as one.
pub trait Sharing: Clone + Default + Send + Sync + 'static {
    /// The changes the structure is kept by (its storage's input).
    type By: Changes + Default;
    /// Bits of an entry below its node plus one: the turn (`1 << BITS` turns).
    const BITS: u32;
    /// The contents `words` of a node of `level` turned by `m` (turning twice by `m` gives
    /// them back; turn 0 leaves them).
    fn turned(words: &[u32; 8], m: u32, level: u32) -> [u32; 8];
    /// Whether each node counts the solid cells below it, for [`Dag::rank`] (`BITS` 0 only: a
    /// turned node's cells are in another order).
    const COUNTED: bool = false;
    /// What a node of level 1 holds of a cell of `material` (0 for 0 alone).
    fn leaf(material: u16) -> u32 {
        material as u32
    }
}

/// A cell's offset and material.
type Held = ([i32; 3], u16);

/// The nodes by level and contents: each one's node plus one.
type Table = HashMap<(u32, [u32; 8]), u32>;

#[derive(Clone, Default)]
pub struct Dag<S> {
    /// Every non-empty cell (what the nodes are made from).
    pub cells: HashMap<[i32; 3], u16>,
    /// The bounds of the cells: lowest cell and cells a side (none: zero).
    min: [i32; 3],
    size: [i32; 3],
    /// The root's lowest cell.
    org: [i32; 3],
    /// The root's level (0: no cells, no nodes).
    levels: u32,
    /// Eight words per node.
    pub nodes: Vec<u32>,
    /// The root node.
    pub root: u32,
    /// Per node, its level (0: free).
    level: Vec<u32>,
    /// Per node, the entries naming it (the root's own counted once).
    refs: Vec<u32>,
    /// Per node, the solid cells below it (none kept unless [`Sharing::COUNTED`]).
    solid: Vec<u32>,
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
    sharing: PhantomData<S>,
}

/// The stored contents of a node of `level` holding `words` and the turn taking them back to
/// `words`: the least of their turns, or (`top`) themselves.
fn least<S: Sharing>(words: [u32; 8], level: u32, top: bool) -> ([u32; 8], u32) {
    let (mut best, mut m) = (words, 0);
    for k in (1..1 << S::BITS).filter(|_| !top) {
        let w = S::turned(&words, k, level);
        if w < best {
            (best, m) = (w, k);
        }
    }
    (best, m)
}

/// The entry for the cube of `level` holding `cells` (offsets), shared with an equal stored
/// node of the same level (`seen`), or 0 if it holds none; new nodes go to `nodes`.
fn build<S: Sharing>(
    cells: &[Held],
    level: u32,
    nodes: &mut Vec<u32>,
    seen: &mut Table,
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
            group.first().map_or(0, |c| S::leaf(c.1))
        } else {
            build::<S>(group, level - 1, nodes, seen, false)
        };
    }
    let (best, m) = least::<S>(words, level, top);
    let n = *seen.entry((level, best)).or_insert_with(|| {
        nodes.extend(best);
        (nodes.len() / 8) as u32
    });
    (n << S::BITS) | m
}

impl<S: Sharing> Dag<S> {
    /// The nodes made afresh from `cells`.
    pub fn of(cells: &[Held]) -> Self {
        let mut t = Self::default();
        t.cells.extend(cells.iter().copied());
        t.rebuild();
        t
    }

    /// The node an entry names.
    fn node(e: u32) -> usize {
        (e >> S::BITS) as usize - 1
    }

    /// Times all were made afresh.
    pub fn made(&self) -> u64 {
        self.made
    }

    /// Whether the nodes wait to be made afresh when the batch settles: until then only `cells`
    /// holds its changes.
    pub fn pending(&self) -> bool {
        self.afresh
    }

    /// The solid cells before `cell` in the structure's order (depth first, by digit), where it is
    /// solid; for a counted sharing, the nodes not [`Dag::pending`]. A root grown keeps the
    /// order: the cells it held stay within one child.
    pub fn rank(&self, cell: [i32; 3]) -> Option<usize> {
        debug_assert!(S::COUNTED && !self.afresh);
        let r = [0, 1, 2].map(|a| cell[a] as i64 - self.org[a] as i64);
        if r.iter().any(|&v| v < 0 || v >= 1 << self.levels) {
            return None;
        }
        let r = r.map(|v| v as i32);
        let (mut node, mut before) = (self.root as usize, 0);
        for level in (1..=self.levels).rev() {
            let (words, d) = (self.stored(node), digit(r, level));
            before += self.solid_in(&words[..d], level) as usize;
            match words[d] {
                0 => return None,
                _ if level == 1 => return Some(before),
                e => node = Self::node(e),
            }
        }
        None
    }

    /// The solid cells below `words`, of a node of `level`, its children counted.
    fn solid_in(&self, words: &[u32], level: u32) -> u32 {
        const { assert!(!S::COUNTED || S::BITS == 0) };
        let set = words.iter().filter(|&&w| w != 0);
        set.map(|&w| if level == 1 { 1 } else { self.solid[Self::node(w)] }).sum()
    }

    /// The nodes made afresh from the cells, the origin and root given (`levels` >= 1, the
    /// cells within).
    fn made_at(&mut self, org: [i32; 3], levels: u32) {
        let cells: Vec<Held> =
            self.cells.iter().map(|(c, &m)| ([0, 1, 2].map(|a| c[a] - org[a]), m)).collect();
        let (mut nodes, mut table) = (vec![], Table::new());
        let root = build::<S>(&cells, levels, &mut nodes, &mut table, true);
        let n = nodes.len() / 8;
        let (mut level, mut refs) = (vec![0; n], vec![0; n]);
        for (&(l, words), &e) in &table {
            level[e as usize - 1] = l;
            if l >= 2 {
                words.iter().filter(|&&w| w != 0).for_each(|&w| refs[Self::node(w)] += 1);
            }
        }
        let root = Self::node(root);
        refs[root] += 1;
        (self.org, self.levels, self.nodes, self.root) = (org, levels, nodes, root as u32);
        (self.level, self.refs, self.table, self.free) = (level, refs, table, vec![]);
        self.solid.clear();
        if S::COUNTED {
            // Each node lies after its children.
            for i in 0..n {
                let solid = self.solid_in(&self.stored(i), self.level[i]);
                self.solid.push(solid);
            }
        }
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
            self.solid.clear();
            return;
        }
        let mut levels = 1;
        while (0..3).any(|a| self.size[a] as i64 > 1 << levels) {
            levels += 1;
        }
        self.made_at(self.min, levels);
    }

    /// The entry for a cube of `level` holding `words`, counted once more: the stored node
    /// where it is, else one stored now (naming its children once more); 0 for no contents.
    /// The root (`top`) is stored as it is.
    fn intern(&mut self, level: u32, words: [u32; 8], top: bool) -> u32 {
        if words == [0; 8] {
            return 0;
        }
        let (words, m) = least::<S>(words, level, top);
        if let Some(&e) = self.table.get(&(level, words)) {
            self.refs[e as usize - 1] += 1;
            return (e << S::BITS) | m;
        }
        if level >= 2 {
            words.iter().filter(|&&w| w != 0).for_each(|&w| self.refs[Self::node(w)] += 1);
        }
        let n = self.free.pop().map(|n| n as usize).unwrap_or_else(|| {
            self.nodes.extend([0; 8]);
            self.level.push(0);
            self.refs.push(0);
            self.level.len() - 1
        });
        self.nodes[8 * n..8 * n + 8].copy_from_slice(&words);
        if S::COUNTED {
            self.solid.resize(self.level.len(), 0);
            self.solid[n] = self.solid_in(&words, level);
        }
        (self.level[n], self.refs[n]) = (level, 1);
        self.touched += 8;
        self.table.insert((level, words), n as u32 + 1);
        ((n as u32 + 1) << S::BITS) | m
    }

    /// The entry `e` counted once less: a node named by none leaves the table and is freed,
    /// its children counted down in turn.
    fn release(&mut self, e: u32) {
        let mut gone = vec![e];
        while let Some(e) = gone.pop() {
            if e == 0 {
                continue;
            }
            let n = Self::node(e);
            self.refs[n] -= 1;
            if self.refs[n] > 0 {
                continue;
            }
            let words = self.stored(n);
            let level = std::mem::take(&mut self.level[n]);
            self.table.remove(&(level, words));
            self.free.push(n as u32);
            if level >= 2 {
                gone.extend(words);
            }
        }
    }

    fn stored(&self, n: usize) -> [u32; 8] {
        self.nodes[8 * n..8 * n + 8].try_into().unwrap()
    }

    /// The actual contents of the cube of `level` that the entry `e` names.
    fn contents(&self, e: u32, level: u32) -> [u32; 8] {
        if e == 0 {
            return [0; 8];
        }
        S::turned(&self.stored(Self::node(e)), e & ((1 << S::BITS) - 1), level)
    }

    /// The entry of the cube of `level` that `e` was, with the offset `c` holding `m`, counted
    /// once (`e` itself unchanged in count).
    fn put(&mut self, e: u32, level: u32, c: [i32; 3], m: u16, top: bool) -> u32 {
        let mut words = self.contents(e, level);
        let d = digit(c, level);
        if level == 1 {
            words[d] = S::leaf(m);
            return self.intern(level, words, top);
        }
        let child = self.put(words[d], level - 1, c, m, false);
        words[d] = child;
        let made = self.intern(level, words, top);
        self.release(child);
        made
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
            let old = (self.root + 1) << S::BITS;
            let mut words = [0; 8];
            words[o] = self.intern(self.levels, self.stored(self.root as usize), false);
            self.levels += 1;
            let root = self.intern(self.levels, words, true);
            self.release(words[o]);
            self.release(old);
            self.root = Self::node(root) as u32;
        }
        let c = [0, 1, 2].map(|a| cell[a] - self.org[a]);
        let old = (self.root + 1) << S::BITS;
        let root = self.put(old, self.levels, c, m, true);
        self.release(old);
        if root == 0 {
            return false;
        }
        self.root = Self::node(root) as u32;
        true
    }
}

impl<S: Sharing> VoxelVolume for Dag<S> {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        (self.min, [0, 1, 2].map(|a| self.min[a] + self.size[a]))
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        if super::within(cell, self.min, self.size).is_none() {
            return 0;
        }
        let r = [0, 1, 2].map(|a| cell[a] - self.org[a]);
        let (mut node, mut turn) = (self.root as usize, 0);
        for level in (1..=self.levels).rev() {
            let e = self.nodes[8 * node + (digit(r, level) ^ turn)];
            if level == 1 {
                return e as u16;
            }
            if e == 0 {
                return 0;
            }
            turn ^= (e & ((1 << S::BITS) - 1)) as usize;
            node = Self::node(e);
        }
        0
    }
    /// Every child the box meets that is set is empty, going down into the set ones.
    fn empty(&self, lo: [i32; 3], hi: [i32; 3]) -> bool {
        if self.levels == 0 {
            return true;
        }
        let mut stack = vec![(self.org, self.root as usize, self.levels, 0usize)];
        while let Some((org, node, level, turn)) = stack.pop() {
            let side = 1i64 << (level - 1);
            for d in 0..8 {
                let e = self.nodes[8 * node + (d ^ turn)];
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
                let turn = turn ^ (e & ((1 << S::BITS) - 1)) as usize;
                stack.push((at.map(|v| v as i32), Self::node(e), level - 1, turn));
            }
        }
        true
    }
}

impl<S: Sharing> Layout for Dag<S> {
    type By = S::By;
    fn apply(&mut self, cell: [i32; 3], material: u16) {
        let old = self.cells.get(&cell).copied().unwrap_or(0);
        if old == material {
            return;
        }
        if material == 0 {
            self.cells.remove(&cell);
        } else {
            self.cells.insert(cell, material);
        }
        if (old == 0) != (material == 0) {
            self.counts.count(cell, old == 0);
        }
        let kept = S::leaf(old) == S::leaf(material);
        self.afresh = self.afresh || self.levels == 0 || !(kept || self.set(cell, material));
    }
    fn settle(&mut self, _: &Self::By) {
        let unused = 2 * self.free.len() > self.level.len();
        if std::mem::take(&mut self.afresh) || self.cells.is_empty() || unused {
            return self.rebuild();
        }
        (self.min, self.size) = self.counts.bounds();
    }
    /// Min, size, origin, the root's level, the root node and a zero; the nodes.
    fn words(&self) -> Vec<Vec<u32>> {
        let s = self;
        let head = [s.min, s.size, s.org].concat().into_iter().map(|v| v as u32);
        let mut head: Vec<u32> = head.collect();
        head.extend([s.levels, s.root, 0]);
        vec![head, s.nodes.clone()]
    }
}

/// The volume's functions in WGSL from the words [`Dag::words`] gives, an entry's low `$bits`
/// bits its turn as a mask of the digit's bits (the child at digit d of a node turned by t is
/// stored at d ^ t, the turns of a path xored). Bindings: min, size, origin, the root's level
/// and the root node; the nodes.
macro_rules! dag_wgsl {
    ($bits:literal) => {
        concat!(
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
    var turn = 0u;
    for (var level = u32($self.box[9]); level >= 1u; level--) {
        let e = $self.nodes[8u * node + ($self.digit(r, level) ^ turn)];
        if (level == 1u) { return e; }
        if (e == 0u) { return 0u; }
        turn = turn ^ (e & ((1u << ",
            $bits,
            "u) - 1u));
        node = (e >> ",
            $bits,
            "u) - 1u;
    }
    return 0u;
}
fn $self.volume.empty(lo: vec3<i32>, hi: vec3<i32>) -> bool {
    let levels = u32($self.box[9]);
    if (levels == 0u) { return true; }
    // Each entry: the child's lowest cell, and its node and level packed (node * 32 + level);
    // beside it the turn of its contents.
    var stack: array<vec4<i32>, 256>;
    var turns: array<u32, 256>;
    var sp = 1u;
    turns[0] = 0u;
    stack[0] = vec4<i32>($self.org(), i32((u32($self.box[10]) << 5u) | levels));
    while (sp > 0u) {
        sp = sp - 1u;
        let turn = turns[sp];
        let top = stack[sp];
        let node = u32(top.w) >> 5u;
        let level = u32(top.w) & 31u;
        let side = 1 << (level - 1u);
        for (var d = 0u; d < 8u; d++) {
            let e = $self.nodes[8u * node + (d ^ turn)];
            if (e == 0u) { continue; }
            let at = top.xyz + vec3<i32>(i32(d & 1u), i32((d >> 1u) & 1u), i32(d >> 2u)) * side;
            if (any(at >= hi) || any(at + vec3<i32>(side) <= lo)) { continue; }
            if (level == 1u) { return false; }
            if (sp >= 256u) { return false; }
            stack[sp] = vec4<i32>(at, i32((((e >> ",
            $bits,
            "u) - 1u) << 5u) | (level - 1u)));
            turns[sp] = turn ^ (e & ((1u << ",
            $bits,
            "u) - 1u));
            sp = sp + 1u;
        }
    }
    return true;
}
"
        )
    };
}
pub(crate) use dag_wgsl;

/// After random batches of cells set and cleared, in boxes across zero that widen as it goes
/// (the root growing, now and then by far cells), the nodes kept by the changes answer every
/// lookup, the bounds and `empty` as nodes made afresh; they are exactly as many as those made
/// afresh at the same origin and root level (sharing kept: equal subtrees stored once, none
/// unnamed kept in use), and rank the cells as they do where counted; a change writes at most
/// eight words per level of the root after it and two nodes per level it grew; and all is made
/// afresh in few batches. Gives the most times made afresh in a round (of 40 batches) and the
/// most words a change wrote.
#[cfg(test)]
pub(crate) fn kept_as_made_afresh<S: Sharing>(seed: u64) -> (u64, u64) {
    let (mut s, mut most, mut wrote) = (seed, 0, 0);
    for round in 0..30 {
        let mut kept = Dag::<S>::default();
        for batch in 0..40 {
            let mut r = |m: i32| (mr_seeded::next(&mut s) % (2 * m as u32 + 1)) as i32 - m;
            let reach = 2 + batch / 2 + round / 3;
            let mut changes = vec![];
            for _ in 0..r(10) + 10 {
                let far = r(30) == 30;
                let cell = [0; 3].map(|_| if far { r(1 << 12) } else { r(reach) });
                // Few materials, so that equal subtrees are common.
                let material = if r(2) < 0 { 0 } else { 1 + (r(1) == 1) as u16 };
                changes.push((cell, material));
            }
            for &(cell, material) in &changes {
                let (before, levels, made_before) = (kept.touched, kept.levels, kept.made);
                kept.apply(cell, material);
                kept.settle(&Default::default());
                if kept.made == made_before {
                    let bound = 8 * (kept.levels + 2 * (kept.levels - levels)) as u64;
                    let written = kept.touched - before;
                    assert!(written <= bound, "round {round}: {written} > {bound}");
                    wrote = wrote.max(written);
                }
            }
            let mut fresh = Dag::<S> { cells: kept.cells.clone(), ..Dag::default() };
            fresh.rebuild();
            assert_eq!(kept.bounds(), fresh.bounds(), "round {round}");
            if kept.levels > 0 {
                let mut same = Dag::<S> { cells: kept.cells.clone(), ..Dag::default() };
                same.made_at(kept.org, kept.levels);
                let live = kept.level.len() - kept.free.len();
                assert_eq!(live, same.level.len(), "round {round} batch {batch}");
                assert_eq!(kept.table.len(), live, "round {round}");
                if S::COUNTED {
                    for &c in kept.cells.keys() {
                        assert_eq!(kept.rank(c), same.rank(c), "round {round} batch {batch}");
                    }
                }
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
        most = most.max(kept.made);
    }
    (most, wrote)
}
