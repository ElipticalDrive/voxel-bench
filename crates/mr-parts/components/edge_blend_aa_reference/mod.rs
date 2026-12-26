//! The reference of antialiasing by an edge blend on one finished image, the frame's lumas
//! (0.299 r + 0.587 g + 0.114 b) held exactly ([`exactly`]), a pixel beyond the frame's
//! edge the edge's own and one past the colours' end black. A pixel whose gradient (east's luma less west's,
//! south's less north's) has both components below `threshold` in size stays. Otherwise each
//! channel is the weighted mean of the pixel and its two neighbours across the gradient (west
//! and east where the south-north component is at least the east-west one in size, north and
//! south otherwise), each neighbour weighted q = 8192 `strength` (its steps) of 16384
//! (`strength` held to 0 ..= 1 in f32, as the knob is stated), the pixel the rest, summed
//! exactly by f64 expansions and rounded once ([`field::mean::rounded`]). Its loss against an f32
//! technique: only the comparisons of the lumas' gradient, which its rounding can turn where the
//! operands lie within rounding steps of each other.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field, exactly::{self, Exactly}},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

struct Node {
    /// In thousandths, as the lumas are.
    threshold: Exactly,
    /// Each neighbour's weight of 16384.
    q: i32,
}

impl Node {
    /// The colour of pixel `x`, `y` of `colours` in a frame `w` x `h` from the frame's `lumas`.
    fn pixel(&self, colours: &[Rgb], lumas: &[Exactly], [w, h]: [i64; 2], x: i64, y: i64) -> Rgb {
        let index = |x: i64, y: i64| (y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize;
        let colour = |x: i64, y: i64| field::any(colours, index(x, y));
        let l = |x: i64, y: i64| &lumas[index(x, y)];
        let c = colour(x, y);
        let across = (l(x + 1, y) - l(x - 1, y)).abs();
        let down = (l(x, y + 1) - l(x, y - 1)).abs();
        if across < self.threshold && down < self.threshold {
            return c;
        }
        let (a, b) = if down >= across { (colour(x - 1, y), colour(x + 1, y)) } else { (colour(x, y - 1), colour(x, y + 1)) };
        let q = self.q;
        Rgb([0, 1, 2].map(|k| field::mean::rounded(&[(c[k], 16384 - 2 * q), (a[k], q), (b[k], q)])))
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let colours: &field::Value<Rgb> = io.input(0);
        let [w, h] = io.extent;
        let lumas: Vec<Exactly> = (0..w * h).map(|i| exactly::luma(field::any(&colours.values, i as usize))).collect();
        let out = Field::from_fn(io, |[x, y]| self.pixel(&colours.values, &lumas, [w as i64, h as i64], x as i64, y as i64));
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub type Is<'s> = crate::nodes::tone::Tone<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("colour").carries("colour")],
        knobs: crate::edges::field::knobs::EDGE_BLEND.to_vec(),
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["scalar"],
            ..FnDecl::new("smoothed", Domain::Grid(Extent { input: 1, shape: &camera_data::PIXELS }))
        }],
        meta: &[("is", "reference"), ("effect", "blending")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: antialiasing by an edge blend on one image, its lumas and gradient exact, the blend's mean exact and rounded once.",
            mr_core::node_maker(|k| {
                let step = crate::edges::field::knobs::step(&crate::edges::field::knobs::EDGE_BLEND, "strength");
                let q = mr_core::in_steps(k.get("strength").clamp(0.0, 1.0), step) as i32;
                Box::new(Node { threshold: Exactly::from(k.get("threshold")).times(1000.0), q })
            }),
        )
    }
}
