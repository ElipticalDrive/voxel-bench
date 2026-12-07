//! A storage keeping the world's top surface with max-height mipmaps: every (x, z) column of the
//! world becomes one solid column from its lowest to its highest non-empty cell, of the highest
//! cell's material, given as a heightfield and as the voxel volume it fills; above the columns
//! a pyramid: level l holds per aligned square of 2^l columns a side (x and z shifted right by
//! l) the lowest bottom and the highest top of its columns, up to the level of at most 2
//! squares a side. The volume offers its type's `empty` from the pyramid: from the top level
//! down, every square the box meets lies wholly above or below the box's heights at some level
//! (level 0 is the columns themselves, exact), or the box meets more than 64 squares there and
//! the answer is "cannot say". Overhangs and holes are filled: a world without them is kept
//! exactly.
//!
//! The columns are kept by the changes: a batch remakes the columns it changed and, level by
//! level, the squares above them; all is made afresh only when the box of the columns changes.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::edges::{
    heightfield::{self, Column, Heightfield},
    voxel_volume::{self, VoxelVolume, kept::Extent},
    world_changes,
};
use mr_core::{Access, Component, Declare, Domain, DynNode, FnDecl, Func, InPort, Io, Out, OutPort, Read, Write};

/// The most squares a box is asked of at one level.
const MOST: i64 = 64;

/// One level of the pyramid: its lowest square (a column's x and z shifted right by the
/// level), squares a side, and its first square in `heights`.
#[derive(Clone, Copy)]
struct Level {
    lo: [i32; 2],
    size: [i32; 2],
    first: usize,
}

/// The columns over a dense (x, z) box, and their pyramid.
#[derive(Clone, Default)]
pub struct Mips {
    min: [i32; 2],
    size: [i32; 2],
    columns: Vec<Option<Column>>,
    /// Lowest bottom and highest top + 1 of all columns.
    ys: [i32; 2],
    levels: Vec<Level>,
    /// Per square of every level: its lowest bottom and highest top (no column: `i32::MAX`,
    /// `i32::MIN`).
    heights: Vec<[i32; 2]>,
    /// Squares remade by changes without making all afresh.
    remade: u64,
    /// Times all was made afresh.
    made: u64,
}

/// The column of a (x, z)'s non-empty cells (some) by height.
fn column(ys: &BTreeMap<i32, u16>) -> Column {
    let (&bottom, _) = ys.first_key_value().unwrap();
    let (&top, &material) = ys.last_key_value().unwrap();
    Column { bottom, top, material }
}

impl Mips {
    /// Made from the non-empty cells per (x, z).
    fn from_cells(cells: &BTreeMap<[i32; 2], BTreeMap<i32, u16>>) -> Mips {
        let mut s = Mips { made: 1, ..Mips::default() };
        let Some(x0) = cells.keys().map(|k| k[0]).min() else { return s };
        let x1 = cells.keys().map(|k| k[0]).max().unwrap();
        let z0 = cells.keys().map(|k| k[1]).min().unwrap();
        let z1 = cells.keys().map(|k| k[1]).max().unwrap();
        s.min = [x0, z0];
        s.size = [x1 - x0 + 1, z1 - z0 + 1];
        s.columns = vec![None; (s.size[0] * s.size[1]) as usize];
        s.ys = [i32::MAX, i32::MIN];
        for l in 0.. {
            let (lo, hi) = ([x0 >> l, z0 >> l], [x1 >> l, z1 >> l]);
            let size = [hi[0] - lo[0] + 1, hi[1] - lo[1] + 1];
            let first = s.heights.len();
            s.levels.push(Level { lo, size, first });
            s.heights.resize(first + (size[0] * size[1]) as usize, [i32::MAX, i32::MIN]);
            if size.iter().all(|&n| n <= 2) {
                break;
            }
        }
        for (k, ys) in cells {
            let Column { bottom, top, material } = column(ys);
            s.ys = [s.ys[0].min(bottom), s.ys[1].max(top + 1)];
            s.columns[((k[1] - z0) * s.size[0] + k[0] - x0) as usize] = Some(Column { bottom, top, material });
            for (l, level) in s.levels.iter().enumerate() {
                let q = [(k[0] >> l) - level.lo[0], (k[1] >> l) - level.lo[1]];
                let h = &mut s.heights[level.first + (q[1] * level.size[0] + q[0]) as usize];
                *h = [h[0].min(bottom), h[1].max(top)];
            }
        }
        s
    }
}

