//! A reference walk: tests the ray against every non-empty cell's box and keeps the nearest
//! (the edge type's shared reference walk).
mod known;
#[cfg(test)]
mod mixed;

use crate::edges::{
    ray_query::{self, Allowed, Hit, Orient, RayQuery, Rules},
    voxel_volume::{self, VoxelVolume},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Write};

/// The cells, and how a ray meets them where it touches faces, edges or corners.
pub struct Cells(Vec<([i32; 3], u16)>, Allowed);

impl<O: Orient> RayQuery<O> for Cells {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>> {
        ray_query::nearest_cell_by(&self.0, ray, tmax, &self.1)
    }
}

/// How corner cases are decided, and whether its query's hits hold the orientation.
pub struct Node(Allowed, bool);

/// Every non-empty cell of `volume` in its bounds.
fn filled<V: VoxelVolume + ?Sized>(volume: &V) -> Vec<([i32; 3], u16)> {
    let (lo, hi) = volume.bounds();
    let mut cells = vec![];
    for z in lo[2]..hi[2] {
        for y in lo[1]..hi[1] {
            for x in lo[0]..hi[0] {
                let m = volume.material([x, y, z]);
                if m != 0 {
                    cells.push(([x, y, z], m));
                }
            }
        }
    }
    cells
}

/// Its query, for scalar code built together: made once from the volume, which is compiled in
/// where the build gives it as its provider's own value.
#[inline]
pub fn cast<V: VoxelVolume>(node: &Node, volume: V) -> Cells {
    Cells(filled(&volume), node.0.clone())
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let volume: &voxel_volume::Value = io.input(0);
        ray_query::put(io, 0, self.1, cast(self, volume.clone()));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![voxel_volume::port("volume")],
        outputs: vec![ray_query::port("query")],
        knobs: Rules::knobs(),
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("cast", Domain::Open)
        }],
        code: vec![("scalar", concat!(module_path!(), "::{cast}"))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        cases: Rules::cases(),
        ..Component::new(
            "Reference: the nearest of every non-empty cell's box along the ray.",
            mr_core::node_maker(|k| Box::new(Node(Allowed::of(k), k.output_holds(0, ray_query::ORIENTATION)))),
        )
    }
}
