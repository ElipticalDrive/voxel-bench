//! Makes lights.
use crate::edges::the_world::lighting::sky;
use mr_core::MetaField;

mr_core::node_type! {
    LightsSource: "Makes lights.";
    takes {}
    gives { sky: sky::Lights }
    form: &[MetaField::IS_SOURCE],
}
