//! The reference of shading hits by the look the world states: the colour of the hit's material
//! (as the materials type states it) times the light on the side the face looks to (a hit
//! with no normal, from inside a cell, as facing up); the sky on a miss. Without lighting: the
//! material's colour as it is, black on a miss.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
    lights::{self, Lights},
    materials,
    ray_query::{self, Hit, Set, Orientation},
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};
use crate::image::Rgb;

fn colour<S: Set>(h: &Hit<S>, list: &[materials::Material], l: &Lights) -> Rgb {
    if h.material == 0 {
        return l.sky;
    }
    let light = l.side(h.part::<Orientation>());
    materials::colour(list, h.material).map(|c| c * light)
}

fn unlit<O: Set>(h: &Hit<O>, list: &[materials::Material]) -> Rgb {
    if h.material == 0 { [0.0; 3] } else { materials::colour(list, h.material) }
}

/// The node; `lit`: made with lighting.
struct Node {
    lit: bool,
    /// The parts its hits hold.
    held: u32,
}

/// Unlit, over hits holding `O`.
fn flat<O: Set>(io: &mut Io, hits: &field::Value<Hit<O>>) {
    let list: &materials::Value = io.input(2);
    let values = hits.rows(io.extent[0], io.rows).iter().map(|h| unlit(h, list)).collect();
    io.put::<field::Value<Rgb>>(0, Arc::new(Field { values }));
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.held;
        ray_query::run(self, held, io)
    }
}

impl ray_query::Holding for Node {
    fn run<S: Set>(&mut self, io: &mut Io) {
        let hits: field::Value<Hit<S>> = io.input::<field::Value<Hit<S>>>(0).clone();
        if !self.lit {
            return flat(io, &hits);
        }
        let list: &materials::Value = io.input(2);
        let l: &Lights = io.input(3);
        let values = hits.rows(io.extent[0], io.rows).iter().map(|h| colour(h, list, l)).collect();
        io.put::<field::Value<Rgb>>(0, Arc::new(Field { values }));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::parted::<ray_query::Hits>("hits").reads_with(ray_query::ORIENTATION, lights::LIGHTING), camera_data::port("view"), materials::port("materials"), lights::port("lights").only_with(lights::LIGHTING)],
        outputs: vec![field::port::<Rgb>("colour")],
        functions: vec![FnDecl {
            reads: vec![
                Read::Input { input: 0, how: Access::AtOwn },
                Read::Input { input: 2, how: Access::AtAny },
                Read::Input { input: 3, how: Access::AtAny },
            ],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("colour", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: the material's colour times the light on the face's side; sky on a miss. Unlit: the material's colour, black on a miss.",
            mr_core::node_maker(|k| Box::new(Node { lit: k.with(lights::LIGHTING.name), held: ray_query::held_in(k, 0) })),
        )
    }
}
