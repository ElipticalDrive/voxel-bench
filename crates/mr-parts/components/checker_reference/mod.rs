//! The reference of hits filled from a checkerboard: a pixel of even x + y keeps its hit; one
//! of odd x + y (not cast, whatever it holds) takes, of the hits of its neighbours inside the
//! frame listed left, above, right, below, the first of those with the least distance, a miss
//! counted as infinitely far (none inside the frame: a miss).
mod known;

use std::sync::Arc;

use crate::edges::{
    camera_data::{self, View},
    field,
    ray_query::{self, Held, Hit, laid},
};
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

/// Pixel `(x, y)` of the `w` x `h` frame whose hits are `hits`.
fn value<S: Copy, H: laid::Indexed<S> + ?Sized>(hits: &H, x: i64, y: i64, w: i64, h: i64) -> Hit<S> {
    let inside = |(x, y): (i64, i64)| (0..w).contains(&x) && (0..h).contains(&y);
    let get = |(x, y): (i64, i64)| hits.hit((y * w + x) as usize);
    if (x + y) % 2 == 0 {
        return get((x, y));
    }
    let far = |h: &Hit<S>| if h.material == 0 { f64::INFINITY } else { h.t as f64 };
    let near: Vec<Hit<S>> = [(x - 1, y), (x, y - 1), (x + 1, y), (x, y + 1)].into_iter().filter(|&p| inside(p)).map(get).collect();
    let least = near.iter().map(far).fold(f64::INFINITY, f64::min);
    near.into_iter().find(|h| far(h) == least).unwrap_or(hits.miss())
}

/// The parts its output's hits hold.
struct Node(u32);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let hits: laid::Value = io.input::<laid::Value>(0).clone();
        let view: &View = io.input(1);
        let ((w, h), held) = ((view.w as i64, view.h as i64), Held::new(self.0));
        let fill = |[x, y]: [u32; 2]| value(&*hits, x as i64, y as i64, w, h).kept_in(held);
        let out = laid::HitField::from_fn(held, io.extent, io.rows, fill);
        io.put::<laid::Value>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::parted::<ray_query::Hits>("hits"), camera_data::port("view")],
        outputs: vec![field::parted::<ray_query::Hits>("filled").carries("hits")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::Input { input: 1, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("filled", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: pixels of even x + y kept, the others the first nearest of their neighbours left, above, right, below.",
            mr_core::node_maker(|k| Box::new(Node(ray_query::held_out(k, 0)))),
        )
    }
}
