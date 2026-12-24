//! The quads of a world kept up to date by its changes.
use crate::edges::{quads, the_world::geometry};
use mr_core::MetaField;

mr_core::node_type! {
    ChangesQuads: "The quads of a world kept up to date by its changes: rectangles of its exposed faces, of one material and normal each, in any cut.";
    takes { changes: geometry::Value }
    gives { quads: quads::Value }
    form: &[MetaField::IS_COMPARED],
}
