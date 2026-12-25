//! A storage: one material per cell in a dense box laid anew around the non-empty cells when a
//! change falls outside it, and per
//! brick (an aligned cube, its side the knob `brick`) the number of its non-empty cells, by
//! which it offers its type's `empty` (is this whole box empty?) and states the side it
//! answers best at (`empty_side`).

use crate::edges::{
    voxel_volume::{
        self, VoxelVolume,
        kept::{self, Kept, Layout, Update},
    },
    the_world::geometry,
};
use mr_core::{Component, KnobDecl};

/// The knob `brick`'s default: the side of a brick, in cells.
const BRICK: f64 = 4.0;

#[derive(Clone)]
pub struct Grid {
    min: [i32; 3],
    size: [i32; 3],
    cells: Vec<u16>,
    /// The side of a brick as a shift (the side `1 << shift` cells); bricks are aligned to
    /// multiples of it.
    shift: u32,
    /// The bricks the box touches: the lowest brick's coordinates (a cell's divided by the
    /// side, rounded down) and how many a side.
    bmin: [i32; 3],
    bsize: [i32; 3],
    /// Per brick, row by row, its non-empty cells.
    bricks: Vec<u32>,
}

impl Default for Grid {
    fn default() -> Grid {
        Grid::empty(BRICK as i32)
    }
}

impl Grid {
    /// No cell, its bricks `side` cells a side (rounded down to a power of two, at least 1).
    fn empty(side: i32) -> Grid {
        let shift = side.max(1).ilog2();
        Grid { min: [0; 3], size: [0; 3], cells: vec![], shift, bmin: [0; 3], bsize: [0; 3], bricks: vec![] }
    }

    /// The grid from its first two bindings (min and size, the lowest brick and the bricks a
    /// side, the bricks' shift; one material per cell, perhaps with room to spare).
    fn of_words(header: &[u32], cells: Vec<u32>) -> Grid {
        let h: Vec<i32> = header.iter().map(|&w| w as i32).collect();
        let (min, size) = ([h[0], h[1], h[2]], [h[3], h[4], h[5]]);
        let mut cells: Vec<u16> = cells.into_iter().map(|w| w as u16).collect();
        cells.truncate((size[0] * size[1] * size[2]) as usize);
        let mut grid = Grid { min, size, cells, ..Grid::empty(1 << h[12]) };
        grid.count_bricks();
        grid
    }

    /// The bricks counted afresh from the cells.
    fn count_bricks(&mut self) {
        let (min, size) = (self.min, self.size);
        if self.cells.is_empty() {
            (self.bmin, self.bsize, self.bricks) = ([0; 3], [0; 3], vec![]);
            return;
        }
        let s = self.shift;
        self.bmin = min.map(|v| v >> s);
        self.bsize = [0, 1, 2].map(|a| ((min[a] + size[a] - 1) >> s) - self.bmin[a] + 1);
        let mut bricks = vec![0; (self.bsize[0] * self.bsize[1] * self.bsize[2]) as usize];
        for (cell, _) in self.solid() {
            bricks[self.brick(cell)] += 1;
        }
        self.bricks = bricks;
    }

    /// Every non-empty cell and its material.
    fn solid(&self) -> impl Iterator<Item = ([i32; 3], u16)> + '_ {
        let (min, size) = (self.min, self.size);
        self.cells.iter().enumerate().filter(|(_, m)| **m != 0).map(move |(i, &m)| {
            let i = i as i32;
            ([min[0] + i % size[0], min[1] + i / size[0] % size[1], min[2] + i / (size[0] * size[1])], m)
        })
    }

    /// The index of the brick holding `c`, a cell inside the box.
    fn brick(&self, c: [i32; 3]) -> usize {
        let b = [0, 1, 2].map(|a| (c[a] >> self.shift) - self.bmin[a]);
        ((b[2] * self.bsize[1] + b[1]) * self.bsize[0] + b[0]) as usize
    }

    fn index(&self, c: [i32; 3]) -> Option<usize> {
        let l = [c[0] - self.min[0], c[1] - self.min[1], c[2] - self.min[2]];
        (0..3).all(|a| l[a] >= 0 && l[a] < self.size[a]).then(|| ((l[2] * self.size[1] + l[1]) * self.size[0] + l[0]) as usize)
    }

    /// Where a cell from `lo` to `hi` (both included) is outside the box: the box laid anew,
    /// just holding those and the non-empty cells, which are copied.
    fn reach(&mut self, lo: [i32; 3], hi: [i32; 3]) {
        if self.index(lo).is_some() && self.index(hi).is_some() {
            return;
        }
        let (mut min, mut max) = (lo, hi.map(|v| v + 1));
        for (c, _) in self.solid() {
            min = [0, 1, 2].map(|a| min[a].min(c[a]));
            max = [0, 1, 2].map(|a| max[a].max(c[a] + 1));
        }
        let mut grown = Grid { min, size: [0, 1, 2].map(|a| max[a] - min[a]), ..Grid::empty(1 << self.shift) };
        grown.cells = vec![0; (grown.size[0] * grown.size[1] * grown.size[2]) as usize];
        for (cell, material) in self.solid() {
            let to = grown.index(cell).unwrap();
            grown.cells[to] = material;
        }
        grown.count_bricks();
        *self = grown;
    }
}

