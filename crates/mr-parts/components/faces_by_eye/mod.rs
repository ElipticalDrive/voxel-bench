//! The reference of the faces a viewpoint can see the front of: each face in turn, kept where
//! the sign of its normal times (the eye's coordinate along its axis minus its plane's) is not
//! negative; in the order given.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera_data::{self, View},
    faces,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

struct Node;

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let set: &faces::Value = io.input(0);
        let view: &View = io.input(1);
        let kept = set
            .iter()
            .filter(|f| {
                let a = f.axis();
                let plane = f.cell[a] as f32 + (f.normal[a] > 0) as i32 as f32;
                f32::from(f.normal[a]) * (view.eye[a] - plane) >= 0.0
            })
            .copied()
            .collect();
        io.put::<faces::Value>(0, Arc::new(kept));
    }
}

pub type Is<'s> = crate::nodes::faces_directed::FacesDirected<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![faces::port("faces"), camera_data::port("view")],
        outputs: vec![faces::port("faces")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::Input { input: 1, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::Emit }],
            apis: vec!["scalar"],
            ..FnDecl::new("kept", Domain::Once)
        }],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: each face kept where the eye is on its front side or in its plane.",
            mr_core::node_maker(|_| Box::new(Node)),
        )
    }
}
