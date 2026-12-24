//! A storage: an octree of occupancy alone whose equal subtrees are stored once, the materials
//! beside it (Dado et al. 2016): subtrees equal in shape are shared whatever their materials.
//! The graph is `voxel_volume::dag`'s, a cell of it solid or empty, each node counting the solid
//! cells below it. The materials are one array, a solid cell's at its rank: the solid cells
//! before it depth first, counted on the way down to it. It offers `empty`.
//! It accepts only changes within 2^29 cells of the origin (`geometry::NEAR_2_29`), so its
//! spans stay below 2^30.
//!
//! It is kept by the changes alone: the graph as `voxel_volume::dag` keeps it, and in the array
//! a cell filled is inserted at its rank, one cleared removed, one recoloured written in place
//! (the materials after an inserted or removed one move by one). The array is made afresh from
//! the cells when the graph is.
use std::sync::Arc;

use crate::edges::{
    voxel_volume::{
        self, VoxelVolume, dag,
        kept::{self, Kept, Layout, Update},
    },
    the_world::geometry,
};
use mr_core::Component;

/// Subtrees shared where equal in which cells are solid.
#[derive(Clone, Default)]
pub struct Occupied;

impl dag::Sharing for Occupied {
    type By = geometry::Value;
    const BITS: u32 = 0;
    fn turned(words: &[u32; 8], _: u32, _: u32) -> [u32; 8] {
        *words
    }
    const COUNTED: bool = true;
    fn leaf(material: u16) -> u32 {
        (material != 0) as u32
    }
}

/// Which cells are solid, and the solid cells' materials in the graph's order.
#[derive(Clone, Default)]
pub struct Ranked {
    dag: dag::Dag<Occupied>,
    materials: Vec<u16>,
}

impl Ranked {
    /// Where `cell`'s material is, if it is solid; none while the graph waits to be made afresh.
    fn rank(&self, cell: [i32; 3]) -> Option<usize> {
        if self.dag.pending() { None } else { self.dag.rank(cell) }
    }
}

impl VoxelVolume for Ranked {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        self.dag.bounds()
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        self.dag.rank(cell).map_or(0, |i| self.materials[i])
    }
    fn empty(&self, lo: [i32; 3], hi: [i32; 3]) -> bool {
        self.dag.empty(lo, hi)
    }
}

impl Layout for Ranked {
    type By = geometry::Value;
    fn apply(&mut self, cell: [i32; 3], material: u16) {
        let was = self.rank(cell);
        self.dag.apply(cell, material);
        // From the change that makes the graph wait on, the array waits with it for `settle`.
        match (was, self.rank(cell)) {
            (None, None) => {}
            (None, Some(i)) => self.materials.insert(i, material),
            (Some(i), None) => {
                self.materials.remove(i);
            }
            (Some(_), Some(i)) => self.materials[i] = material,
        }
    }
    fn settle(&mut self, changes: &Self::By) {
        let made = self.dag.made();
        self.dag.settle(changes);
        if self.dag.made() != made {
            self.materials = vec![0; self.dag.cells.len()];
            for (&cell, &material) in &self.dag.cells {
                let i = self.dag.rank(cell).expect("a solid cell has a rank");
                self.materials[i] = material;
            }
        }
    }
    /// The graph's words; the materials.
    fn words(&self) -> Vec<Vec<u32>> {
        let mut words = self.dag.words();
        words.push(self.materials.iter().map(|&m| m as u32).collect());
        words
    }
}

/// The volume and a count of the updates that changed it.
pub type Node = Kept<Ranked>;

/// Its volume, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn volume(node: &Node) -> Arc<Ranked> {
    node.volume()
}

