//! Known answers: those shared by its node type ([`crate::nodes::face_hits::known`], no two faces
//! equally near), and what each mode of its cases `tie` and `edge` decides, derived by hand.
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
    known::answers().into_iter().chain(decided).chain(free).chain(edges()).collect()
}

/// Rays along +z from z = -1 through edges of faces -z, x 0..1 or 1..2 and y 0..1 each.
fn edges() -> Vec<Known> {
    let ray = |x: f32, y: f32| Ray { origin: [x, y, -1.0], dir: [0.0, 0.0, 1.0] };
    // The faces by their cells, the material one more than the place in the set.
    let met = |name, mode: &'static str, rank: &'static str, ray: Ray, cells: &[[i32; 3]], kept: Option<usize>| {
        let set = cells.iter().zip(1..).map(|(&cell, material)| Face { cell, normal: [0, 0, -1], material }).collect();
        let at = vec![("edge", mode), ("rank", rank)];
        let want = kept.map_or(ray_query::Hit::MISS, |k| ray_query::axis_hit((cells[k][2] + 1) as f32, cells[k], [0, 0, -1], k as u16 + 1));
        Known { at, ..known::case(name, View { w: 1, h: 1, ..View::EMPTY }, vec![ray], set, vec![want]) }
    };
    // x = 1 is the edge of a near face (z = 2, t = 3), and behind it that of a farther one on the
    // other side (z = 5, t = 6): cast, the nearer, edges included; else either.
    let step = [[0, 0, 2], [1, 0, 5]];
    // The same with nothing behind: a miss is the other side.
    let end = [[0, 0, 2]];
    // The edge between two faces of one plane, a wall behind both: no side sees the wall.
    let seam = [[0, 0, 2], [1, 0, 2], [0, 0, 5], [1, 0, 5]];
    // On the edge, and the least step of f32 beside it, within the near face.
    let (on, beside) = (ray(1.0, 0.5), ray(1.0f32.next_down(), 0.5));
    let of = |name, ray, cells: &[[i32; 3]], kept: [Option<usize>; 3]| {
        [("cast", "0"), ("any", "0"), ("any", "1")].into_iter().zip(kept).map(|((mode, rank), kept)| met(name, mode, rank, ray, cells, kept)).collect::<Vec<_>>()
    };
    [
        of("an edge before a farther face", on, &step, [Some(0), Some(0), Some(1)]),
        of("an edge before nothing", on, &end, [Some(0), Some(0), None]),
        of("an edge two faces of a plane share", on, &seam, [Some(0), Some(0), Some(1)]),
        vec![met("an edge two faces of a plane share, no third answer", "any", "2", on, &seam, Some(1))],
        of("a rounding step beside an edge", beside, &step, [Some(0); 3]),
    ]
    .into_iter()
    .flatten()
    .collect()
}