impl Mips {
    /// The columns at `keys` (some changed) remade from the cells, and every square above
    /// them; false (nothing done) if the cells no longer span this box (`ends`: their lowest
    /// and highest (x, _, z)).
    fn patch(
        &mut self,
        cells: &BTreeMap<[i32; 2], BTreeMap<i32, u16>>,
        ends: Option<([i32; 3], [i32; 3])>,
        keys: &BTreeSet<[i32; 2]>,
    ) -> bool {
        let Some((lo, hi)) = ends else { return false };
        let size = [hi[0] - lo[0] + 1, hi[2] - lo[2] + 1];
        if self.levels.is_empty() || self.min != [lo[0], lo[2]] || self.size != size {
            return false;
        }
        // A key outside the box was cleared there and held nothing.
        let inside = |k: &&[i32; 2]| (0..2).all(|a| (0..self.size[a]).contains(&(k[a] - self.min[a])));
        let keys: BTreeSet<[i32; 2]> = keys.iter().filter(inside).copied().collect();
        for k in &keys {
            let column = cells.get(k).map(column);
            let i = ((k[1] - self.min[1]) * self.size[0] + k[0] - self.min[0]) as usize;
            self.columns[i] = column;
            self.heights[self.levels[0].first + i] = column.map_or([i32::MAX, i32::MIN], |c| [c.bottom, c.top]);
            self.remade += 1;
        }
        let mut squares = keys;
        for l in 1..self.levels.len() {
            squares = squares.iter().map(|q| [q[0] >> 1, q[1] >> 1]).collect();
            let (below, level) = (self.levels[l - 1], self.levels[l]);
            for q in &squares {
                let mut h = [i32::MAX, i32::MIN];
                for d in [[0, 0], [1, 0], [0, 1], [1, 1]] {
                    let c = [2 * q[0] + d[0] - below.lo[0], 2 * q[1] + d[1] - below.lo[1]];
                    if (0..2).all(|a| (0..below.size[a]).contains(&c[a])) {
                        let g = self.heights[below.first + (c[1] * below.size[0] + c[0]) as usize];
                        h = [h[0].min(g[0]), h[1].max(g[1])];
                    }
                }
                let i = level.first + ((q[1] - level.lo[1]) * level.size[0] + q[0] - level.lo[0]) as usize;
                self.heights[i] = h;
                self.remade += 1;
            }
        }
        let top = self.levels[self.levels.len() - 1].first;
        let ys = self.heights[top..].iter().fold([i32::MAX, i32::MIN], |a, h| {
            [a[0].min(h[0]), a[1].max(h[1])]
        });
        self.ys = [ys[0], ys[1] + 1];
        true
    }

    /// The words of its code's bindings ([`DynNode::words`]).
    fn words(&self) -> Vec<Vec<u32>> {
        let s = self;
        let mut head = vec![s.min[0], s.min[1], s.size[0], s.size[1], s.ys[0], s.ys[1], s.levels.len() as i32, 0];
        for l in &s.levels {
            head.extend([l.lo[0], l.lo[1], l.size[0], l.size[1], l.first as i32, 0, 0, 0]);
        }
        let columns = s
            .columns
            .iter()
            .flat_map(|c| c.map_or([0; 3], |c| [c.bottom as u32, c.top as u32, c.material as u32]))
            .collect();
        let mut heights: Vec<u32> = s.heights.iter().flat_map(|h| h.map(|v| v as u32)).collect();
        if heights.is_empty() {
            heights.push(0);
        }
        vec![head.into_iter().map(|v| v as u32).collect(), columns, heights]
    }
}

/// The non-empty cells per (x, z) by height, the extent of their (x, _, z) and the columns
/// kept by a batch of changes; false if it was empty.
fn update(
    cells: &mut BTreeMap<[i32; 2], BTreeMap<i32, u16>>,
    extent: &mut Extent,
    mips: &mut Arc<Mips>,
    changes: &[world_changes::Change],
) -> bool {
    if changes.is_empty() {
        return false;
    }
    let mut keys = BTreeSet::new();
    for c in changes {
        let key = [c.cell[0], c.cell[2]];
        keys.insert(key);
        let had = cells.contains_key(&key);
        if c.material == 0 {
            if let Some(ys) = cells.get_mut(&key) {
                ys.remove(&c.cell[1]);
                if ys.is_empty() {
                    cells.remove(&key);
                }
            }
        } else {
            cells.entry(key).or_default().insert(c.cell[1], c.material);
        }
        if had != cells.contains_key(&key) {
            extent.count([key[0], 0, key[1]], !had);
        }
    }
    let m = Arc::make_mut(mips);
    if !m.patch(cells, extent.ends(), &keys) {
        let made = m.made;
        *m = Mips::from_cells(cells);
        m.made += made;
    }
    true
}

