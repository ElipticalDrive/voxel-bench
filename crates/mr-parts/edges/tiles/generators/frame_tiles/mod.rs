//! The output's frame, of the size the camera data gives, cut into square tiles of a knob's
//! size (the last row and column cut short), row by row. The only node of its type, so its
//! type's reference: what the tiles must be is stated by its known answers.
use std::sync::Arc;

use crate::edges::{
    camera_data::{self, View},
    tiles::{self, Tile},
};
use mr_core::known::{Expect, Frame, Known, given};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Read, Write};

struct Node {
    size: u32,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let size: View = *io.input(0);
        let (w, h, s) = (size.w, size.h, self.size);
        let tiles = (0..h.div_ceil(s))
            .flat_map(|ty| (0..w.div_ceil(s)).map(move |tx| (tx * s, ty * s)))
            .map(|(x0, y0)| Tile { x0, y0, x1: (x0 + s).min(w), y1: (y0 + s).min(h) })
            .collect();
        io.put::<tiles::Value>(0, Arc::new(tiles));
    }
}

/// Known answers, at the default tile edge, 64 pixels.
fn answers() -> Vec<Known> {
    let tile = |x0, y0, x1, y1| Tile { x0, y0, x1, y1 };
    let case = |name, w, h, tiles: Vec<Tile>| Known {
        name,
        at: vec![],
        frames: vec![Frame { inputs: vec![given(View { w, h, ..View::EMPTY })], expect: vec![Some(Expect::stored(Arc::new(tiles) as tiles::Value))] }],
    };
    vec![
        case("a frame smaller than a tile: one tile, cut short", 5, 3, vec![tile(0, 0, 5, 3)]),
        case("a row of tiles, the last cut short", 130, 64, vec![tile(0, 0, 64, 64), tile(64, 0, 128, 64), tile(128, 0, 130, 64)]),
        case("rows top to bottom, the last cut short", 64, 65, vec![tile(0, 0, 64, 64), tile(0, 64, 64, 65)]),
        case("no pixels: no tiles", 0, 0, vec![]),
    ]
}

/// The reference, as the component of its node type declares it.
pub fn reference() -> Component {
    Component {
        inputs: vec![camera_data::port("view")],
        outputs: vec![tiles::port("tiles")],
        knobs: vec![KnobDecl { name: "size", default: Some(64.0), doc: "edge of a tile, pixels (at least 1)", step: 1.0, ..Default::default() }],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::Emit }],
            apis: vec!["scalar"],
            ..FnDecl::new("tiles", Domain::Once)
        }],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(answers),
        ..Component::new(
            "The output's frame as square tiles, row by row.",
            mr_core::node_maker(|k| Box::new(Node { size: (k.get("size") as u32).max(1) })),
        )
    }
}

pub type Is<'s> = crate::nodes::view_tiles::ViewTiles<'s>;

/// The generator the type lists: the reference itself, so that its known answers vouch for what
/// it feeds.
pub fn component() -> Component {
    Component { meta: &[("is", "generator")], ..reference() }
}
