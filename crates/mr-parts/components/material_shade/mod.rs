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
    ray_query::{self, Hit, Orient, Orientation},
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};
use crate::image::Rgb;

fn colour(h: &Hit<Orientation>, list: &[materials::Material], l: &Lights) -> Rgb {
    if h.material == 0 {
        return l.sky;
    }
    let light = l.side(h.orientation.0);
    materials::colour(list, h.material).map(|c| c * light)
}

fn unlit<O: Orient>(h: &Hit<O>, list: &[materials::Material]) -> Rgb {
    if h.material == 0 { [0.0; 3] } else { materials::colour(list, h.material) }
}

/// The node; `lit`: made with lighting.
struct Node {
    lit: bool,
}

/// Unlit, over hits holding `O`.
fn flat<O: Orient>(io: &mut Io, hits: &field::Value<Hit<O>>) {
    let list: &materials::Value = io.input(2);
    let values = hits.rows(io.extent[0], io.rows).iter().map(|h| unlit(h, list)).collect();
    io.put::<field::Value<Rgb>>(0, Arc::new(Field { values }));
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let any = io.value(0).expect("hits bound");
        if let Some(hits) = any.downcast_ref::<field::Value<Hit>>() {
            return flat(io, &hits.clone());
        }
        let hits: field::Value<Hit<Orientation>> = io.input::<field::Value<Hit<Orientation>>>(0).clone();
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
        doc: "Reference: the material's colour times the light on the face's side; sky on a miss. Unlit: the material's colour, black on a miss.",
        inputs: vec![field::parted::<ray_query::Hits>("hits").reads_with(ray_query::ORIENTATION, lights::LIGHTING), camera_data::port("view"), materials::port("materials"), lights::port("lights").only_with(lights::LIGHTING)],
        outputs: vec![field::port::<Rgb>("colour")],
        knobs: vec![],
        functions: vec![FnDecl {
            name: "colour",
            domain: Domain::Grid(Extent { input: 1, shape: camera_data::pixels }),
            reads: vec![
                Read::Input { input: 0, how: Access::AtOwn },
                Read::Input { input: 2, how: Access::AtAny },
                Read::Input { input: 3, how: Access::AtAny },
            ],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
        }],
        new: mr_core::node_maker(|k| Box::new(Node { lit: k.with(lights::LIGHTING.name) })),
        code: vec![],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        cases: Default::default(),
    }
}
