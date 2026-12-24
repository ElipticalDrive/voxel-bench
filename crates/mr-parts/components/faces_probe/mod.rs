//! A probe of face sets for the checks of components, judging them by what they show: one ray
//! per pixel from outside the box of every face's cell (where all is empty), at a random point
//! inside it; the nearest face turned towards the ray, and how many times the set holds it.
//! Order does not show, nor do faces hidden behind others (the edge allows them), but a
//! missing, misplaced or repeated visible face does. Faces only visible from inside closed
//! cavities are not reached. `seed` chooses the rays.
use std::sync::Arc;

use crate::edges::{
    camera_data,
    faces::{self, Sample},
    field::{self, Field},
};
use crate::probe;
use mr_core::Component;

pub type Is<'s> = crate::nodes::faces_samples::FacesSamples<'s>;

pub fn component() -> Component {
    let samples = field::port::<Sample>("samples");
    let ports = [faces::port("faces"), camera_data::port("view"), samples];
    probe::component(
        "Samples a face set by rays from outside it: the nearest face each meets, and its copies.",
        ports,
        (&camera_data::PIXELS, "scalar"),
        |v: &faces::Value| probe::seen(v.iter().map(|f| (f.cell, f.normal, f.material))),
        |hits| Arc::new(Field { values: hits.into_iter().map(Sample::from).collect() }),
    )
}
