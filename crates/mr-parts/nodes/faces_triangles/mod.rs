//! Triangles made of faces, with the view whose requested features (textures) they are made
//! with.
use crate::edges::{camera_data, faces, the_world::materials, triangles};
use mr_core::MetaField;

mr_core::node_type! {
    FacesTriangles: "Triangles made of faces: two for each face, in the faces' order, the corners of its square wound to face as it does, its material kept.";
    takes { faces: faces::Value, view: camera_data::View }
    may_take { pictures: materials::pictures::Value }
    gives { triangles: triangles::Value }
    of { triangles: [faces] }
    form: &[MetaField::IS_COMPARED],
}
