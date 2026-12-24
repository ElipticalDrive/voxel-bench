//! Makes materials.
use crate::edges::the_world::materials;
use mr_core::MetaField;

mr_core::node_type! {
    MaterialsSource: "Makes materials.";
    takes {}
    gives { materials: materials::Value }
    form: &[MetaField::IS_SOURCE],
}