impl Heightfield for Mips {
    fn bounds(&self) -> ([i32; 2], [i32; 2]) {
        (self.min, [self.min[0] + self.size[0], self.min[1] + self.size[1]])
    }
    fn column(&self, x: i32, z: i32) -> Option<Column> {
        let (lx, lz) = (x.wrapping_sub(self.min[0]), z.wrapping_sub(self.min[1]));
        if lx < 0 || lz < 0 || lx >= self.size[0] || lz >= self.size[1] {
            return None;
        }
        self.columns[(lz * self.size[0] + lx) as usize]
    }
}

impl VoxelVolume for Mips {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        let (lo, hi) = Heightfield::bounds(self);
        ([lo[0], self.ys[0], lo[1]], [hi[0], self.ys[1], hi[1]])
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        match self.column(cell[0], cell[2]) {
            Some(c) if (c.bottom..=c.top).contains(&cell[1]) => c.material,
            _ => 0,
        }
    }
    /// The squares the box meets all lie above or below its heights at some level.
    fn empty(&self, lo: [i32; 3], hi: [i32; 3]) -> bool {
        let (blo, bhi) = VoxelVolume::bounds(self);
        let (a, b) = ([0, 1, 2].map(|i| lo[i].max(blo[i])), [0, 1, 2].map(|i| hi[i].min(bhi[i])));
        if (0..3).any(|i| b[i] <= a[i]) {
            return true;
        }
        for (l, level) in self.levels.iter().enumerate().rev() {
            let p = [(a[0] >> l) - level.lo[0], (a[2] >> l) - level.lo[1]];
            let q = [((b[0] - 1) >> l) - level.lo[0], ((b[2] - 1) >> l) - level.lo[1]];
            if (q[0] - p[0] + 1) as i64 * (q[1] - p[1] + 1) as i64 > MOST {
                return false;
            }
            let clear = |x: i32, z: i32| {
                let h = self.heights[level.first + (z * level.size[0] + x) as usize];
                h[1] < a[1] || h[0] >= b[1]
            };
            if (p[1]..=q[1]).all(|z| (p[0]..=q[0]).all(|x| clear(x, z))) {
                return true;
            }
        }
        false
    }
}

