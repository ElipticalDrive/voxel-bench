//! A list of media of every shape a reader may meet beside one even medium filling all of
//! space, for the checks of the readers of a world's media: a medium filling all of space
//! thinning with height (its extinction (0.04, 0.03, 0.02) at height 0, halving over 4 going
//! up), scattering a share (1, 0.75, 0.5) of it, and after it a box from (-5.75, -2.375,
//! -6.125) to (6.5, 5.875, 5.25) of an even medium of extinction 0.1, the same in each channel,
//! scattering all of it; the same each frame. No two opposite sides of the box lie evenly
//! about a plane of the cells' sides: a ray crossing both would have the middle of its span
//! on that plane, where a march's shadow ray starts on a side and the f32 and f64 middles fall
//! either way of it. The reference generator of a world's media (listed first), so each
//! reader of the list and its reference meet more than one medium and every shape the
//! description composes. A shape more is one medium more here, never a key more.
use std::sync::Arc;

use crate::edges::the_world::lighting::media::{self, Medium};
use mr_core::{Component, Domain, DynNode, FnDecl, Io, Out, Write};

/// The media of the list.
pub(crate) fn mix() -> Vec<Medium> {
    vec![
        Medium { extinction: [0.04, 0.03, 0.02], scattering: [1.0, 0.75, 0.5], halving: 4.0, ..Medium::everywhere(0.0) },
        Medium { lo: [-5.75, -2.375, -6.125], hi: [6.5, 5.875, 5.25], ..Medium::everywhere(0.1) },
    ]
}

struct Node(Vec<Medium>);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put::<media::Value>(0, Arc::new(self.0.clone()));
    }
}

pub type Is<'s> = crate::nodes::media_source::MediaSource<'s>;

pub fn component() -> Component {
    Component {
        outputs: vec![crate::edges::the_world::port("media").gives("lighting.media")],
        functions: vec![FnDecl {
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["scalar"],
            ..FnDecl::new("media", Domain::Once)
        }],
        meta: &[("is", "generator")],
        ..Component::new(
            "A medium thinning with height, scattering a share per channel, and a box of an even one: media of more than one shape for the checks of their readers.",
            mr_core::node_maker(|_| Box::new(Node(mix()))),
        )
    }
}
