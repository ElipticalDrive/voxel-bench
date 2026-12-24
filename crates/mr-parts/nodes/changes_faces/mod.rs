//! The faces of a world kept up to date by its changes.
use crate::edges::{faces, the_world::geometry};
use mr_core::MetaField;

mr_core::node_type! {
    ChangesFaces: "The faces of a world kept up to date by its changes.";
    takes { changes: geometry::Value }
    gives { faces: faces::Value }
    form: &[MetaField::IS_COMPARED],
}
