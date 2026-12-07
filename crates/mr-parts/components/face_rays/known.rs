//! Known answers, derived by hand: each pixel holds the nearest face its camera ray meets from
//! the face's front (the side its normal points to) up to t = 1000, a miss where none. A face
//! of cell `[x, y, z]` with normal -z lies in the plane z = cell z, with +z in z = cell z + 1
//! (likewise for x, y), covering the cell's square there; a ray of unit direction along an
//! axis meets that plane at `t = |plane - origin|`.
//! A hit's place on the face: from it and its ray (`ray_query::placed_along`), as produced.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Rays},
    faces::{self, Face},
    field::{self, Field},
    ray_query::{self, Hit, Full},
};
use mr_core::known::{Expect, Frame, Known, given};
use crate::edges::camera_data::View;
use mr_core::Ray;

fn case(name: &'static str, screen: View, rays: Vec<Ray>, set: Vec<Face>, hits: Vec<Hit<Full>>) -> Known {
    let hits = ray_query::placed_along(hits, &rays);
    let cam: camera::Value = Arc::new(Rays(rays));
    let set: faces::Value = Arc::new(set);
    let want: field::Value<Hit<Full>> = Arc::new(Field { values: hits });
    Known { name, frames: vec![Frame { inputs: vec![given(cam), given(set), given(screen)], expect: vec![Some(Expect::stored(want))] }] }
}

pub fn answers() -> Vec<Known> {
    let face = |cell, normal, material| Face { cell, normal, material };
    let ray = |origin, dir| Ray { origin, dir };
    vec![
        // F1 [0,0,2] -z in z = 2; F2 [0,0,5] -z in z = 5; F3 [0,0,0] +z in z = 1; F4 [5,0,2000]
        // -z in z = 2000. All but F4 cover x, y 0..1; F4 covers x 5..6.
        case(
            "the nearer front face; a back face passed; beyond t = 1000",
            View { w: 3, h: 1, ..View::EMPTY },
            vec![
                // From z = -1 along +z: F3's back (passed), F1 at t = 3, F2 at t = 6: F1.
                ray([0.5, 0.5, -1.0], [0.0, 0.0, 1.0]),
                // From z = 10 along -z: F1, F2 seen from behind; F3's front at t = 9.
                ray([0.5, 0.5, 10.0], [0.0, 0.0, -1.0]),
                // At x = 5.5 along +z: F4's front at t = 2001 > 1000: a miss.
                ray([5.5, 0.5, -1.0], [0.0, 0.0, 1.0]),
            ],
            vec![face([0, 0, 2], [0, 0, -1], 1), face([0, 0, 5], [0, 0, -1], 2), face([0, 0, 0], [0, 0, 1], 3), face([5, 0, 2000], [0, 0, -1], 4)],
            vec![
                ray_query::axis_hit(3.0, [0, 0, 2], [0, 0, -1], 1),
                ray_query::axis_hit(9.0, [0, 0, 0], [0, 0, 1], 3),
                Hit::MISS,
            ],
        ),
        // G1 [0,0,3] -x in x = 0, G2 [3,0,3] -x in x = 3, both covering y 0..1, z 3..4.
        case(
            "along x, the nearer of two",
            View { w: 1, h: 1, ..View::EMPTY },
            // From x = -2 along +x at z = 3.5: G1 at t = 2, G2 at t = 5.
            vec![ray([-2.0, 0.5, 3.5], [1.0, 0.0, 0.0])],
            vec![face([3, 0, 3], [-1, 0, 0], 5), face([0, 0, 3], [-1, 0, 0], 2)],
            vec![ray_query::axis_hit(2.0, [0, 0, 3], [-1, 0, 0], 2)],
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three faces in one place (materials 1, 2, 3), met at t = 3: where a tie is free each is the
    /// answer of its rank in the order of the set, the last again past it.
    #[test]
    fn a_free_ties_answers_by_rank() {
        for (rank, material) in [1, 2, 3, 3].into_iter().enumerate() {
            let mut c = super::super::component();
            for k in &mut c.knobs {
                match k.name {
                    "tie" => k.default = 3.0,
                    "rank" => k.default = rank as f64,
                    _ => {}
                }
            }
            let set = [1, 2, 3].map(|material| Face { cell: [0, 0, 2], normal: [0, 0, -1], material }).to_vec();
            let ray = Ray { origin: [0.5, 0.5, -1.0], dir: [0.0, 0.0, 1.0] };
            let known = case("free", View { w: 1, h: 1, ..View::EMPTY }, vec![ray], set, vec![ray_query::axis_hit(3.0, [0, 0, 2], [0, 0, -1], material)]);
            mr_core::known::run(&c, &known).unwrap_or_else(|e| panic!("rank {rank}: {e}"));
        }
    }
}
