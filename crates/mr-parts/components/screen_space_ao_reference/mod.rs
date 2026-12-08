//! The reference of screen-space ambient occlusion on one finished image, from the distances
//! alone (the t of each pixel's hit). Its window is gathered by indices clamped in i64
//! ([`field::window::square`]: (2 r + 1)^2 hits, r the whole part of `reach` held to 0 ..= 4,
//! a pixel beyond the frame's edge the edge's own, one past the hits' end a miss); a hit of the
//! window is an occluder when its t < t - `bias` and t >= t - `range`, t the centre's, the two
//! differences in f32 as the technique makes them (`bias` held to 0 or more): the comparisons
//! are made on the same f32 values, so the count n is exact and equal to the technique's. A
//! miss at the centre counts none. The output is per channel c (1 - s n / m), m = (2 r + 1)^2,
//! s `strength` held to 0 ..= 1 in whole 128ths as the technique reads it, rounded once to the
//! nearest f32 (ties to even): the exact product c (128 m - 128 s n) held as an f64 expansion
//! and the nearest f32 to its quotient by 128 m found against the midpoints
//! ([`field::mean::rounded`], the weights with none of 0 left out), given c's sign. No loss
//! against the technique: both round the same exact value once.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field, occlusion::Occlusion},
    ray_query::{self, Hit, Set},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

struct Node {
    knobs: Occlusion,
    /// The parts its input's hits hold.
    held: u32,
}

impl ray_query::Holding for Node {
    fn run<S: Set>(&mut self, io: &mut Io) {
        let colours: field::Value<Rgb> = io.input::<field::Value<Rgb>>(0).clone();
        let hits: field::Value<Hit<S>> = io.input::<field::Value<Hit<S>>>(1).clone();
        let [w, h] = io.extent;
        let o = &self.knobs;
        let mut values = vec![];
        for y in io.rows[0]..io.rows[1] {
            for x in 0..w {
                let i = (y * w + x) as usize;
                let centre = hits.values.get(i).copied().unwrap_or(Hit::MISS);
                let c = colours.values.get(i).copied().unwrap_or_default();
                let n = if centre.material == 0 {
                    0
                } else {
                    let (near, far) = (centre.t - o.bias, centre.t - o.range);
                    let size = [i64::from(w), i64::from(h)];
                    let window = field::window::square(&hits.values, size, x.into(), y.into(), o.reach.into());
                    window.iter().filter(|q| q.material != 0 && q.t < near && q.t >= far).count()
                };
                let (keep, dark) = o.weights(n as u32);
                let rounded = |v: f32| {
                    let weights = [(v.abs(), keep), (0.0, dark)];
                    field::mean::rounded(&weights[..1 + usize::from(dark > 0)]).copysign(v)
                };
                values.push(Rgb(c.map(rounded)));
            }
        }
        io.put::<field::Value<Rgb>>(0, Arc::new(Field { values }));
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
        inputs: vec![field::port::<Rgb>("colour"), field::parted::<ray_query::Hits>("hits"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("darkened").carries("colour")],
        knobs: field::occlusion::KNOBS.to_vec(),
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtOwn }, Read::Input { input: 1, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("darkened", Domain::Grid(Extent { input: 2, shape: camera_data::pixels }))
        }],
        meta: &[("is", "reference"), ("effect", "occlusion")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: screen-space ambient occlusion, the occluders of each pixel's window counted on the same f32 differences, the colour times 1 - strength n / (2 reach + 1)^2 (strength in 128ths) by exact f64 expansions, rounded once.",
            mr_core::node_maker(|k| Box::new(Node { knobs: Occlusion::of(k), held: ray_query::held_in(k, 1) })),
        )
    }
}
