//! A probe of point sets for the checks of components, judging them by the cells they stand in:
//! each point is put in its cell, each side of a cell with no point's cell across it is a face,
//! and the faces are shown as `faces_probe` shows a set: one ray per pixel from outside the box
//! of every cell (where all is empty), at a random point inside it; the nearest face turned
//! towards the ray, and how many points stand in its cell. Order does not show, nor do cells
//! hidden behind others (the edge allows them), but a missing, misplaced or repeated visible
//! cell does. Cells only visible from inside closed cavities are not reached. `seed` chooses
//! the rays.
use std::sync::Arc;

use crate::edges::{
    camera_data,
    faces::Sample,
    field::{self, Field},
    points,
};
use crate::probe;
use mr_core::Component;

pub type Is<'s> = crate::nodes::points_samples::PointsSamples<'s>;

pub fn component() -> Component {
    let samples = field::port::<Sample>("samples");
    let ports = [points::port("points"), camera_data::port("view"), samples];
    probe::component(
        "Samples a point set by rays from outside it: the nearest side of a cell stood in each \
         meets, and the cell's copies.",
        ports,
        (&camera_data::PIXELS, "scalar"),
        |v: &points::Value| probe::seen_cells(v.iter().map(|p| (p.cell(), p.material))),
        |hits| Arc::new(Field { values: hits.into_iter().map(Sample::from).collect() }),
    )
}
