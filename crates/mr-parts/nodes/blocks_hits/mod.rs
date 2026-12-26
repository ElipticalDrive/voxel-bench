//! Blocks seen through a camera: the hit of each sample of a view.
pub(crate) mod known;

use crate::edges::{blocks, camera, camera_data, ray_query};
use mr_core::{Case, MetaField, Mode};

/// Boxes entered at equal t: the first by the faces' shared order ([`crate::edges::faces::tie_key`]) of the face
/// entered, the first of the set as given, or any of them.
pub const TIE: Case = Case {
    name: "tie",
    doc: "of boxes entered at equal t: 0 by the shared order, 1 the first given, 2 any",
    answers: &[Mode { value: 0.0, name: "ordered" }, Mode { value: 1.0, name: "first" }],
    any: ray_query::any(2.0),
    ..Case::NONE
};

mr_core::node_type! {
    BlocksHits: "Blocks seen through a camera: the hit of each sample of a view.";
    takes { blocks: blocks::Value, camera: camera::Value, view: camera_data::View }
    gives { hits: ray_query::laid::Value }
    of { hits: [blocks] }
    cases { TIE, camera::EDGE }
    form: &[MetaField::IS_COMPARED],
}
