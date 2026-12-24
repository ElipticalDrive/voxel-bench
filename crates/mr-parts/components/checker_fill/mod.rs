//! Checkerboard filling: of a view's hits, the pixels of odd x + y (one colour of a
//! checkerboard) are taken as not cast, whatever they hold (a hit has no value meaning "not
//! cast": the marker is the place), and each is filled from its cast neighbours, the ones left,
//! above, right and below inside the frame: the hit nearest the eye (a hit before a miss, the
//! first in that order among equally near ones). The cast pixels are kept. Lossy by design
//! against hits cast at every pixel, the reference of its type: half of the pixels hold a
//! neighbour's hit (another t, another cell at edges), as `half_rays` gives a quarter of them its
//! block's. Its output's type equals its input's, a filter: wired between a writer and a reader,
//! never fed back to itself. Scalar only.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera_data::{self, View},
    field,
    ray_query::{self, Held, Hit, laid},
};
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

/// Whether pixel `px` is cast: x + y even.
#[inline]
pub fn cast(px: [u32; 2]) -> bool {
    (px[0] + px[1]).is_multiple_of(2)
}

/// Whether `a` is nearer the eye than `b`: a hit before a miss, then the smaller t.
#[inline]
fn nearer<S>(a: &Hit<S>, b: &Hit<S>) -> bool {
    a.material != 0 && (b.material == 0 || a.t < b.t)
}

/// The value of pixel `px` of a `screen` whose hits are `hits` (an index outside them a miss).
pub fn filled<S: Copy, H: laid::Indexed<S> + ?Sized>(hits: &H, px: [u32; 2], screen: [u32; 2]) -> Hit<S> {
    let at = |x: u32, y: u32| hits.hit((y * screen[0] + x) as usize);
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
    best.unwrap_or(hits.miss())
}

/// The parts its output's hits hold.
struct Node(u32);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let hits: laid::Value = io.input::<laid::Value>(0).clone();
        let view: &View = io.input(1);
        let (screen, held) = ([view.w, view.h], Held::new(self.0));
        let fill = |px| filled(&*hits, px, screen).kept_in(held);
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
            apis: vec!["scalar"],
            ..FnDecl::new("filled", Domain::Grid(Extent { input: 1, shape: &camera_data::PIXELS }))
        }],
        meta: &[("is", "technique")],
        loss: mr_core::Loss::Design,
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "The hits with the pixels of odd x + y filled from their neighbours: the nearest of those left, above, right and below.",
            mr_core::node_maker(|k| Box::new(Node(ray_query::held_out(k, 0)))),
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
        let got: Vec<_> = (0..6).map(|i| filled(&hits[..], [i % 3, i / 3], [3, 2])).collect();
        assert_eq!(got, [hit(1.0), hit(1.0), hit(3.0), hit(1.0), hit(5.0), hit(3.0)]);
        // A miss loses to a hit; equally near ones: the first of left, above, right, below.
        let hits = [Hit::MISS, junk, hit(2.0)];
        assert_eq!(filled(&hits[..], [1, 0], [3, 1]), hit(2.0));
        let (a, b) = (Hit::new(2.0, [1, 0, 0], 1), Hit::new(2.0, [2, 0, 0], 1));
        assert_eq!(filled(&[a, junk, b][..], [1, 0], [3, 1]), a);
        // No neighbour inside the frame never happens for a pixel not cast; one alone is cast.
        assert_eq!(filled(&[junk][..], [0, 0], [1, 1]), junk);
    }
}
