//! Known answers: those shared by its node type ([`crate::nodes::face_hits::known`], no two faces
//! equally near), and what each mode of its case `tie` decides, derived by hand.
use crate::edges::{camera_data::View, faces::Face, ray_query};
use crate::nodes::face_hits::known;
use mr_core::Ray;
use mr_core::known::Known;

pub fn answers() -> Vec<Known> {
    // Three faces -z in the plane z = 2, listed as here. The corner (1, 1) is a corner of each
    // one's square (edges included): x 1..2, y 0..1; x 0..1, y 0..1; x 0..1, y 1..2. From z = -1
    // along +z the ray through it meets all three at t = 3. The shared order is by cell (z, y, x):
    // [0, 0, 2] (material 2), then [1, 0, 2] (1), then [0, 1, 2] (3).
    let cells = [[1, 0, 2], [0, 0, 2], [0, 1, 2]];
    // `kept`: the index in the set of the face met; its material is one more.
    let met = |at: Vec<(&'static str, &'static str)>, kept: usize| {
        let set = cells.iter().zip(1..).map(|(&cell, material)| Face { cell, normal: [0, 0, -1], material }).collect();
        let ray = Ray { origin: [1.0, 1.0, -1.0], dir: [0.0, 0.0, 1.0] };
        let want = ray_query::axis_hit(3.0, cells[kept], [0, 0, -1], kept as u16 + 1);
        Known { at, ..known::case("three faces met at once", View { w: 1, h: 1, ..View::EMPTY }, vec![ray], set, vec![want]) }
    };
    let decided = [("ordered", 1), ("first", 0), ("last", 2)].map(|(mode, kept)| met(vec![("tie", mode)], kept));
    // Free, each is the answer of its rank in the order of the set, the last again past it.
    let free = [("0", 0), ("1", 1), ("2", 2), ("3", 2)].map(|(rank, kept)| met(vec![("tie", "any"), ("rank", rank)], kept));
    known::answers().into_iter().chain(decided).chain(free).collect()
}