impl VoxelVolume for Grid {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        (self.min, [0, 1, 2].map(|a| self.min[a] + self.size[a]))
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        self.index(cell).map_or(0, |i| self.cells[i])
    }
    /// Every brick the box meets inside the bounds holds no non-empty cell.
    fn empty(&self, lo: [i32; 3], hi: [i32; 3]) -> bool {
        let (blo, bhi) = self.bounds();
        let (a, b) = ([0, 1, 2].map(|i| lo[i].max(blo[i])), [0, 1, 2].map(|i| hi[i].min(bhi[i])));
        if (0..3).any(|i| b[i] <= a[i]) {
            return true;
        }
        let (p, q) = (self.brick(a), [0, 1, 2].map(|i| ((b[i] - 1) >> self.shift) - (a[i] >> self.shift)));
        let (sx, sy) = (self.bsize[0] as usize, (self.bsize[0] * self.bsize[1]) as usize);
        (0..=q[2] as usize).all(|z| (0..=q[1] as usize).all(|y| (0..=q[0] as usize).all(|x| self.bricks[p + z * sy + y * sx + x] == 0)))
    }
    /// Its bricks' side.
    fn empty_side(&self) -> i32 {
        1 << self.shift
    }
}

/// The volume's functions and the update in WGSL. Bindings: min and size, the lowest brick
/// and the bricks a side, the bricks' shift; one material per cell (as `u32`); the box the update needs beyond
/// the grid's (min, max; empty when nothing fell outside), which [`Layout::grow`] reads; per
/// brick its non-empty cells.
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.box: array<i32, 13>;
@group(0) @binding($bind.1) var<storage, read_write> $self.cells: array<u32>;
@group(0) @binding($bind.2) var<storage, read_write> $self.need: array<atomic<i32>, 6>;
@group(0) @binding($bind.3) var<storage, read_write> $self.bricks: array<atomic<u32>>;
fn $self.brick(c: vec3<i32>) -> u32 {
    let b = (c >> vec3<u32>(u32($self.box[12]))) - vec3<i32>($self.box[6], $self.box[7], $self.box[8]);
    return u32((b.z * $self.box[10] + b.y) * $self.box[9] + b.x);
}
fn $self.update(i: u32, count: u32, screen: vec2<u32>, ch: Change) {
    let cell = vec3<i32>(ch.cx, ch.cy, ch.cz);
    let size = vec3<i32>($self.box[3], $self.box[4], $self.box[5]);
    let l = cell - $self.volume.bounds_min();
    if (any(l < vec3<i32>(0)) || any(l >= size)) {
        if (ch.material != 0u) {
            atomicMin(&$self.need[0], cell.x);
            atomicMin(&$self.need[1], cell.y);
            atomicMin(&$self.need[2], cell.z);
            atomicMax(&$self.need[3], cell.x + 1);
            atomicMax(&$self.need[4], cell.y + 1);
            atomicMax(&$self.need[5], cell.z + 1);
        }
        return;
    }
    let at = (l.z * size.y + l.y) * size.x + l.x;
    let old = $self.cells[at];
    $self.cells[at] = ch.material;
    // A frame's changes are a set: no other call changes this cell.
    if ((old == 0u) != (ch.material == 0u)) {
        if (ch.material != 0u) {
            atomicAdd(&$self.bricks[$self.brick(cell)], 1u);
        } else {
            atomicSub(&$self.bricks[$self.brick(cell)], 1u);
        }
    }
}
fn $self.volume.bounds_min() -> vec3<i32> {
    return vec3<i32>($self.box[0], $self.box[1], $self.box[2]);
}
fn $self.volume.bounds_max() -> vec3<i32> {
    return $self.volume.bounds_min() + vec3<i32>($self.box[3], $self.box[4], $self.box[5]);
}
fn $self.volume.material(cell: vec3<i32>) -> u32 {
    let size = vec3<i32>($self.box[3], $self.box[4], $self.box[5]);
    let l = cell - $self.volume.bounds_min();
    if (any(l < vec3<i32>(0)) || any(l >= size)) { return 0u; }
    return $self.cells[(l.z * size.y + l.y) * size.x + l.x];
}
fn $self.volume.empty(lo: vec3<i32>, hi: vec3<i32>) -> bool {
    let a = max(lo, $self.volume.bounds_min());
    let b = min(hi, $self.volume.bounds_max());
    if (any(b <= a)) { return true; }
    let p = $self.brick(a);
    let s = vec3<u32>(u32($self.box[12]));
    let q = ((b - vec3<i32>(1)) >> s) - (a >> s);
    let sx = u32($self.box[9]);
    let sy = sx * u32($self.box[10]);
    for (var z = 0u; z <= u32(q.z); z++) {
        for (var y = 0u; y <= u32(q.y); y++) {
            for (var x = 0u; x <= u32(q.x); x++) {
                if (atomicLoad(&$self.bricks[p + z * sy + y * sx + x]) != 0u) { return false; }
            }
        }
    }
    return true;
}
fn $self.volume.empty_side() -> i32 {
    return 1 << u32($self.box[12]);
}
";

