//! The reference of a volume coarsened by distance: each cell's level found when it is asked,
//! in `f64`, and every cell of its cube inside the input's bounds asked of the input, in
//! (z, y, x) order, to the first non-empty one.
mod known;

use crate::edges::{
    camera::{self, Camera},
    camera_data::{self, View},
    voxel_volume::{self, VoxelVolume},
};
use crate::nodes::volume_coarsened::{self, Detail, Levels};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

/// The input's value and which level each cell is at.
pub struct Coarsened<V> {
    volume: V,
    levels: Levels,
    detail: Detail,
}

impl<V: VoxelVolume> VoxelVolume for Coarsened<V> {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        volume_coarsened::rounded(self.volume.bounds(), self.detail.levels)
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        let k = self.levels.level(cell);
        let (lo, hi) = self.volume.bounds();
        // The cube's cells outside the input's bounds are empty.
        let from = [0, 1, 2].map(|a| ((cell[a] >> k) << k).max(lo[a]));
        let to = [0, 1, 2].map(|a| (((cell[a] >> k) << k).saturating_add(1 << k)).min(hi[a]));
        (from[2]..to[2])
            .flat_map(|z| (from[1]..to[1]).flat_map(move |y| (from[0]..to[0]).map(move |x| [x, y, z])))
            .map(|c| self.volume.material(c))
            .find(|&m| m != 0)
            .unwrap_or(0)
    }
}

pub struct Node(Detail);

/// Its volume, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn volume<V: VoxelVolume, C: Camera>(node: &Node, volume: V, cam: C, view: &View) -> Coarsened<V> {
    Coarsened { volume, levels: Levels::of(&cam, view, node.0), detail: node.0 }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let input: &voxel_volume::Value = io.input(0);
        let cam: &camera::Value = io.input(1);
        let coarsened = volume(self, input.clone(), &**cam, io.input(2));
        voxel_volume::give(io, 0, coarsened);
    }
}

pub type Is<'s> = crate::nodes::volume_coarsened::VolumeCoarsened<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![voxel_volume::port("volume"), camera::port("camera"), camera_data::port("view")],
        outputs: vec![voxel_volume::port("volume")],
        knobs: volume_coarsened::knobs(),
        functions: vec![FnDecl {
            reads: vec![
                Read::Input { input: 0, how: Access::Calls },
                Read::Input { input: 1, how: Access::Calls },
                Read::Input { input: 2, how: Access::AtAny },
            ],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            apis: vec!["scalar"],
            ..FnDecl::new("volume", Domain::Open)
        }],
        code: vec![("scalar", concat!(module_path!(), "::{volume}"))],
        meta: &[("is", "reference"), ("rule", "first")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: each cell's level found when asked, and the first non-empty cell of its cube looked for in the input.",
            mr_core::node_maker(|k| Box::new(Node(Detail::of(k)))),
        )
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn at_no_levels_it_is_its_input() {
        super::known::input_at_no_levels(super::component());
    }
}
