//! A list of media of every shape a reader may meet, for the checks of the readers of a world's
//! media: around the cells one thinning with height (its extinction (0.04, 0.03, 0.02) at height 0,
//! halving over 4 going up), scattering a share (1, 0.75, 0.5) of it; in cells of material 1 an
//! even one of extinction 0.1 in each channel, scattering all of it; of material 2 none; of material
//! 3 an even one taking more of red than of blue; of any other none, as the list ends. The same each
//! frame. The reference generator of a world's media (listed first), so each reader of the list and
//! its reference meet more than one medium and every shape the description composes. A shape more is
//! one medium more here, never a key more.
use std::sync::Arc;

use crate::edges::the_world::lighting::media::{self, Medium};
use mr_core::{Component, Domain, DynNode, FnDecl, Io, Out, Write};

/// The media of the list.
pub(crate) fn mix() -> Vec<Medium> {
    vec![
        Medium { extinction: [0.04, 0.03, 0.02], scattering: [1.0, 0.75, 0.5], halving: 4.0, ..Medium::everywhere(0.0) },
        Medium::everywhere(0.1),
        Medium::everywhere(0.0),
        Medium { extinction: [0.25, 0.125, 0.0625], scattering: [0.5; 3], ..Medium::everywhere(0.0) },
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
            "A medium thinning with height around the cells, scattering a share per channel, and even ones in cells of some materials: media of more than one shape for the checks of their readers.",
            mr_core::node_maker(|_| Box::new(Node(mix()))),
        )
    }
}
