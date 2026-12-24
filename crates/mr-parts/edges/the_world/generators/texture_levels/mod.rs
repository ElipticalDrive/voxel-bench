//! The levels of means of a world's textures, once each time they change: of each texture its
//! levels, each half the size of the one before, a texel the exact mean of the 2 by 2 under it
//! (an odd size's last column or row averaged alone), down to one texel, as the levels type
//! states them (`levels::made`). What the shaders taking pictures read to show a texture far
//! away by the mean of its texels under the pixel, with the feature mip levels. The levels are
//! made by their definition: it is the reference of its type.
mod known;

use std::sync::Arc;

use crate::edges::the_world::{self, materials::{levels, pictures}};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

struct Node;

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let made = levels::made(io.input::<pictures::Value>(0));
        io.put::<levels::Value>(0, Arc::new(made));
    }
}

/// The reference, as the component of its node type declares it.
pub fn reference() -> Component {
    Component {
        inputs: vec![the_world::port("pictures").reads("materials.pictures")],
        outputs: vec![levels::output("levels")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["scalar"],
            ..FnDecl::new("levels", Domain::Once)
        }],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "The textures' levels of means, each half the size of the one before, down to one texel.",
            mr_core::node_maker(|_| Box::new(Node)),
        )
    }
}

pub type Is<'s> = crate::nodes::pictures_levels::PicturesLevels<'s>;

/// The generator the type lists: the reference itself, so that its known answers vouch for what
/// it feeds.
pub fn component() -> Component {
    Component { meta: &[("is", "generator")], ..reference() }
}
