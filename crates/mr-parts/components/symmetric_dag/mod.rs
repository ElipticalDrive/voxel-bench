//! A storage: an octree whose subtrees equal up to a mirror along x, y or z are stored once
//! (a symmetry-aware sparse voxel DAG, Villanueva et al. 2016), kept by the changes as
//! `voxel_volume::dag` keeps it, a mirror its turn. The root is a cube of 2^L cells a side
//! from its lowest cell (its origin) holding the bounds (spans below 2^30 cells a side are
//! held; a cell's place in it is its offset from the origin).
//! A node is eight words, its children in order of digit (z, y, x bits): of a node of level >= 2,
//! `((node + 1) << 3) | m` (0: an empty cube), m three mirror bits (bit a: flip axis a) taking
//! the child's stored contents to the actual ones; of level 1, the cell's material. Of the
//! eight mirrors of a content the least is stored, once however many cubes of its level have
//! it in some mirror. The root is stored as it is (no mirror). It offers `empty`.
//! It accepts only changes within 2^29 cells of the origin (`geometry::NEAR_2_29`), so
//! its spans stay below 2^30; the pool stays below 2^29 nodes (a reference holds the node plus
//! one in 29 bits).
use std::sync::Arc;

use crate::edges::{
    voxel_volume::{
        self, dag,
        kept::{self, Kept, Update},
    },
    the_world::geometry,
};
use mr_core::Component;

/// Subtrees shared where equal up to a mirror: a turn is three mirror bits (bit a: flip axis a).
#[derive(Clone, Default)]
pub struct Mirrors;

impl dag::Sharing for Mirrors {
    type By = geometry::Value;
    const BITS: u32 = 3;
    /// The entry at digit d moves to d ^ m, and (level >= 2) each moved entry's mirror bits
    /// are xored with m.
    fn turned(words: &[u32; 8], m: u32, level: u32) -> [u32; 8] {
        let mut out = [0u32; 8];
        for (d, &w) in words.iter().enumerate() {
            out[d ^ m as usize] = if level >= 2 && w != 0 { w ^ m } else { w };
        }
        out
    }
}

pub type Dag = dag::Dag<Mirrors>;

/// The volume's functions in WGSL from the words [`Node::words`] gives.
const WGSL: &str = dag::dag_wgsl!("3");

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
        crate::edges::the_world::port("changes").reads("geometry").asynchronous().within(geometry::NEAR_2_29, &[]),
        voxel_volume::port("volume").offers("empty"),
        Update::Once,
        vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{volume}"))],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::edges::voxel_volume::VoxelVolume;

    fn dag_of(cells: &[([i32; 3], u16)]) -> Dag {
        Dag::of(cells)
    }

    #[test]
    fn it_is_the_reference_over_made_cells_and_boxes() {
        for seed in 0..8 {
            let mut m = crate::same_bits::Made::new(seed);
            let cells = m.cells([-4; 3], [5; 3], 1, 3, 7);
            let t = dag_of(&cells);
            let given = voxel_volume::Given { bounds: ([-4; 3], [5; 3]), cells };
            crate::same_bits::same_bits(
                64,
                seed,
                |m, _| [0, 1, 2].map(|_| m.below(11) as i32 - 5),
                |c| t.material(*c),
                |c| given.material(*c),
            );
            crate::same_bits::same_bits(
                64,
                seed,
                |m, _| {
                    let a = [0, 1, 2].map(|_| m.below(11) as i32 - 5);
                    let b = [0, 1, 2].map(|_| m.below(11) as i32 - 5);
                    ([0, 1, 2].map(|i| a[i].min(b[i])), [0, 1, 2].map(|i| a[i].max(b[i])))
                },
                |&(lo, hi)| t.empty(lo, hi) && !voxel_volume::empty_adapted(&given, lo, hi),
                |_| false,
            );
        }
    }

    #[test]
    fn no_cells_have_empty_bounds() {
        let t = dag_of(&[]);
        let (lo, hi) = t.bounds();
        assert!((0..3).any(|a| hi[a] <= lo[a]));
        assert_eq!(t.material([0; 3]), 0);
    }

    #[test]
    fn a_mirror_pair_in_x_is_one_node() {
        let t = dag_of(&[([0, 0, 0], 3), ([1, 0, 0], 3)]);
        assert_eq!(t.material([0, 0, 0]), 3);
        assert_eq!(t.material([1, 0, 0]), 3);
        assert_eq!(t.material([2, 0, 0]), 0);
        // Level 2 root: two children (digits 0 and 1 of level 2 are cells 0..2 and 2..4); a
        // pair of cells 0 and 1 is one level-1 node: a single node and the root.
        let t = dag_of(&[([0, 0, 0], 3), ([3, 0, 0], 3)]);
        assert_eq!(t.nodes.len() / 8, 2, "the two halves share one node");
        let refs: Vec<u32> = t.nodes[8 * t.root as usize..][..8].iter().copied().filter(|&w| w != 0).collect();
        assert_eq!(refs.len(), 2);
        assert_eq!(refs[0] >> 3, refs[1] >> 3);
        assert_eq!((refs[0] ^ refs[1]) & 7, 1);
    }

    /// At the bound of the region its input states: cells at both ends of it are held (the
    /// widest span it accepts), a cell one past either end lies outside it.
    #[test]
    fn it_holds_the_ends_of_its_region() {
        let ends = voxel_volume::agree::holds_the_ends_of_its_region;
        ends(&component(), geometry::of_cells, dag_of);
    }

    /// Kept by the changes as made afresh (`dag::kept_as_made_afresh`), made afresh in at most
    /// 15 of a round's 40 batches.
    #[test]
    fn kept_by_the_changes_as_made_afresh() {
        let (made, wrote) = dag::kept_as_made_afresh::<Mirrors>(31);
        assert!(made <= 15, "made afresh {made} times");
        println!("made afresh at most {made} times; a change wrote at most {wrote} words");
    }
}
