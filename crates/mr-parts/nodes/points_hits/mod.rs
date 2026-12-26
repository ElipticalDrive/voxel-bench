//! Points seen through a camera: the hit of each sample of a view.
pub(crate) mod known;

use crate::edges::{camera, camera_data, points, ray_query};
use mr_core::{Case, MetaField, Mode};

/// Points seen at equal t: the one whose cell is least by (z, y, x), the first of the set as
/// given, or any of them: met where a camera's rays run in the plane between two layers of cells.
pub const TIE: Case = Case {
    name: "tie",
    doc: "of points seen at equal t: 0 the least cell by (z, y, x), 1 the first given, 2 any",
    answers: &[Mode { value: 0.0, name: "ordered" }, Mode { value: 1.0, name: "first" }],
    any: ray_query::any(2.0),
    made: &[camera::BETWEEN, camera_data::ODD],
};

mr_core::node_type! {
    PointsHits: "Points seen through a camera: the hit of each sample of a view.";
    takes { points: points::Value, camera: camera::Value, view: camera_data::View }
    gives { hits: ray_query::laid::Value }
    of { hits: [points] }
    cases { TIE }
    form: &[MetaField::IS_COMPARED],
}
