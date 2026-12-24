//! A probe of block sets for the checks of components, judging them by the cells they cover: the
//! blocks are cut into cells, each side of a cell with no covered cell across it is a face, and
//! the faces are shown as `faces_probe` shows a set: one ray per pixel from outside the box of
//! every cell (where all is empty), at a random point inside it; the nearest face turned
//! towards the ray, and how many times its cell is covered. Order does not show, nor does the
//! cut, but a missing, misplaced or repeated visible cell does. Cells only visible from inside
//! closed cavities are not reached. `seed` chooses the rays.
use std::sync::Arc;

use crate::edges::{
    camera_data,
    faces::Sample,
    field::{self, Field},
    blocks,
};
use crate::probe;
use mr_core::Component;

pub type Is<'s> = crate::nodes::blocks_samples::BlocksSamples<'s>;

pub fn component() -> Component {
    let samples = field::port::<Sample>("samples");
    let ports = [blocks::port("blocks"), camera_data::port("view"), samples];
    probe::component(
        "Samples a block set by rays from outside it: the nearest side of a covered cell each \
         meets, and the cell's copies.",
        ports,
        (&camera_data::PIXELS, "scalar"),
        |v: &blocks::Value| probe::seen_cells(v.iter().flat_map(|b| b.covers())),
        |hits| Arc::new(Field { values: hits.into_iter().map(Sample::from).collect() }),
    )
}
