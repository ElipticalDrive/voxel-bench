//! Known answers: those shared by its node type ([`crate::nodes::points_hits::known`]), and what
//! each mode of its case `tie` decides, derived by hand.
use crate::edges::{points::Point, ray_query};
use crate::nodes::points_hits::known;
use mr_core::Ray;
use mr_core::known::Known;

pub fn answers() -> Vec<Known> {
    // Cubes of side 1 about (1.5, 0.5, 0.5) (cell [1, 0, 0], material 1) and (0.5, 0.5, 0.5) (cell
    // [0, 0, 0], 2): the ray along +z from z = -1 at x = 1, half a cube from either centre, comes
    // nearest both at t = 1.5. By (z, y, x) the second is the lesser.
    let ties = [("ordered", "0", 1), ("first", "0", 0), ("any", "0", 0), ("any", "1", 1), ("any", "2", 1)].map(|(mode, rank, kept)| {
        let set = [1.5, 0.5].iter().zip(1..).map(|(&x, material)| Point { centre: [x, 0.5, 0.5], size: 1.0, material }).collect();
        let ray = Ray { origin: [1.0, 0.5, -1.0], dir: [0.0, 0.0, 1.0] };
        let want = ray_query::axis_hit(1.5, [1 - kept, 0, 0], [0, 0, -1], kept as u16 + 1);
        known::one("two points equally near", vec![("tie", mode), ("rank", rank)], ray, set, want)
    });
    known::answers().into_iter().chain(ties).collect()
}
