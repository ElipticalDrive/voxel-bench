//! A probe of quad sets for the checks of components, judging them by the faces they cover: the quads
//! are cut into their faces, which are shown as `faces_probe` shows a set: one ray
//! per pixel from outside the box of every face's cell (where all is empty), at a random point
//! inside it; the nearest face turned towards the ray, and how many times the set holds it.
//! Order does not show, nor do faces hidden behind others (the edge allows them), but a
//! missing, misplaced or repeated visible face does. Faces only visible from inside closed
//! cavities are not reached. `seed` chooses the rays.
use std::sync::Arc;

use crate::edges::{
    camera_data,
    faces::Sample,
    field::{self, Field},
    quads,
};
use crate::probe;
use mr_core::Component;

pub type Is<'s> = crate::nodes::quads_samples::QuadsSamples<'s>;

pub fn component() -> Component {
    let samples = field::port::<Sample>("samples");
    let ports = [quads::port("quads"), camera_data::port("view"), samples];
    probe::component(
        "Samples a quad set by rays from outside it: the nearest face of those it covers each \
         meets, and its copies.",
        ports,
        (&camera_data::PIXELS, "scalar"),
        |v: &quads::Value| {
            let covered = v.iter().flat_map(|q| q.covers());
            probe::seen(covered)
        },
        |hits| Arc::new(Field { values: hits.into_iter().map(Sample::from).collect() }),
    )
}
