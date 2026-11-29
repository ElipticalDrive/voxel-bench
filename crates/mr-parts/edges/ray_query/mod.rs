//! A ray query: asked along a ray, answers with the first hit.
use std::sync::Arc;

use mr_core::Ray;

/// Where a ray first meets the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// Distance along the ray, in units of its direction.
    pub t: f32,
    /// The cell hit.
    pub cell: [i32; 3],
    /// The outward normal of the face entered (all zero if the ray starts inside the cell).
    pub normal: [i8; 3],
    pub material: u16,
}

pub trait RayQuery {
    /// The first hit with `0 <= t <= tmax`, if any.
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit>;
}

/// What a ray-query edge carries.
pub type Value = Arc<dyn RayQuery + Send + Sync>;

pub fn observers() -> Vec<mr_core::Observer> {
    vec![]
}
