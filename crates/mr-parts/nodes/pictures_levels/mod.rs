//! Makes the levels of means of a world's textures.
use crate::edges::the_world::materials::{levels, pictures};
use mr_core::MetaField;

mr_core::node_type! {
    PicturesLevels: "Makes the levels of means of a world's textures.";
    takes { pictures: pictures::Value }
    gives { levels: levels::Value }
    form: &[MetaField::IS_COMPARED],
}
