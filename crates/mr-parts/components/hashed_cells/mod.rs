//! A storage: a hash map from cell to material, holding only non-empty cells, with their
//! bounding box kept as changes arrive. On a GPU: an open-addressing table, at most half full,
//! grown by readback.
//!
//! The host keeps the table by the changes too: linear probing in the order of Robin Hood
//! hashing with ties broken by the cell, so the table holding a set of cells is one, whatever
//! the order they came in: a new cell is placed by a walk from its first slot, a cleared one
//! taken out by shifting its followers back, a changed one rewritten in place. It is made
//! afresh only when its room changes: grown when more than a quarter full, shrunk when at
//! most a sixteenth.
use std::collections::HashMap;

use crate::random;
use crate::edges::{
    voxel_volume::{
        self, VoxelVolume,
        kept::{self, Extent, Layout, Update},
    },
    the_world::geometry,
};
use mr_core::Component;

#[derive(Clone, Default)]
pub struct Cells {
    map: HashMap<[i32; 3], u16>,
    /// The bounds of `map`'s cells after a batch, max exclusive (none: zero). In the GPU's
    /// table they only widen, until it next grows.
    min: [i32; 3],
    max: [i32; 3],
    /// Those bounds as the changes keep them.
    extent: Extent,
    /// The table holding `map`'s cells (none yet: empty): per slot its state (0 free, 2
    /// holding a cell) and its cell and material, as [`WGSL`] binds them.
    state: Vec<u32>,
    slots: Vec<u32>,
    /// Slots written by changes kept without making the table afresh.
    touched: u64,
    /// Times the table was made afresh.
    made: u64,
}

impl VoxelVolume for Cells {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        (self.min, self.max)
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        self.map.get(&cell).copied().unwrap_or(0)
    }
}

/// The room of a table made for `n` cells: at most a quarter full.
fn room_for(n: usize) -> usize {
    (4 * n).next_power_of_two().max(64)
}

impl Cells {
    fn room(&self) -> usize {
        self.state.len()
    }

    /// The cell and material in slot `s`, if it holds one.
    fn at(&self, s: usize) -> Option<([i32; 3], u16)> {
        let w = &self.slots[4 * s..4 * s + 4];
        (self.state[s] == 2).then(|| ([w[0] as i32, w[1] as i32, w[2] as i32], w[3] as u16))
    }

    /// Slot `s` given `held` (none: free).
    fn put(&mut self, s: usize, held: Option<([i32; 3], u16)>) {
        self.touched += 1;
        let (state, w) = match held {
            Some((c, m)) => (2, [c[0] as u32, c[1] as u32, c[2] as u32, m as u32]),
            None => (0, [0; 4]),
        };
        self.state[s] = state;
        self.slots[4 * s..4 * s + 4].copy_from_slice(&w);
    }

    /// How far slot `s` lies past `cell`'s first slot.
    fn distance(&self, cell: [i32; 3], s: usize) -> usize {
        s.wrapping_sub(random::first_slot(cell, self.room())) & (self.room() - 1)
    }

    /// The slot holding `cell`, if one does.
    fn slot(&self, cell: [i32; 3]) -> Option<usize> {
        let room = self.room();
        if room == 0 {
            return None;
        }
        let mut s = random::first_slot(cell, room);
        for d in 0..room {
            let (c, _) = self.at(s)?;
            if c == cell {
                return Some(s);
            }
            if self.distance(c, s) < d {
                return None;
            }
            s = (s + 1) & (room - 1);
        }
        None
    }

    /// `cell` of `material` (not 0, not held yet) placed: walking from its first slot, it
    /// takes the place of a cell nearer its own first slot (or as near and greater), which
    /// walks on.
    fn insert(&mut self, cell: [i32; 3], material: u16) {
        let room = self.room();
        let (mut cur, mut d) = ((cell, material), 0);
        let mut s = random::first_slot(cell, room);
        loop {
            let Some(o) = self.at(s) else { return self.put(s, Some(cur)) };
            let od = self.distance(o.0, s);
            if od < d || (od == d && o.0 > cur.0) {
                self.put(s, Some(cur));
                (cur, d) = (o, od);
            }
            s = (s + 1) & (room - 1);
            d += 1;
        }
    }

