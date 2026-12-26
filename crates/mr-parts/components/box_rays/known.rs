//! Known answers: those shared by its node type ([`crate::nodes::blocks_hits::known`]), and what
//! each mode of its cases `tie` and `edge` decides, derived by hand: rays along +z from z = -1
//! onto boxes one cell high, y 0..1.
use crate::edges::{blocks::Block, ray_query};
use crate::nodes::blocks_hits::known;
use mr_core::Ray;
use mr_core::known::Known;

pub fn answers() -> Vec<Known> {
    let ray = |x: f32| Ray { origin: [x, 0.5, -1.0], dir: [0.0, 0.0, 1.0] };
    // Boxes by their least cell and their cells along x, the material one more than the place in
    // the set; `kept`: the box entered, and the x of the cell of it entered.
    let met = |name, at: Vec<(&'static str, &'static str)>, ray: Ray, boxes: &[([i32; 3], u32)], kept: Option<(usize, i32)>| {
        let set = boxes.iter().zip(1..).map(|(&(cell, w), material)| Block { cell, extent: [w, 1, 1], material }).collect();
        let want = kept.map_or(ray_query::Hit::MISS, |(k, x)| {
            let [_, y, z] = boxes[k].0;
            ray_query::axis_hit((z + 1) as f32, [x, y, z], [0, 0, -1], k as u16 + 1)
        });
        known::one(name, at, ray, set, want)
    };
    // The ray at x = 1 enters both boxes at t = 1; the shared order is by cell: the second's.
    let pair = [([1, 0, 0], 1), ([0, 0, 0], 1)];
    let ties = [
        ("ordered", "0", 1), ("first", "0", 0), ("any", "0", 0), ("any", "1", 1), ("any", "2", 1),
    ].map(|(mode, rank, kept)| met("two boxes entered at once", vec![("tie", mode), ("rank", rank)], ray(1.0), &pair, Some((kept, 1 - kept as i32))));
    // x = 1 is the edge of a near box (z 2, t = 3), and behind it that of a farther one on the
    // other side (z 5, t = 6): cast, the nearer, edges included; else either.
    let step: &[_] = &[([0, 0, 2], 1), ([1, 0, 5], 1)];
    // The line between two cells of one box: the lesser as cast, else either.
    let within: &[_] = &[([0, 0, 2], 2)];
    let of = |name, x, boxes: &[([i32; 3], u32)], kept: [Option<(usize, i32)>; 3]| {
        [("cast", "0"), ("any", "0"), ("any", "1")].into_iter().zip(kept).map(|((mode, rank), kept)| met(name, vec![("edge", mode), ("rank", rank)], ray(x), boxes, kept)).collect::<Vec<_>>()
    };
    let edges = [
        of("an edge before a farther box", 1.0, step, [Some((0, 0)), Some((0, 0)), Some((1, 1))]),
        of("an edge before nothing", 1.0, &step[..1], [Some((0, 0)), Some((0, 0)), None]),
        of("the line between two cells of a box", 1.0, within, [Some((0, 0)), Some((0, 0)), Some((0, 1))]),
        // The least step of f32 beside the edge, within the near box.
        of("a rounding step beside an edge", 1.0f32.next_down(), step, [Some((0, 0)); 3]),
    ];
    known::answers().into_iter().chain(ties).chain(edges.into_iter().flatten()).collect()
}
