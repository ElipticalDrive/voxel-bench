//! Makes the textures of the materials' faces.
use crate::edges::the_world::materials::pictures;
use mr_core::MetaField;

mr_core::node_type! {
    PicturesSource: "Makes the textures of the materials' faces.";
    takes {}
    gives { pictures: pictures::Value }
    form: &[MetaField::IS_SOURCE],
}