pub fn component() -> Component {
    // It accepts only worlds spanning less than it holds.
    kept::component::<Ranked>(
        "An octree of occupancy whose equal subtrees are stored once, the materials beside it by rank.",
        crate::edges::the_world::port("changes").reads("geometry").asynchronous().within(geometry::NEAR_2_29, &[]),
        voxel_volume::port("volume").offers("empty"),
        Update::Once,
        vec![("scalar", concat!(module_path!(), "::{volume}"))],
    )
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::same_bits::Made;
    use geometry::{Cells as _, Change};

    type Cells = BTreeMap<[i32; 3], u16>;

    /// `volume` and `cells` after the batch `changes`; then the volume answers as `cells` over
    /// its bounds and one cell around them, and holds one material per solid cell.
    fn changed(volume: &mut Ranked, cells: &mut Cells, changes: &[([i32; 3], u16)]) {
        let batch: Vec<Change> = changes.iter().map(|&c| c.into()).collect();
        cells.apply(&batch);
        kept::updated(volume, &Arc::new(batch));
        assert_eq!(volume.bounds(), voxel_volume::enclosing(cells.keys().copied()));
        let (lo, hi) = volume.bounds();
        for z in lo[2] - 1..=hi[2] {
            for y in lo[1] - 1..=hi[1] {
                for x in lo[0] - 1..=hi[0] {
                    let m = cells.get(&[x, y, z]).copied().unwrap_or(0);
                    assert_eq!(volume.material([x, y, z]), m, "{x} {y} {z}");
                }
            }
        }
        assert_eq!(volume.materials.len(), cells.len());
        let mut ranks: Vec<usize> = cells.keys().map(|&c| volume.dag.rank(c).unwrap()).collect();
        ranks.sort_unstable();
        assert!(ranks.into_iter().eq(0..cells.len()), "each solid cell has a rank of its own");
    }

    fn of(changes: &[([i32; 3], u16)]) -> Ranked {
        let mut volume = Ranked::default();
        let batch = changes.iter().map(|&c| c.into()).collect();
        kept::updated(&mut volume, &Arc::new(batch));
        volume
    }

    /// The first batch, of several cells, finds no graph to rank them in.
    #[test]
    fn a_first_batch_of_several_cells() {
        let first = [([5, 0, 2], 3), ([0, 0, 0], 1), ([1, 7, 0], 2), ([-3, 0, 4], 7)];
        changed(&mut Ranked::default(), &mut Cells::new(), &first);
    }

    /// Cells below the root's origin move it part-way through a batch, cells filled, cleared and
    /// recoloured before and after; nothing is made afresh.
    #[test]
    fn a_batch_moving_the_origin_part_way() {
        let (mut volume, mut cells) = (Ranked::default(), Cells::new());
        let mut m = Made::new(1);
        let mut first = vec![([0; 3], 1), ([7; 3], 2)];
        for i in 1..511 {
            if m.below(2) == 0 {
                first.push(([i & 7, (i >> 3) & 7, i >> 6], 1 + m.below(5) as u16));
            }
        }
        changed(&mut volume, &mut cells, &first);
        let made = volume.dag.made();
        let (kept, more) = (first[2].0, first[3].0);
        let batch = [([0; 3], 0), (kept, 9), ([-1, -2, 3], 6), ([7; 3], 0), (more, 8), ([0, 0, -9], 4), ([0; 3], 5)];
        changed(&mut volume, &mut cells, &batch[..6]);
        changed(&mut volume, &mut cells, &batch[6..]);
        assert_eq!(volume.dag.made(), made);
    }

    /// Random batches of cells filled, recoloured and cleared, the box widening.
    #[test]
    fn random_batches_keep_every_material_at_its_rank() {
        let mut m = Made::new(7);
        for _ in 0..10 {
            let (mut volume, mut cells) = (Ranked::default(), Cells::new());
            for batch in 0..40 {
                let reach = 2 + batch / 6;
                let changes: Cells = (0..1 + m.below(20))
                    .map(|_| {
                        let cell = [0; 3].map(|_| m.below(2 * reach + 1) as i32 - reach as i32);
                        (cell, m.below(6).saturating_sub(1) as u16)
                    })
                    .collect();
                changed(&mut volume, &mut cells, &changes.into_iter().collect::<Vec<_>>());
            }
            assert!(volume.dag.made() <= 15, "made afresh {} times", volume.dag.made());
            // All cleared: none is held.
            let none: Vec<_> = cells.keys().map(|&c| (c, 0)).collect();
            changed(&mut volume, &mut cells, &none);
        }
    }

    /// Cells of equal shape and unequal materials share their nodes.
    #[test]
    fn equal_shapes_are_shared_whatever_their_materials() {
        let volume = of(&[([0; 3], 1), ([2, 0, 0], 2), ([0, 2, 0], 3)]);
        assert_eq!(volume.dag.nodes.len() / 8, 2);
    }

    /// At the bound of the region its input states: cells at both ends of it are held (the
    /// widest span it accepts), a cell one past either end lies outside it.
    #[test]
    fn it_holds_the_ends_of_its_region() {
        let ends = voxel_volume::agree::holds_the_ends_of_its_region;
        ends(&component(), geometry::of_cells, of);
    }

    /// Its graph is kept by the changes as made afresh (`dag::kept_as_made_afresh`), the ranks
    /// with it, made afresh in at most 15 of a round's 40 batches.
    #[test]
    fn kept_by_the_changes_as_made_afresh() {
        let (made, wrote) = dag::kept_as_made_afresh::<Occupied>(31);
        assert!(made <= 15, "made afresh {made} times");
        println!("made afresh at most {made} times; a change wrote at most {wrote} words");
    }
}
