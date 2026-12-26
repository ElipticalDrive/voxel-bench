//! The faces whose front a viewpoint can be on.
use crate::edges::{camera_data, faces};
use mr_core::MetaField;

mr_core::node_type! {
    FacesDirected: "The faces whose front the viewpoint (the view's eye) can be on: a face is kept where the eye is on the side its normal points to of its plane, or in it; the others dropped, the kept in the order given.";
    takes { faces: faces::Value, view: camera_data::View }
    gives { faces: faces::Value }
    of { faces: [faces] }
    form: &[MetaField::IS_COMPARED],
}
