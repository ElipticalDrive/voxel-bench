//! Makes instances.
use crate::edges::instances;
use mr_core::MetaField;

mr_core::node_type! {
    InstancesSource: "Makes instances.";
    takes {}
    gives { instances: instances::Value }
    form: &[MetaField::IS_SOURCE],
}
