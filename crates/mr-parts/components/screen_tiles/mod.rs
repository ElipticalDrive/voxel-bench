//! A frame of the size given cut into square tiles of a knob's size (the last row and column
//! cut short).
use std::sync::Arc;

use crate::edges::{
    frame_size::{self, Size},
    tiles::{self, Tile},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Read, Write};

struct Node {
    size: u32,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let size: Size = *io.input(0);
        let (w, h, s) = (size.w, size.h, self.size);
        let tiles = (0..h.div_ceil(s))
            .flat_map(|ty| (0..w.div_ceil(s)).map(move |tx| (tx * s, ty * s)))
            .map(|(x0, y0)| Tile { x0, y0, x1: (x0 + s).min(w), y1: (y0 + s).min(h) })
            .collect();
        io.put::<tiles::Value>(0, Arc::new(tiles));
    }
}

pub fn component() -> Component {
    Component {
        doc: "A frame of the size given as square tiles.",
        inputs: vec![frame_size::port("size")],
        outputs: vec![tiles::port("tiles")],
        knobs: vec![KnobDecl { name: "size", default: 64.0, doc: "edge of a tile, pixels (at least 1)", modes: &[] }],
        functions: vec![FnDecl {
            name: "tiles",
            domain: Domain::Once,
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::Emit }],
            pure: true,
            apis: vec!["scalar"],
        }],
        new: |k| Box::new(Node { size: (k.get("size") as u32).max(1) }),
        code: vec![],
        role: mr_core::Role::Technique,
        known: mr_core::known::none,
    }
}
