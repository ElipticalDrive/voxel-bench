//! The reference of depth of field on one finished image, by the pixel's distance (the t of its
//! hit) against `focus`: its reach r = min(R, floor(|t - focus| / `range`)) in f64 (t and the
//! knobs as given, one division and one floor), R the whole part of `reach` held to 0 ..= 4 (in
//! f32, as the knob is stated); a miss (material 0) or `range` 0 or less takes R. The output is
//! per channel the mean of the (2 r + 1)^2 pixels of the square window around the pixel
//! ([`field::window::square`]: a pixel beyond the frame's edge the edge's own, one past the
//! colours' end black), weights equal, exact by f64 expansions and rounded once
//! ([`field::mean::rounded`]). Its loss against an f32 technique: only the choice of r, which
//! can differ where |t - focus| lies within rounding steps of a multiple of `range` (the
//! technique rounds the subtraction and the products k `range` in f32, here the division and
//! the subtraction are f64); the mean itself is the same correctly rounded number.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
    ray_query::{self, Hit, Set},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

struct Node {
    focus: f64,
    range: f64,
    /// The largest reach.
    most: i64,
    /// The parts its input's hits hold.
    held: u32,
}

impl Node {
    /// The reach of a pixel whose hit is `h`.
    fn reach<S: Set>(&self, h: &Hit<S>) -> i64 {
        if h.material == 0 || self.range <= 0.0 {
            return self.most;
        }
        let steps = ((f64::from(h.t) - self.focus).abs() / self.range).floor();
        if steps >= self.most as f64 { self.most } else { steps as i64 }
    }
}

impl ray_query::Holding for Node {
    fn run<S: Set>(&mut self, io: &mut Io) {
        let colours: field::Value<Rgb> = io.input::<field::Value<Rgb>>(0).clone();
        let hits: field::Value<Hit<S>> = io.input::<field::Value<Hit<S>>>(1).clone();
        let [w, h] = io.extent;
        let mut values = vec![];
        for y in io.rows[0]..io.rows[1] {
            for x in 0..w {
                let hit = hits.values.get((y * w + x) as usize).copied().unwrap_or(Hit::MISS);
                let size = [i64::from(w), i64::from(h)];
                let window = field::window::square(&colours.values, size, x.into(), y.into(), self.reach(&hit));
                values.push(Rgb([0, 1, 2].map(|k| {
                    field::mean::rounded(&window.iter().map(|p| (p[k], 1)).collect::<Vec<_>>())
                })));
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
        outputs: vec![field::port::<Rgb>("blurred").carries("colour")],
        knobs: field::focus::KNOBS.to_vec(),
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::Input { input: 1, how: Access::AtOwn }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("blurred", Domain::Grid(Extent { input: 2, shape: camera_data::pixels }))
        }],
        meta: &[("is", "reference"), ("effect", "defocus")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: depth of field on one image, each pixel's reach min(reach, floor(|distance - focus| / range)) in f64, the mean of its square window exact and rounded once.",
            mr_core::node_maker(|k| {
                Box::new(Node {
                    focus: k.get("focus"),
                    range: k.get("range"),
                    most: i64::from(field::window::whole(k.get("reach"), 0, field::focus::MOST)),
                    held: ray_query::held_in(k, 1),
                })
            }),
        )
    }
}