/// The heightfield's and the filled volume's functions in WGSL from the words [`Node::words`]
/// gives. Bindings: the header (min x, min z, size x, size z, lowest bottom, highest top + 1,
/// the number of levels, a spare word, then per level its lowest square x and z, squares a
/// side x and z, its first square and three spare words); per column (x fastest) its bottom,
/// top and material (0: none); per square its lowest bottom and highest top.
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.head: array<i32>;
@group(0) @binding($bind.1) var<storage, read_write> $self.columns: array<u32>;
@group(0) @binding($bind.2) var<storage, read_write> $self.heights: array<i32>;
fn $self.heightfield.bounds_min() -> vec2<i32> {
    return vec2<i32>($self.head[0], $self.head[1]);
}
fn $self.heightfield.bounds_max() -> vec2<i32> {
    return vec2<i32>($self.head[0] + $self.head[2], $self.head[1] + $self.head[3]);
}
fn $self.heightfield.column(x: i32, z: i32) -> Column {
    let l = vec2<i32>(x, z) - $self.heightfield.bounds_min();
    if (any(l < vec2<i32>(0)) || l.x >= $self.head[2] || l.y >= $self.head[3]) { return Column(0, 0, 0u); }
    let k = 3u * u32(l.y * $self.head[2] + l.x);
    return Column(i32($self.columns[k]), i32($self.columns[k + 1u]), $self.columns[k + 2u]);
}
fn $self.filled.bounds_min() -> vec3<i32> {
    return vec3<i32>($self.head[0], $self.head[4], $self.head[1]);
}
fn $self.filled.bounds_max() -> vec3<i32> {
    return vec3<i32>($self.head[0] + $self.head[2], $self.head[5], $self.head[1] + $self.head[3]);
}
fn $self.filled.material(cell: vec3<i32>) -> u32 {
    let c = $self.heightfield.column(cell.x, cell.z);
    if (c.material == 0u || cell.y < c.bottom || cell.y > c.top) { return 0u; }
    return c.material;
}
fn $self.filled.empty(lo: vec3<i32>, hi: vec3<i32>) -> bool {
    let a = max(lo, $self.filled.bounds_min());
    let b = min(hi, $self.filled.bounds_max());
    if (any(b <= a)) { return true; }
    for (var l = $self.head[6] - 1; l >= 0; l--) {
        let k = 8 + 8 * l;
        let llo = vec2<i32>($self.head[k], $self.head[k + 1]);
        let sx = $self.head[k + 2];
        let first = $self.head[k + 4];
        let s = u32(l);
        let p = (vec2<i32>(a.x, a.z) >> vec2<u32>(s)) - llo;
        let q = (vec2<i32>(b.x - 1, b.z - 1) >> vec2<u32>(s)) - llo;
        if ((q.x - p.x + 1) * (q.y - p.y + 1) > 64) { return false; }
        var clear = true;
        for (var z = p.y; z <= q.y && clear; z++) {
            for (var x = p.x; x <= q.x; x++) {
                let i = 2 * (first + z * sx + x);
                if (!($self.heights[i + 1] < a.y || $self.heights[i] >= b.y)) { clear = false; break; }
            }
        }
        if (clear) { return true; }
    }
    return false;
}
";

pub struct Node {
    /// Its ports and functions.
    p: Ports,
    /// Non-empty cells per (x, z), by height.
    cells: BTreeMap<[i32; 2], BTreeMap<i32, u16>>,
    /// The extent of the cells' (x, _, z).
    extent: Extent,
    mips: Arc<Mips>,
    /// How many times the columns were changed.
    version: u64,
}

/// Its heightfield, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn heightfield(node: &Node) -> Arc<Mips> {
    node.mips.clone()
}

/// Its volume, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn filled(node: &Node) -> Arc<Mips> {
    node.mips.clone()
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        let p = self.p;
        if f == p.update {
            let changes: &world_changes::Value = io.read(p.changes);
            if update(&mut self.cells, &mut self.extent, &mut self.mips, changes) {
                self.version += 1;
            }
        } else if f == p.heightfield_fn {
            heightfield::give(io, p.heightfield.index(), heightfield(self))
        } else if f == p.filled_fn {
            voxel_volume::give(io, p.filled.index(), filled(self))
        }
    }
    fn words_version(&self) -> u64 {
        self.version
    }
    fn words(&self) -> Vec<Vec<u32>> {
        self.mips.words()
    }
}

/// Its ports and functions, declared once: what its facts and its code name them by.
#[derive(Clone, Copy)]
struct Ports {
    changes: InPort,
    heightfield: OutPort,
    filled: OutPort,
    update: Func,
    heightfield_fn: Func,
    filled_fn: Func,
}

impl Ports {
    fn declare(d: &mut Declare) -> Ports {
        let changes = d.input(world_changes::port("changes").asynchronous());
        let heightfield = d.output(heightfield::port("heightfield"));
        let filled = d.output(voxel_volume::port("filled").offers("empty"));
        let open = |name, port: OutPort| FnDecl {
            reads: vec![Read::State],
            writes: vec![port.write(Out::Callable)],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new(name, Domain::Open)
        };
        Ports {
            changes,
            heightfield,
            filled,
            update: d.function(FnDecl {
                reads: vec![changes.read(Access::AtAny), Read::State],
                writes: vec![Write::State],
                pure: true,
                apis: vec!["scalar"],
                ..FnDecl::new("update", Domain::Once)
            }),
            heightfield_fn: d.function(open("heightfield", heightfield)),
            filled_fn: d.function(open("filled", filled)),
        }
    }
}

