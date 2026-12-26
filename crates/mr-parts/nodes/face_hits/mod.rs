//! Faces seen through a camera: the hit of each sample of a view.
pub(crate) mod known;

use crate::edges::{camera, camera_data, faces, ray_query};
use mr_core::{Case, MetaField, Mode};

/// Faces met at equal t (a nearest-wins scatter's tie): the first by the faces' shared order
/// ([`faces::tie_key`]), the first or the last of the set as given, or any of them. The values
/// made for it meet [`camera::EDGE`] too: those cameras send rays along edges.
pub const TIE: Case = Case {
    name: "tie",
    doc: "of faces met at equal t: 0 by the shared order, 1 the first given, 2 the last given, 3 any (the one of `rank`)",
    answers: &[Mode { value: 0.0, name: "ordered" }, Mode { value: 1.0, name: "first" }, Mode { value: 2.0, name: "last" }],
    any: ray_query::any(3.0),
    made: &[camera::BETWEEN, camera_data::ODD],
};

mr_core::node_type! {
    FaceHits: "Faces seen through a camera: the hit of each sample of a view.";
    takes { faces: faces::Value, camera: camera::Value, view: camera_data::View }
    gives { hits: ray_query::laid::Value }
    of { hits: [faces] }
    cases { TIE, camera::EDGE }
    form: &[MetaField::IS_COMPARED],
}
