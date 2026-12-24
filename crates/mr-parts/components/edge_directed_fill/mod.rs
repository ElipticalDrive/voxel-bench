//! Edge-directed checkerboard filling: of a view's hits, the pixels of odd x + y are taken as
//! not cast, whatever they hold, and each is filled along the direction its cast neighbours
//! change less in. With all four inside the frame, a pair (left and right, above and below) is
//! as far apart as its two distances t differ (two misses 0, a hit and a miss infinitely);
//! the nearer hit of the pair less far apart is taken (the left or the upper one among equally
//! near ones). At the frame's border, or with the pairs equally far apart, it is the nearest of
//! the four. The cast pixels are kept. Lossy by design against hits cast at every pixel, the
//! reference of its type: half of the pixels hold a neighbour's hit. Scalar only.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera_data::{self, View},
    field,
    ray_query::{self, Held, Hit, laid},
};
use crate::nodes::hits_filled::{cast, nearer, nearest};
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

/// How far apart the distances of `a` and `b` are: 0 for two misses, infinitely for a hit and
/// a miss.
#[inline]
fn apart<S>(a: &Hit<S>, b: &Hit<S>) -> f64 {
    match (a.material != 0, b.material != 0) {
        (true, true) => (f64::from(a.t) - f64::from(b.t)).abs(),
        (false, false) => 0.0,
        _ => f64::INFINITY,
    }
}

/// The nearer hit of the pair of neighbours less far apart, the pairs being `left` and `right`,
/// `above` and `below`; none if both are equally far apart.
#[inline]
fn along<S: Copy>([left, above, right, below]: [Hit<S>; 4]) -> Option<Hit<S>> {
    let (across, down) = (apart(&left, &right), apart(&above, &below));
    if across == down {
        return None;
    }
    let (first, second) = if across < down { (left, right) } else { (above, below) };
    Some(if nearer(&second, &first) { second } else { first })
}

/// The value of pixel `px` of a `screen` whose hits are `hits` (an index outside them a miss).
pub fn filled<S: Copy, H: laid::Indexed<S> + ?Sized>(hits: &H, px: [u32; 2], screen: [u32; 2]) -> Hit<S> {
    let at = |x: u32, y: u32| hits.hit((y * screen[0] + x) as usize);
    let [x, y] = px;
    if cast(px) {
        return at(x, y);
    }
    let inside = x > 0 && y > 0 && x + 1 < screen[0] && y + 1 < screen[1];
    let chosen = inside.then(|| along([at(x - 1, y), at(x, y - 1), at(x + 1, y), at(x, y + 1)])).flatten();
    chosen.unwrap_or_else(|| nearest(hits, px, screen))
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
            "The hits with the pixels of odd x + y filled from their neighbours along the direction they change less in. Lossy by design.",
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
    fn the_pair_less_far_apart_gives_its_nearer_hit() {
        let (near, far, miss) = (hit(1.0), hit(9.0), Hit::MISS);
        // Left, above, right, below. A vertical depth edge, then a horizontal one: the pair
        // along the edge, though the other holds a nearer hit.
        assert_eq!(along([near, far, far, far]), Some(far));
        assert_eq!(along([far, near, far, far]), Some(far));
        // Its nearer hit, from either side; equally near ones: the left one, the upper one.
        assert_eq!(along([hit(3.0), near, hit(2.0), far]), Some(hit(2.0)));
        let (a, b) = (Hit::new(2.0, [1, 0, 0], 1), Hit::new(2.0, [2, 0, 0], 1));
        assert_eq!(along([a, near, b, far]), Some(a));
        assert_eq!(along([near, a, far, b]), Some(a));
        // Two misses are not apart at all; a hit and a miss, more than any two hits.
        assert_eq!(along([miss, near, miss, near]), None);
        assert_eq!(along([miss, near, miss, far]), Some(miss));
        assert_eq!(along([miss, near, far, far]), Some(near));
        // Equally far apart, both ways.
        assert_eq!(along([near, hit(3.0), hit(2.0), hit(4.0)]), None);
        assert_eq!(along([near, miss, miss, far]), None);
    }

    /// Cells wrong against hits cast at every pixel, on slanted edges (k x + y below a limit is
    /// near, the rest far), this filler's and beside it the nearest of the four everywhere.
    #[test]
    fn a_slanted_edge_is_followed() {
        let screen = [32, 32];
        let wrong = [(3, 60), (2, 47), (1, 31)].map(|(k, limit)| {
            let truth = |[x, y]: [u32; 2]| if k * x + y < limit { hit(2.0) } else { hit(9.0) };
            let pixel = |i: u32| [i % 32, i / 32];
            let hits: Vec<_> = (0..32 * 32).map(|i| truth(pixel(i))).collect();
            let count = |fill: &dyn Fn([u32; 2]) -> Hit<Plain>| {
                (0..32 * 32).filter(|&i| fill(pixel(i)) != truth(pixel(i))).count()
            };
            let four = |px| if cast(px) { truth(px) } else { nearest(&hits[..], px, screen) };
            (count(&|px| filled(&hits[..], px, screen)), count(&four))
        });
        assert_eq!(wrong, [(1, 11), (8, 16), (32, 32)]);
    }
}
