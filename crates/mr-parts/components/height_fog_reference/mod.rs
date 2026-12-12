//! The reference of height fog (rendering: it reads the world's lights) over the shaded colours,
//! written another way than the technique:
//! each pixel's optical depth tau is the integral of the density `density` exp(-`falloff` (y -
//! `base`)) over its ray from its start (height 0) to its hit, in f64 by `exp_m1`
//! ([`sky::seen_through::height_depth`]), and its colour c + (sky - c) (1 - exp(-tau)) in f64,
//! rounded to f32 once. A miss (material 0) gives the colour back.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
    the_world::lighting::sky::{self, Lights},
    ray_query::{self, Direction, Hit, Set},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

struct Node {
    /// The knobs density, base, falloff.
    knobs: [f64; 3],
    /// The parts its input's hits hold.
    held: u32,
}

impl ray_query::Holding for Node {
    fn run<S: Set>(&mut self, io: &mut Io) {
        let colours: field::Value<Rgb> = io.input::<field::Value<Rgb>>(0).clone();
        let hits: field::Value<Hit<S>> = io.input::<field::Value<Hit<S>>>(1).clone();
        let sky = io.input::<Lights>(2).sky.map(f64::from);
        let size = io.extent;
        let out = Field::from_fn(size, io.rows, |px| {
            let i = (px[1] * size[0] + px[0]) as usize;
            let c = colours.values.get(i).copied().unwrap_or(Rgb([0.0; 3]));
            let h = hits.values.get(i).copied().unwrap_or(Hit::MISS);
            if h.material == 0 {
                return c;
            }
            let d = h.part::<Direction>().map(f64::from);
            let kept = (-sky::seen_through::height_depth(self.knobs, f64::from(h.t), d)).exp();
            Rgb([0, 1, 2].map(|k| (sky[k] + (f64::from(c[k]) - sky[k]) * kept) as f32))
        });
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.held;
        ray_query::run(self, held, io)
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![
            field::port::<Rgb>("colour"),
            field::parted::<ray_query::Hits>("hits").reads(ray_query::DIRECTION),
            sky::seen_through::port("lights"),
            camera_data::port("view"),
        ],
        outputs: vec![field::port::<Rgb>("fogged").carries("colour")],
        knobs: sky::seen_through::HEIGHT_KNOBS.to_vec(),
        functions: vec![FnDecl {
            reads: vec![
                Read::Input { input: 0, how: Access::AtOwn },
                Read::Input { input: 1, how: Access::AtOwn },
                Read::Input { input: 2, how: Access::AtAny },
            ],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("fogged", Domain::Grid(Extent { input: 3, shape: camera_data::pixels }))
        }],
        meta: &[("is", "reference"), ("effect", "height fog")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: height fog on one image, each pixel's optical depth the integral of density exp(-falloff (height - base)) along its ray in f64, its colour blended towards the sky's in f64 and rounded once.",
            mr_core::node_maker(|k| {
                Box::new(Node { knobs: ["density", "base", "falloff"].map(|n| k.get(n)), held: ray_query::held_in(k, 1) })
            }),
        )
    }
}
