//! Checkerboard filling: of a view's hits, the pixels of odd x + y (one colour of a
//! checkerboard) are taken as not cast, whatever they hold (a hit has no value meaning "not
//! cast": the marker is the place), and each is filled from its cast neighbours, the ones left,
//! above, right and below inside the frame: the hit nearest the eye (a hit before a miss, the
//! first in that order among equally near ones). The cast pixels are kept. Lossy by design
//! against hits cast at every pixel: half of the pixels hold a neighbour's hit (another t, another
//! cell at edges), as `half_rays` gives a quarter of them its block's. Its output's type equals
//! its input's, a filter: wired between a writer and a reader, never fed back to itself. Scalar
//! only.
use std::sync::Arc;

use crate::edges::{
    camera_data::{self, View},
    field::{self, Field},
    ray_query::{self, Hit, Set},
};
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, PickParts, Read, Write};

/// Whether pixel `px` is cast: x + y even.
#[inline]
pub fn cast(px: [u32; 2]) -> bool {
    (px[0] + px[1]).is_multiple_of(2)
}

/// Whether `a` is nearer the eye than `b`: a hit before a miss, then the smaller t.
#[inline]
fn nearer<S: Set>(a: &Hit<S>, b: &Hit<S>) -> bool {
    a.material != 0 && (b.material == 0 || a.t < b.t)
}

/// The value of pixel `px` of a `screen` whose hits are `hits` (an index outside them a miss).
pub fn filled<S: Set>(hits: &[Hit<S>], px: [u32; 2], screen: [u32; 2]) -> Hit<S> {
    let at = |x: u32, y: u32| hits.get((y * screen[0] + x) as usize).copied().unwrap_or(Hit::MISS);
    let [x, y] = px;
    if cast(px) {
        return at(x, y);
    }
    let mut best: Option<Hit<S>> = None;
    let mut take = |h: Hit<S>| {
        if best.is_none_or(|b| nearer(&h, &b)) {
            best = Some(h);
        }
    };
    if x > 0 {
        take(at(x - 1, y));
    }
    if y > 0 {
        take(at(x, y - 1));
    }
    if x + 1 < screen[0] {
        take(at(x + 1, y));
    }
    if y + 1 < screen[1] {
        take(at(x, y + 1));
    }
    best.unwrap_or(Hit::MISS)
}

pub struct Node {
    /// The parts its input's hits hold.
    held_in: u32,
    /// The parts its output's hits hold.
    held_out: u32,
}

/// Fills the rows asked with hits holding `S`, put holding the parts picked.
struct Put<'a, 'b, S: Set>(&'a [Hit<S>], &'a mut Io<'b>);

impl<S: Set> PickParts for Put<'_, '_, S> {
    type Out = ();
    fn make<O: Set>(self) {
        let view: &View = self.1.input(1);
        let screen = [view.w, view.h];
        let field = Field::from_fn(self.1.extent, self.1.rows, |px| filled(self.0, px, screen).to::<O>());
        self.1.put::<field::Value<Hit<O>>>(0, Arc::new(field));
    }
}

impl ray_query::Holding for Node {
    fn run<S: Set>(&mut self, io: &mut Io) {
        let hits: field::Value<Hit<S>> = io.input::<field::Value<Hit<S>>>(0).clone();
        ray_query::pick(self.held_out, Put(&hits.values, io))
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.held_in;
        ray_query::run(self, held, io)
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
        meta: &[("is", "technique")],
        loss: mr_core::Loss::Design,
        ..Component::new(
            "The hits with the pixels of odd x + y filled from their neighbours: the nearest of those left, above, right and below.",
            mr_core::node_maker(|k| Box::new(Node { held_in: ray_query::held_in(k, 0), held_out: ray_query::held_out(k, 0) })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::ray_query::Plain;

    fn hit(t: f32) -> Hit<Plain> {
        Hit::new(t, [t as i32, 0, 0], 1)
    }

    #[test]
    fn the_cast_pixels_are_kept_and_the_others_take_their_nearest_neighbour() {
        // 3 x 2:  1  -  3
        //         -  5  -     (- not cast: what they hold is ignored)
        let junk = hit(0.5);
        let hits = [hit(1.0), junk, hit(3.0), junk, hit(5.0), junk];
        let got: Vec<_> = (0..6).map(|i| filled(&hits, [i % 3, i / 3], [3, 2])).collect();
        assert_eq!(got, [hit(1.0), hit(1.0), hit(3.0), hit(1.0), hit(5.0), hit(3.0)]);
        // A miss loses to a hit; equally near ones: the first of left, above, right, below.
        let hits = [Hit::MISS, junk, hit(2.0)];
        assert_eq!(filled(&hits, [1, 0], [3, 1]), hit(2.0));
        let (a, b) = (Hit::new(2.0, [1, 0, 0], 1), Hit::new(2.0, [2, 0, 0], 1));
        assert_eq!(filled(&[a, junk, b], [1, 0], [3, 1]), a);
        // No neighbour inside the frame never happens for a pixel not cast; one alone is cast.
        assert_eq!(filled(&[junk], [0, 0], [1, 1]), junk);
    }
}