impl Layout for Grid {
    type By = geometry::Value;
    fn reach(&mut self, lo: [i32; 3], hi: [i32; 3]) {
        self.reach(lo, hi);
    }
    fn apply(&mut self, cell: [i32; 3], material: u16) {
        if let Some(i) = self.index(cell) {
            let old = std::mem::replace(&mut self.cells[i], material);
            if (old == 0) != (material == 0) {
                let b = self.brick(cell);
                if material == 0 { self.bricks[b] -= 1 } else { self.bricks[b] += 1 }
            }
        }
    }
    fn words(&self) -> Vec<Vec<u32>> {
        let mut header = [self.min, self.size, self.bmin, self.bsize].concat();
        header.push(self.shift as i32);
        let header = header.into_iter().map(|v| v as u32).collect();
        let nothing = [i32::MAX; 3].into_iter().chain([i32::MIN; 3]).map(|v| v as u32).collect();
        vec![header, self.cells.iter().map(|&m| m as u32).collect(), nothing, self.bricks.clone()]
    }
    fn grow(&mut self, read: &mut dyn FnMut(usize) -> Vec<u32>) -> bool {
        let need: Vec<i32> = read(2).into_iter().map(|w| w as i32).collect();
        if (0..3).any(|a| need[a] >= need[a + 3]) {
            return false;
        }
        // The cells as the GPU has them, those left in a grid holding what the update needed.
        *self = Grid::of_words(&read(0), read(1));
        self.reach([need[0], need[1], need[2]], [need[3] - 1, need[4] - 1, need[5] - 1]);
        true
    }
    fn grow_reads() -> Vec<usize> {
        vec![2]
    }
    const TAKES_WORDS: bool = true;
    fn of_words(words: Vec<Vec<u32>>) -> Grid {
        let mut words = words.into_iter();
        let (header, cells) = (words.next().unwrap(), words.next().unwrap());
        Grid::of_words(&header, cells)
    }
}

/// The declaration of the technique `dense_grid` (a component of its own, in `components/`), made here
/// once for it and for this type's generator [`component`].
pub fn technique() -> Component {
    let kept = kept::component::<Grid>(
        "A dense box of cells, laid anew around the non-empty ones when a change falls outside it.",
        crate::edges::the_world::port("changes").reads("geometry").asynchronous(),
        voxel_volume::port("volume").offers("empty").offers("empty_side"),
        Update::PerChange,
        Some(WGSL),
    );
    Component {
        knobs: vec![KnobDecl {
            name: "brick",
            default: Some(BRICK),
            doc: "the side of a brick, in cells (rounded down to a power of two, at least 1)",
            step: 1.0,
            ..Default::default()
        }],
        new: mr_core::node_maker(|k| Box::new(Kept::new(Grid::empty(k.get("brick") as i32)))),
        ..kept
    }
}

pub type Is<'s> = crate::nodes::changes_volume::ChangesVolume<'s>;

/// The generator of voxel volumes with code on every device the technique has, for the checks where no
/// reference of a node type giving the type has code where the input is read (a GPU): the
/// technique `dense_grid` itself, its one declaration ([`technique`]), as a generator. It may be
/// trusted because it is that technique: its own check against its reference vouches for it.
pub fn component() -> Component {
    Component { meta: &[("is", "generator")], ..technique() }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Grown from words a device left, a box of 16 cells a side with one cell not cleared, for an
    /// update needing cells elsewhere: the box just holds that cell and those, its materials and
    /// its bricks' counts those of the cells held.
    #[test]
    fn it_grows_around_the_cells_left() {
        let mut old = Grid::empty(4);
        old.reach([0; 3], [15; 3]);
        old.apply([15; 3], 7);
        let mut words = old.words();
        words[2] = [18, 18, 18, 20, 21, 22].to_vec();
        let mut grown = Grid::empty(4);
        assert!(Layout::grow(&mut grown, &mut |k| words[k].clone()));
        assert_eq!(grown.bounds(), ([15; 3], [20, 21, 22]));
        assert_eq!((grown.cells.len(), grown.material([15; 3])), (5 * 6 * 7, 7));
        assert_eq!(grown.solid().count(), 1);
        assert_eq!(grown.bricks.iter().sum::<u32>(), 1);
        assert!(grown.empty([16; 3], [22; 3]) && !grown.empty([12; 3], [16; 3]));
    }
}
