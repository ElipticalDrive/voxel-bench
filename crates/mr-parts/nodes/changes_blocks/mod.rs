//! The boxes of a world kept up to date by its changes.
use crate::edges::{blocks, the_world::geometry};
use mr_core::MetaField;

mr_core::node_type! {
    ChangesBlocks: "The boxes of a world kept up to date by its changes: boxes of whole cells, of one material each, in any cut, covering at least the solid cells it can be seen through.";
    takes { changes: geometry::Value }
    gives { blocks: blocks::Value }
    form: &[MetaField::IS_COMPARED],
}