    /// The cell in slot `s` taken out: its followers away from their first slots shift back.
    fn remove(&mut self, mut s: usize) {
        let room = self.room();
        loop {
            let next = (s + 1) & (room - 1);
            match self.at(next) {
                Some(o) if self.distance(o.0, next) > 0 => {
                    self.put(s, Some(o));
                    s = next;
                }
                _ => return self.put(s, None),
            }
        }
    }

    /// The table made afresh with `room` slots from the cells.
    fn rebuild(&mut self, room: usize) {
        self.made += 1;
        (self.state, self.slots) = (vec![0; room], vec![0; 4 * room]);
        let touched = self.touched;
        let cells: Vec<_> = self.map.iter().map(|(&c, &m)| (c, m)).collect();
        for (c, m) in cells {
            self.insert(c, m);
        }
        self.touched = touched;
    }

    /// The cells a table holds, with their bounds, in a table of room for `more` cells besides.
    fn of_table(state: &[u32], words: &[u32], more: usize) -> Cells {
        let map: HashMap<_, _> = held(state, words).into_iter().collect();
        let extent = Extent::of(map.keys().copied());
        let (min, max) = extent.span();
        let mut c = Cells { map, min, max, extent, ..Cells::default() };
        c.rebuild(room_for(c.map.len() + more));
        c
    }
}

/// The table in WGSL. Bindings: the bounds (min, max), the number of claimed slots and the
/// number of cells that found no room (which [`Layout::grow`] reads); per slot its state (0
/// free, 1 being claimed, 2 holding a cell); per slot the cell and its material (0 = emptied).
/// A slot claimed during this call never holds the caller's cell (a frame's changes are a
/// set), so probing skips slots in state 1 without waiting for them.
const WGSL: &str = concat!(
    "
@group(0) @binding($bind.0) var<storage, read_write> $self.head: array<atomic<i32>, 8>;
@group(0) @binding($bind.1) var<storage, read_write> $self.state: array<atomic<u32>>;
@group(0) @binding($bind.2) var<storage, read_write> $self.cells: array<i32>;
",
    crate::random::cell_hash_wgsl!(),
    "fn $self.holds(s: u32, c: vec3<i32>) -> bool {
    return $self.cells[4u * s] == c.x && $self.cells[4u * s + 1u] == c.y && $self.cells[4u * s + 2u] == c.z;
}
fn $self.include(c: vec3<i32>) {
    atomicMin(&$self.head[0], c.x);
    atomicMin(&$self.head[1], c.y);
    atomicMin(&$self.head[2], c.z);
    atomicMax(&$self.head[3], c.x + 1);
    atomicMax(&$self.head[4], c.y + 1);
    atomicMax(&$self.head[5], c.z + 1);
}
fn $self.update(i: u32, count: u32, screen: vec2<u32>, ch: Change) {
    let cell = vec3<i32>(ch.cx, ch.cy, ch.cz);
    let room = $len.1;
    var s = $self.cell_hash(cell) & (room - 1u);
    var counted = false;
    // At most half the slots are claimed, so a free one comes within `room` probes; a weak
    // exchange failing spuriously retries the same slot, within the bound too.
    for (var probe = 0u; probe < 2u * room; probe++) {
        let st = atomicLoad(&$self.state[s]);
        if (st == 2u && $self.holds(s, cell)) {
            $self.cells[4u * s + 3u] = i32(ch.material);
            if (ch.material != 0u) { $self.include(cell); }
            return;
        }
        if (st == 0u) {
            if (ch.material == 0u) { return; }
            if (!counted) {
                if (u32(atomicAdd(&$self.head[6], 1)) >= room / 2u) {
                    atomicSub(&$self.head[6], 1);
                    atomicAdd(&$self.head[7], 1);
                    return;
                }
                counted = true;
            }
            let r = atomicCompareExchangeWeak(&$self.state[s], 0u, 1u);
            if (r.exchanged) {
                $self.cells[4u * s] = cell.x;
                $self.cells[4u * s + 1u] = cell.y;
                $self.cells[4u * s + 2u] = cell.z;
                $self.cells[4u * s + 3u] = i32(ch.material);
                atomicStore(&$self.state[s], 2u);
                $self.include(cell);
                return;
            }
            if (r.old_value == 0u) { continue; }
        }
        s = (s + 1u) & (room - 1u);
    }
    if (counted) { atomicSub(&$self.head[6], 1); }
    atomicAdd(&$self.head[7], 1);
}
fn $self.volume.bounds_min() -> vec3<i32> {
    return vec3<i32>(atomicLoad(&$self.head[0]), atomicLoad(&$self.head[1]), atomicLoad(&$self.head[2]));
}
fn $self.volume.bounds_max() -> vec3<i32> {
    return vec3<i32>(atomicLoad(&$self.head[3]), atomicLoad(&$self.head[4]), atomicLoad(&$self.head[5]));
}
fn $self.volume.material(cell: vec3<i32>) -> u32 {
    if (any(cell < $self.volume.bounds_min()) || any(cell >= $self.volume.bounds_max())) { return 0u; }
    let room = $len.1;
    var s = $self.cell_hash(cell) & (room - 1u);
    for (var probe = 0u; probe < room; probe++) {
        let st = atomicLoad(&$self.state[s]);
        if (st == 0u) { return 0u; }
        if (st == 2u && $self.holds(s, cell)) { return u32($self.cells[4u * s + 3u]); }
        s = (s + 1u) & (room - 1u);
    }
    return 0u;
}
",
);

