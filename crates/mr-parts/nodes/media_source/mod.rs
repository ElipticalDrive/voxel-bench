//! Makes a world's media.
use crate::edges::the_world::lighting::media;
use mr_core::MetaField;

mr_core::node_type! {
    MediaSource: "Makes a world's media.";
    takes {}
    gives { media: media::Value }
    form: &[MetaField::IS_SOURCE],
}
