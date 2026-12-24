//! Makes a world's list of lights.
use crate::edges::the_world::lighting::lights;
use mr_core::MetaField;

mr_core::node_type! {
    LightListSource: "Makes a world's list of lights.";
    takes {}
    gives { lights: lights::Value }
    form: &[MetaField::IS_SOURCE],
}
