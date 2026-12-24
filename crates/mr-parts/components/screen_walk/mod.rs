//! The reference of a ray query answered from a view's hits: the ray walked pixel by pixel in
//! `f64`. From s (0 at first) a step h = 2^-12 max(1, s) is doubled until the point is seen in
//! another pixel or `tmax` is reached; the crossing between the last two points is then bisected
//! 64 times. Between s and the crossing the ray is in one pixel, its depth along that pixel's ray
//! linear in s, so where it is in the pixel's slab is solved, not sampled; the first s found is
//! the hit. Beyond the frame the ray is walked through the frame's sides and corners, each one
//! region, as through pixels.
//!
//! Its limit: exact where what a pixel sees is convex (a pinhole, an orthographic camera), since
//! a ray then enters and leaves a pixel once. With a panorama a pixel entered and left within one
//! step is missed. The checks feed pinhole cameras alone.
mod known;

use std::ops::Deref;

use crate::edges::{
    camera::{self, Camera},
    camera_data::{self, View},
    field,
    ray_query::{self, Finds, Hit, Members, laid},
};
use crate::nodes::hits_query::{self, Line, Slabs};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Write};

/// The first step from the origin, and from s its share of s: 2^-12.
const STEP: f64 = 1.0 / 4096.0;

pub struct Walk<S, H, C>(Slabs<S, H, C>);

impl<S, H: Deref<Target: laid::Indexed<S>>, C: Camera> Walk<S, H, C> {
    /// The pixel the point `s` along `line` is seen in; beyond the frame, -1 or the frame's size
    /// on the axis it is beyond; `None` where the camera does not see it.
    fn pixel(&self, line: &Line, s: f64) -> Option<[i64; 2]> {
        let p = self.0.seen(line, s)?;
        Some([0, 1].map(|a| ((p[a] + 0.5).floor() as i64).clamp(-1, i64::from(self.0.screen[a]))))
    }
}

impl<S, H: Deref<Target: laid::Indexed<S>>, C: Camera> Finds for Walk<S, H, C> {
    fn find<O: Members>(&self, ray: &Ray, tmax: f32, none: O) -> Option<Hit<O>> {
        let line = Line::of(ray);
        let end = f64::from(tmax.min(f32::MAX));
        let mut s = 0.0;
        while s <= end {
            let pixel = self.pixel(&line, s);
            // The last point known to be in the pixel, and the first known not to be.
            let mut last = s;
            let mut next = None;
            let mut h = STEP * s.max(1.0);
            while last < end && next.is_none() {
                let to = (s + h).min(end);
                if self.pixel(&line, to) == pixel {
                    last = to;
                } else {
                    next = Some(to);
                }
                h *= 2.0;
            }
            if let Some(next) = &mut next {
                for _ in 0..64 {
                    let middle = (last + *next) / 2.0;
                    if self.pixel(&line, middle) == pixel {
                        last = middle;
                    } else {
                        *next = middle;
                    }
                }
            }
            if let Some(found) = pixel.and_then(|k| self.0.first(k, &line, s, last)) {
                return Some(hits_query::met(none, &line, found));
            }
            s = next?;
        }
        None
    }
}

/// The slabs' depth in cells.
pub struct Node(f64);

/// Its query, for scalar code built together (hits and camera compiled in where the build gives
/// them as their providers' own values) and its node's own `call` alike.
#[inline]
pub fn query<S, H: Deref<Target: laid::Indexed<S>>, C: Camera>(node: &Node, hits: H, camera: C, view: &View) -> Walk<S, H, C> {
    Walk(Slabs::new(hits, camera, view, node.0))
}
// Built code borrows its hits' type from the port: one function per set of parts held.
ray_query::holdings!(query<>(node: &Node, hits: &[Hit<O>], camera: impl Camera, view: &View) -> impl Finds);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let hits = io.input::<laid::Value>(0).clone();
        let camera = io.input::<camera::Value>(1).clone();
        let walk = query(self, hits, camera, io.input(2));
        ray_query::put(io, 0, walk);
    }
}

pub type Is<'s> = crate::nodes::hits_query::HitsQuery<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![field::parted::<ray_query::Hits>("hits"), camera::port("camera"), camera_data::port("view")],
        outputs: vec![ray_query::port("query")],
        knobs: vec![hits_query::thickness()],
        functions: vec![FnDecl {
            reads: vec![
                Read::Input { input: 0, how: Access::AtAny },
                Read::Input { input: 1, how: Access::Calls },
                Read::Input { input: 2, how: Access::AtAny },
            ],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            apis: vec!["scalar"],
            ..FnDecl::new("query", Domain::Open)
        }],
        code: vec![("scalar", ray_query::holdings_code!("query", "hits"))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: the ray walked through the view's pixels in f64, each crossing bisected, each pixel's slab solved for.",
            mr_core::node_maker(|k| Box::new(Node(hits_query::depth(k)))),
        )
    }
}
