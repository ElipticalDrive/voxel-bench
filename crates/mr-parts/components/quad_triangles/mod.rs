//! The reference of quads made into triangles: for quad `i` two triangles, `2i` and `2i + 1`,
//! the corners of its rectangle, each winding tried and turned by the cross product in `f64`
//! ([`triangles::reference::rectangle`]); the quad's material kept. The order of the list is the
//! quads' order: compared as the triangles type measures, triangle by triangle.
mod known;

use crate::edges::{quads, triangles};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

/// `held`: the parts its triangles are asked to hold. It gives none, so each holds its value of
/// none (a value shown is asked to hold every part of its type).
struct Node {
    held: u32,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let set: quads::Value = io.input::<quads::Value>(0).clone();
        let out: Vec<_> = set.iter().flat_map(|q| triangles::reference::rectangle(q.cell, q.normal, q.extent, q.material)).collect();
        triangles::give(io, 0, self.held, out, |_, _| None);
    }
}

pub type Is<'s> = crate::nodes::quads_triangles::QuadsTriangles<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![quads::port("quads")],
        outputs: vec![triangles::port("triangles")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::Emit }],
            apis: vec!["scalar"],
            ..FnDecl::new("triangles", Domain::Once)
        }],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: two triangles to each quad, the winding tried and turned by the cross product.",
            mr_core::node_maker(|k| Box::new(Node { held: triangles::held_out(k, 0) })),
        )
    }
}
