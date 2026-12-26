//! Faces seen through a camera: the hit of each sample of a view.
pub(crate) mod known;

use crate::edges::{camera, camera_data, faces, ray_query};
use mr_core::{Case, MetaField, Mode};

/// Faces met at equal t (a nearest-wins scatter's tie): the first by the faces' shared order
/// ([`faces::tie_key`]), the first or the last of the set as given, or any of them.
pub const TIE: Case = Case {
    name: "tie",
    doc: "of faces met at equal t: 0 by the shared order, 1 the first given, 2 the last given, 3 any (the one of `rank`)",
    answers: &[Mode { value: 0.0, name: "ordered" }, Mode { value: 1.0, name: "first" }, Mode { value: 2.0, name: "last" }],
    any: ray_query::any(3.0),
    made: &[camera::BETWEEN, camera_data::ODD],
};

/// A ray that without rounding ([`camera::Camera::exact`]) meets an edge of faces exactly: the
/// side it falls on as it is cast (rounded), or any: that and what a ray sees that passes the
/// edge on each side of it, the face there, or past an outer edge what lies behind. A ray beside
/// an edge, however little, is no such ray. Met by the values made for [`TIE`]: those cameras send
/// rays along edges too.
pub const EDGE: Case = Case {
    name: "edge",
    doc: "of a ray meeting an edge of faces exactly: 0 the side it falls on as cast, 1 any side (the one of `rank`)",
    answers: &[Mode { value: 0.0, name: "cast" }],
    any: ray_query::any(1.0),
    ..Case::NONE
};

mr_core::node_type! {
    FaceHits: "Faces seen through a camera: the hit of each sample of a view.";
    takes { faces: faces::Value, camera: camera::Value, view: camera_data::View }
    gives { hits: ray_query::laid::Value }
    of { hits: [faces] }
    cases { TIE, EDGE }
    form: &[MetaField::IS_COMPARED],
}
