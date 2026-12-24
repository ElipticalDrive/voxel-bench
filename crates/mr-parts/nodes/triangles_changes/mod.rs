//! A mesh voxelised: the cells its triangles cover, kept as changes to the world, so that every
//! storage built from world changes takes meshes.
use crate::edges::{the_world::geometry, triangles};
use mr_core::{EdgeOf, MetaField, NodeType};

/// Which cells a mesh stands for: those its `surface` passes through.
const FILL: MetaField = MetaField {
    name: "fill",
    doc: "Which cells a mesh stands for; the values are those its references state, each its own.",
    subtype: true,
    ..MetaField::NONE
};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "The cells the triangles cover, as changes since the last run: each covered cell set to the material of the first-listed triangle covering it, each cell covered at the last run and not now set to 0, a cell whose material is unchanged not listed; sorted by (z, y, x).",
        inputs: vec![EdgeOf::of::<triangles::Value>()],
        outputs: vec![EdgeOf::of::<geometry::Value>()],
        form: &[MetaField::IS_COMPARED, FILL],
        ..Default::default()
    }
}