pub fn component() -> Component {
    Component {
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{heightfield, filled}"))],
        meta: &[("is", "technique")],
        ..Component::declared(
            "The world's top surface with max-height mipmaps: one solid column per (x, z), and per square of 2^l columns their lowest bottom and highest top, answering whether a box is empty.",
            Ports::declare,
            |_, p| Box::new(Node { p, cells: BTreeMap::new(), extent: Extent::default(), mips: Arc::default(), version: 0 }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Over a few thousand random boxes on random surfaces, `empty` is never wrong (true only
    /// where every cell is empty), and says empty of most boxes the columns leave empty
    /// (the ones the columns alone decide: at least a box of one column).
    #[test]
    fn empty_is_never_wrong() {
        let mut s = 0x2545_f491_u32;
        let mut next = |n: i32| {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            (s % n as u32) as i32
        };
        let (mut said, mut truly) = (0, 0);
        for _ in 0..40 {
            let mut cells: BTreeMap<[i32; 2], BTreeMap<i32, u16>> = BTreeMap::new();
            let (ox, oz) = (next(64) - 32, next(64) - 32);
            for _ in 0..next(60) {
                let (x, z, y) = (ox + next(24), oz + next(24), next(20) - 6);
                cells.entry([x, z]).or_default().insert(y, 1 + next(5) as u16);
            }
            let m = Mips::from_cells(&cells);
            for _ in 0..200 {
                let lo = [ox + next(30) - 3, next(30) - 10, oz + next(30) - 3];
                let hi = [0, 1, 2].map(|i| lo[i] + 1 + next(if i == 1 { 8 } else { 12 }));
                let empty = (lo[2]..hi[2])
                    .all(|z| (lo[1]..hi[1]).all(|y| (lo[0]..hi[0]).all(|x| m.material([x, y, z]) == 0)));
                let says = m.empty(lo, hi);
                assert!(!says || empty, "box {lo:?}..{hi:?} said empty but holds a cell");
                said += says as u32;
                truly += empty as u32;
                if hi[0] - lo[0] == 1 && hi[2] - lo[2] == 1 {
                    assert_eq!(says, empty, "one column is decided exactly");
                }
            }
        }
        assert!(said * 10 >= truly * 7, "said {said} of {truly} empty boxes");
    }

    /// After random batches of cells set and cleared within a frame of four corner columns
    /// (now and then one beyond or a corner cleared, which moves the box), the columns kept
    /// by the changes give word for word the words of all made afresh; a batch not moving the
    /// box remakes at most its columns on every level, and all is made afresh only when the
    /// box moved.
    #[test]
    fn kept_by_the_changes_as_made_afresh() {
        let mut s = 43u64;
        for round in 0..30 {
            let (mut cells, mut extent) = (BTreeMap::new(), Extent::default());
            let mut mips: Arc<Mips> = Arc::default();
            let side = 8 + 2 * round;
            let mut moved = 0;
            let corners = [[0, 0], [side, 0], [0, side], [side, side]];
            let frame: Vec<_> =
                corners.iter().map(|c| world_changes::Change { cell: [c[0], 0, c[1]], material: 1 }).collect();
            update(&mut cells, &mut extent, &mut mips, &frame);
            for batch in 0..40 {
                let mut r = |n: i32| mr_testing::seeded::below(&mut s, n as u32) as i32;
                let mut changes = BTreeMap::new();
                for _ in 0..1 + r(12) {
                    let beyond = r(40) == 0;
                    let (x, z) = if beyond { (r(3 * side) - side, r(3 * side) - side) } else { (r(side + 1), r(side + 1)) };
                    let material = if r(3) == 0 { 0 } else { 1 + r(4) as u16 };
                    changes.insert([x, r(24) - 8, z], material);
                }
                let (box_before, made_before, remade_before) = (Heightfield::bounds(&*mips), mips.made, mips.remade);
                let levels = mips.levels.len() as u64;
                let changes: Vec<_> =
                    changes.into_iter().map(|(cell, material)| world_changes::Change { cell, material }).collect();
                update(&mut cells, &mut extent, &mut mips, &changes);
                let fresh = Mips::from_cells(&cells);
                assert_eq!(mips.words(), fresh.words(), "round {round} batch {batch}");
                if Heightfield::bounds(&*mips) == box_before && !cells.is_empty() {
                    assert_eq!(mips.made, made_before, "round {round} batch {batch}: made afresh");
                    let bound = changes.len() as u64 * levels;
                    assert!(mips.remade - remade_before <= bound, "round {round} batch {batch}");
                } else {
                    moved += 1;
                }
            }
            assert!(moved < 40, "round {round}: the box moved in every batch");
        }
    }
}
