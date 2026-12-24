//! Makes the share of light each of a world's materials lets through.
use crate::edges::the_world::materials::transmission;
use mr_core::MetaField;

mr_core::node_type! {
    TransmissionSource: "Makes the share of light each material lets through.";
    takes {}
    gives { transmission: transmission::Value }
    form: &[MetaField::IS_SOURCE],
}