impl Layout for Cells {
    type By = geometry::Value;
    fn apply(&mut self, cell: [i32; 3], material: u16) {
        let old = self.map.get(&cell).copied().unwrap_or(0);
        if old == material {
            return;
        }
        if (old == 0) != (material == 0) {
            self.extent.count(cell, material != 0);
        }
        geometry::Cells::set(&mut self.map, cell, material);
        if room_for(self.map.len()) > self.room() {
            return self.rebuild(room_for(self.map.len()));
        }
        match (self.slot(cell), material) {
            (Some(s), 0) => self.remove(s),
            (Some(s), m) => self.put(s, Some((cell, m))),
            (None, m) => self.insert(cell, m),
        }
    }
    fn settle(&mut self, _: &Self::By) {
        (self.min, self.max) = self.extent.span();
        let fresh = room_for(self.map.len());
        if 4 * fresh <= self.room() {
            self.rebuild(fresh);
        }
    }
    fn words(&self) -> Vec<Vec<u32>> {
        // An empty map's bounds: an empty box that any cell widens.
        let (min, max) = if self.map.is_empty() { ([i32::MAX; 3], [i32::MIN; 3]) } else { (self.min, self.max) };
        let head = min.iter().chain(&max).map(|&v| v as u32).chain([self.map.len() as u32, 0]).collect();
        if self.room() == 0 {
            let room = room_for(0);
            return vec![head, vec![0; room], vec![0; 4 * room]];
        }
        vec![head, self.state.clone(), self.slots.clone()]
    }
    fn grow(&mut self, read: &mut dyn FnMut(usize) -> Vec<u32>) -> bool {
        let head = read(0);
        if head[7] == 0 {
            return false;
        }
        // The cells as the GPU has them, in a table with room for those that found none.
        *self = Cells::of_table(&read(1), &read(2), head[7] as usize);
        true
    }
    fn grow_reads() -> Vec<usize> {
        vec![0]
    }
    const TAKES_WORDS: bool = true;
    fn of_words(words: Vec<Vec<u32>>) -> Cells {
        Cells::of_table(&words[1], &words[2], 0)
    }
}

/// The non-empty cells a table holds, from its slot states and slots.
fn held(state: &[u32], words: &[u32]) -> Vec<([i32; 3], u16)> {
    (0..state.len())
        .filter(|&s| state[s] == 2 && words[4 * s + 3] != 0)
        .map(|s| ([0, 1, 2].map(|a| words[4 * s + a] as i32), words[4 * s + 3] as u16))
        .collect()
}

pub type Is<'s> = crate::nodes::changes_volume::ChangesVolume<'s>;

