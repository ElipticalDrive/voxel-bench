//! A storage: an octree whose equal subtrees are stored once (a directed acyclic graph,
//! `voxel_volume::dag`, subtrees shared where equal as they are). The root is a cube of
//! 2^L cells a side from its lowest cell (its origin) holding the bounds (spans below 2^30
//! cells a side are held; a cell's place in it is its offset from the origin). A node is eight
//! words, its children in order of digit (z, y, x bits): of a node of level >= 2, the child's
//! node plus one (0: an empty cube); of level 1, the cell's material. A node is stored once
//! however many cubes of its level have its contents. It offers `empty`.
//! It accepts only changes within 2^29 cells of the origin (`geometry::NEAR_2_29`), so
//! its spans stay below 2^30.
//!
//! It is kept by the changes alone (HashDAG, Careil et al. 2020): a change copies the path from
//! the root to its cell, each node of it looked up in a kept table of the nodes by level and
//! contents and stored only where no equal node is; each node counts the entries naming it,
//! and one named by none is freed (its children counted down in turn) and reused. A cell
//! outside the root grows it a level at a time towards the cell. All is made afresh (the
//! origin the bounds' lowest cell, the root the smallest cube holding them) when the root
//! would pass 2^30 cells a side, when no cell is left, or when unused nodes reach half of all.
use std::sync::Arc;

use crate::edges::{
    voxel_volume::{
        self, dag,
        kept::{self, Kept, Update},
    },
    the_world::geometry,
};
use mr_core::Component;

/// Subtrees shared only where equal as they are.
#[derive(Clone, Default)]
pub struct Equal;

impl dag::Sharing for Equal {
    type By = geometry::Value;
    const BITS: u32 = 0;
    fn turned(words: &[u32; 8], _: u32, _: u32) -> [u32; 8] {
        *words
    }
}

pub type Dag = dag::Dag<Equal>;

/// The volume's functions in WGSL from the words [`Node::words`] gives.
const WGSL: &str = dag::dag_wgsl!("0");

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

    /// At the bound of the region its input states: cells at both ends of it are held (the
    /// widest span it accepts), a cell one past either end lies outside it.
    #[test]
    fn it_holds_the_ends_of_its_region() {
        let ends = voxel_volume::agree::holds_the_ends_of_its_region;
        ends(&component(), geometry::of_cells, Dag::of);
    }

    /// Kept by the changes as made afresh (`dag::kept_as_made_afresh`), made afresh in at most
    /// 15 of a round's 40 batches.
    #[test]
    fn kept_by_the_changes_as_made_afresh() {
        let (made, wrote) = dag::kept_as_made_afresh::<Equal>(31);
        assert!(made <= 15, "made afresh {made} times");
        println!("made afresh at most {made} times; a change wrote at most {wrote} words");
    }
}
