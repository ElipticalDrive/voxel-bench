//! A generator of world changes stated by its knobs, for tests that plant a world: two boxes of
//! cells, `a` and `b`, each its cells from the corner (`a_x0`, `a_y0`, `a_z0`) up to but not
//! including (`a_x1`, `a_y1`, `a_z1`) set to `a_material` (0: no box), `b`'s after `a`'s (so
//! where they overlap `b`'s material stands). Its first frame: every cell of both boxes, `a`'s
//! first, each row along x, rows along y, layers along z; each frame after: no change. A list of
//! cells is given as boxes because knobs are numbers.
use std::sync::Arc;

use crate::edges::the_world::geometry::{self, Change};
use mr_core::{Component, Domain, DynNode, FnDecl, Io, KnobDecl, Knobs, Out, Read, Write};

/// A box: its lower corner, its upper corner (not included), its material.
type Planted = ([i32; 3], [i32; 3], u16);

struct Node {
    boxes: [Planted; 2],
    frame: u32,
}

/// The cells of `boxes`, in order.
pub fn cells(boxes: &[Planted]) -> Vec<Change> {
    let mut out = vec![];
    for &(lo, hi, material) in boxes.iter().filter(|b| b.2 != 0) {
        for z in lo[2]..hi[2] {
            for y in lo[1]..hi[1] {
                for x in lo[0]..hi[0] {
                    out.push(Change { cell: [x, y, z], material });
                }
            }
        }
    }
    out
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let changes = if self.frame == 0 { cells(&self.boxes) } else { vec![] };
        self.frame += 1;
        io.put::<geometry::Value>(0, Arc::new(changes));
    }
}

const NAMES: [[&str; 7]; 2] = [
    ["a_x0", "a_y0", "a_z0", "a_x1", "a_y1", "a_z1", "a_material"],
    ["b_x0", "b_y0", "b_z0", "b_x1", "b_y1", "b_z1", "b_material"],
];

pub type Is<'s> = crate::nodes::changes_source::ChangesSource<'s>;

pub fn component() -> Component {
    // By default a floor of 8 x 8 cells (a) and one cell on it (b).
    let defaults = [[0.0, 0.0, 0.0, 8.0, 1.0, 8.0, 1.0], [3.0, 1.0, 3.0, 4.0, 2.0, 4.0, 2.0]];
    let docs = ["lower corner x", "lower corner y", "lower corner z", "upper corner x (not included)", "upper corner y (not included)", "upper corner z (not included)", "material (0: no box)"];
    let knobs = (0..2).flat_map(|b| (0..7).map(move |k| KnobDecl { name: NAMES[b][k], default: Some(defaults[b][k]), doc: docs[k], ..Default::default() })).collect();
    Component {
        outputs: vec![crate::edges::the_world::port("changes").gives("geometry")],
        knobs,
        functions: vec![FnDecl {
            reads: vec![Read::State],
            writes: vec![Write::State, Write::Output { port: 0, how: Out::Emit }],
            apis: vec!["scalar"],
            ..FnDecl::new("changes", Domain::Once)
        }],
        meta: &[("is", "generator")],
        ..Component::new(
            "Two boxes of cells stated by its knobs, given once: for tests that plant a world, which state what they want in it; no edge type lists it, so no check is fed by it.",
            mr_core::node_maker(|k: &Knobs| {
                let boxed = |b: usize| {
                    let v = |i: usize| k.get(NAMES[b][i]) as i32;
                    ([v(0), v(1), v(2)], [v(3), v(4), v(5)], k.get(NAMES[b][6]).clamp(0.0, 65535.0) as u16)
                };
                Box::new(Node { boxes: [boxed(0), boxed(1)], frame: 0 })
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Known answers: a box of 2 x 1 x 1 then a cell overlapping it, in order; a box of
    /// material 0 or no extent gives nothing.
    #[test]
    fn boxes_give_their_cells_in_order() {
        let got = cells(&[([0, 0, 0], [2, 1, 1], 1), ([1, 0, 0], [2, 1, 1], 2), ([0; 3], [5; 3], 0), ([0; 3], [0, 3, 3], 4)]);
        let want = [([0, 0, 0], 1), ([1, 0, 0], 1), ([1, 0, 0], 2)].map(|(cell, material)| Change { cell, material });
        assert_eq!(got, want);
    }
}