pub fn component() -> Component {
    kept::component::<Cells>(
        "A hash map of the non-empty cells.",
        crate::edges::the_world::port("changes").reads("geometry").asynchronous(),
        voxel_volume::port("volume"),
        Update::PerChange,
        Some(WGSL),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use mr_seeded::next;

    /// The table made afresh with `room` slots from `cells` taken in the order given.
    fn afresh(cells: &[([i32; 3], u16)], room: usize) -> Cells {
        let mut t = Cells { state: vec![0; room], slots: vec![0; 4 * room], ..Cells::default() };
        for &(c, m) in cells {
            t.map.insert(c, m);
            t.insert(c, m);
        }
        t
    }

    /// Grown from words a device left (one cell emptied in its slot, the bounds still holding it,
    /// a cell that found no room): the cells left, their bounds alone, and room for the other.
    #[test]
    fn it_grows_around_the_cells_left() {
        let mut words = afresh(&[([3; 3], 5), ([900; 3], 1)], 64).words();
        let gone = (0..64).find(|s| words[2][4 * s] == 900).unwrap();
        words[2][4 * gone + 3] = 0;
        words[0] = [3, 3, 3, 901, 901, 901, 2, 1].to_vec();
        let mut grown = Cells::default();
        assert!(Layout::grow(&mut grown, &mut |k| words[k].clone()));
        assert_eq!((grown.bounds(), grown.map.len()), (([3; 3], [4; 3]), 1));
        assert_eq!((grown.material([3; 3]), grown.material([900; 3])), (5, 0));
    }

    /// After random batches of cells set, changed and cleared, in boxes across zero that widen
    /// as it goes (now and then a far cell, now and then a batch clearing most cells), the
    /// table kept by the changes is word for word the table made afresh from its cells in
    /// another order at its room; its room is the one made for its cells or at most twice
    /// it (grown past a quarter full, shrunk at a sixteenth); every cell is found in its slot,
    /// and it is made afresh only to change its room.
    #[test]
    fn kept_by_the_changes_as_made_afresh() {
        let mut s = 41u64;
        for round in 0..30 {
            let mut kept = Cells::default();
            let (mut grown, mut resized) = (0, 1);
            for batch in 0..40 {
                let mut r = |m: i32| (next(&mut s) % (2 * m as u32 + 1)) as i32 - m;
                let reach = 2 + batch / 2 + round / 3;
                let clearing = r(8) == 8;
                let mut changes = std::collections::BTreeMap::new();
                for _ in 0..r(40) + 40 {
                    let far = r(30) == 30;
                    let cell = [0; 3].map(|_| if far { r(1 << 30) } else { r(reach) });
                    let material = if r(2) < 0 || clearing { 0 } else { 1 + r(2).unsigned_abs() as u16 };
                    changes.insert(cell, material);
                }
                if clearing {
                    changes.extend(kept.map.keys().filter(|_| r(9) != 9).map(|&c| (c, 0)));
                }
                let changes: geometry::Value = Arc::new(
                    changes.into_iter().map(|(cell, material)| geometry::Change { cell, material }).collect(),
                );
                let before = kept.room();
                kept::updated(&mut kept, &changes);
                let after = kept.room();
                if after > before.max(64) {
                    resized += (after / before.max(64)).trailing_zeros() as u64;
                    grown += 1;
                }
                resized += (after < before) as u64;
                let mut cells: Vec<_> = kept.map.iter().map(|(&c, &m)| (c, m)).collect();
                cells.sort_unstable_by(|a, b| b.cmp(a));
                // No table yet (no cell ever held) gives the words of an empty one.
                let room = kept.room().max(room_for(0));
                let fresh = afresh(&cells, room);
                assert_eq!(kept.words()[1..], fresh.words()[1..], "round {round} batch {batch}");
                let n = room_for(cells.len());
                assert!(room == n || room == 2 * n, "round {round}: {room} for {n}");
                for &(c, m) in &cells {
                    assert_eq!(kept.slot(c).and_then(|at| kept.at(at)), Some((c, m)), "round {round}");
                }
                assert_eq!(kept.words()[0][6], cells.len() as u32);
            }
            // Made afresh only to change its room (once per doubling or shrinking).
            assert!(kept.made <= resized, "round {round}: made afresh {} times, {resized} resized", kept.made);
            assert!(grown >= 1, "round {round}: never grew past a quarter full");
        }
    }
}
