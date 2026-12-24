//! A volume coarsened by distance from a mip pyramid (after Crassin, Neyret, Lefebvre,
//! Eisemann, "GigaVoxels", I3D 2009): per level a map from cube to the material standing for
//! it, so that a lookup is its cell's level and one hash lookup. The maps are made afresh from
//! every non-empty cell of the input, once per change of it (`pyramid` keeps them as the
//! node's state), whatever the camera does.
use std::collections::HashMap;
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data::{self, View},
    voxel_volume::{self, VoxelVolume},
};
use crate::nodes::volume_coarsened::{self, Detail, Levels};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

#[derive(Default)]
pub struct Pyramid {
    /// The input's bounds.
    bounds: ([i32; 3], [i32; 3]),
    /// Per level, from 0: the non-empty cubes of side 2^level, keyed by a cell's coordinates
    /// divided by the side (rounded down), each with its first non-empty cell's material in
    /// (z, y, x) order.
    maps: Vec<HashMap<[i32; 3], u16>>,
}

impl Pyramid {
    fn of<V: VoxelVolume + ?Sized>(volume: &V, levels: u32) -> Pyramid {
        let (lo, hi) = volume.bounds();
        let mut maps = vec![HashMap::new(); levels as usize + 1];
        for z in lo[2]..hi[2] {
            for y in lo[1]..hi[1] {
                for x in lo[0]..hi[0] {
                    let m = volume.material([x, y, z]);
                    if m != 0 {
                        for (k, map) in maps.iter_mut().enumerate() {
                            map.entry([x >> k, y >> k, z >> k]).or_insert(m);
                        }
                    }
                }
            }
        }
        Pyramid { bounds: (lo, hi), maps }
    }
}

/// The pyramid and which level each cell is at.
pub struct Mips {
    pyramid: Arc<Pyramid>,
    levels: Levels,
}

impl VoxelVolume for Mips {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        volume_coarsened::rounded(self.pyramid.bounds, self.pyramid.maps.len() as u32 - 1)
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        let k = self.levels.level(cell);
        self.pyramid.maps[k as usize].get(&cell.map(|v| v >> k)).copied().unwrap_or(0)
    }
}

/// The node: its knobs and its state, the input's pyramid.
pub struct Node {
    detail: Detail,
    pyramid: Arc<Pyramid>,
}

/// Makes the pyramid of `volume`, for scalar code built together and its node's own `call`
/// alike.
#[inline]
pub fn pyramid<V: VoxelVolume>(node: &mut Node, volume: V) {
    node.pyramid = Arc::new(Pyramid::of(&volume, node.detail.levels));
}

/// Its volume, likewise.
#[inline]
pub fn volume<C: Camera>(node: &Node, cam: C, view: &View) -> Mips {
    Mips { pyramid: node.pyramid.clone(), levels: Levels::of(&cam, view, node.detail) }
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            let input: &voxel_volume::Value = io.input(0);
            pyramid(self, input.clone());
        } else {
            let cam: &camera::Value = io.input(1);
            let mips = volume(self, &**cam, io.input(2));
            voxel_volume::give(io, 0, mips);
        }
    }
}

pub type Is<'s> = crate::nodes::volume_coarsened::VolumeCoarsened<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![voxel_volume::port("volume"), camera::port("camera"), camera_data::port("view")],
        outputs: vec![voxel_volume::port("volume")],
        knobs: volume_coarsened::knobs(),
        functions: vec![
            FnDecl {
                reads: vec![Read::Input { input: 0, how: Access::Calls }],
                writes: vec![Write::State],
                apis: vec!["scalar"],
                ..FnDecl::new("pyramid", Domain::Once)
            },
            FnDecl {
                reads: vec![
                    Read::State,
                    Read::Input { input: 1, how: Access::Calls },
                    Read::Input { input: 2, how: Access::AtAny },
                ],
                writes: vec![Write::Output { port: 0, how: Out::Callable }],
                apis: vec!["scalar"],
                ..FnDecl::new("volume", Domain::Open)
            },
        ],
        code: vec![("scalar", concat!(module_path!(), "::{pyramid, volume}"))],
        meta: &[("is", "technique"), ("rule", "first")],
        ..Component::new(
            "A map per level from each cube to its material, made from the input when it changes, and each cell looked up at its level.",
            mr_core::node_maker(|k| {
                let detail = Detail::of(k);
                let maps = vec![HashMap::new(); detail.levels as usize + 1];
                Box::new(Node { detail, pyramid: Arc::new(Pyramid { maps, ..Pyramid::default() }) })
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::edges::voxel_volume::Given;

    /// Each level's cube holds its first cell in (z, y, x) order, negative coordinates
    /// included.
    #[test]
    fn a_cube_holds_its_first_cell() {
        let cells = vec![([-1, -1, -1], 1), ([-2, -1, -2], 2), ([0, 0, 0], 3)];
        let p = super::Pyramid::of(&Given { bounds: ([-2; 3], [1; 3]), cells }, 1);
        assert_eq!(p.maps[0].len(), 3);
        assert_eq!(p.maps[1].get(&[-1, -1, -1]), Some(&2));
        assert_eq!(p.maps[1].get(&[0, 0, 0]), Some(&3));
    }
}
