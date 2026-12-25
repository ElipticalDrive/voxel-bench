//! Screen-space ray tracing by a line drawn on the frame (Morgan McGuire and Michael Mara,
//! "Efficient GPU Screen-Space Ray Tracing", JCGT 2014): the ray is clipped to what lies in
//! front of the camera, its two ends are projected, the line between them is clipped to the frame
//! and walked `stride` pixels at a time along its longer axis. Along the line 1 / w and s / w are
//! linear (w the depth from the camera's plane), so each stretch of the line is a stretch of the
//! ray; it is held against the slab of one pixel, the one at the stretch's middle.
//!
//! A camera says where it sees a point, not the point's w, so the ratio of the two ends' w is
//! found: where the ray crosses the camera's plane, from the distances to the crossing (the ray
//! is cut [`NEAR`] before it); elsewhere from where the ray's middle is seen.
//!
//! Lossy by design: of the pixels a stretch passes one alone is asked, what lies nearer the
//! camera's plane than the cut or further along the ray than [`FAR`] is not met, and the line is
//! straight, which the picture of a ray in a panorama is not: with such a camera the hits are
//! wrong wherever the ray's picture bends. The checks feed pinhole cameras alone, so that loss is
//! in no score.

use std::ops::Deref;

use crate::edges::{
    camera::{self, Camera},
    camera_data::{self, View},
    field,
    ray_query::{self, Finds, Hit, Members, laid},
};
use crate::nodes::hits_query::{self, Line, Slabs};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Ray, Read, Spacing, Write};

/// How far along the ray from the camera's plane it is cut.
const NEAR: f64 = 1.0 / 64.0;
/// The furthest along the ray anything is looked for.
const FAR: f32 = 1048576.0;
/// A line shorter than this, in pixels, is a point: the ray runs along the pixel's own.
const POINT: f64 = 1.0 / 256.0;

pub struct Trace<S, H, C> {
    slabs: Slabs<S, H, C>,
    stride: i64,
}

/// One end of the line: how far along the ray, where on the frame, and its w (to a factor both
/// ends share).
#[derive(Clone, Copy)]
struct End {
    s: f64,
    at: [f64; 2],
    w: f64,
}

impl<S, H: Deref<Target: laid::Indexed<S>>, C: Camera> Trace<S, H, C> {
    /// The ends of the part of `line` up to `far` in front of the camera; `None` where none is.
    fn ends(&self, line: &Line, far: f64) -> Option<[End; 2]> {
        let seen = |s| self.slabs.seen(line, s);
        let (mut front, mut back) = match (seen(0.0), seen(far)) {
            (None, None) => return None,
            (Some(a), Some(b)) => {
                let axis = longer(a, b);
                let long = b[axis] - a[axis];
                // The middle's place on the line is w0 : w1 apart from its two ends.
                let u = match seen(far / 2.0) {
                    Some(m) if long.abs() >= POINT => ((m[axis] - a[axis]) / long).clamp(1e-9, 1.0 - 1e-9),
                    _ => 0.5,
                };
                return Some([End { s: 0.0, at: a, w: 1.0 - u }, End { s: far, at: b, w: u }]);
            }
            (Some(_), None) => (0.0, far),
            (None, Some(_)) => (far, 0.0),
        };
        let kept = front;
        for _ in 0..64 {
            let middle = (front + back) / 2.0;
            if seen(middle).is_some() {
                front = middle;
            } else {
                back = middle;
            }
        }
        let cut = front + NEAR * (kept - front).signum();
        // Nothing left before the cut.
        if (cut - front).abs() >= (kept - front).abs() {
            return None;
        }
        let end = |s: f64| Some(End { s, at: seen(s)?, w: (s - front).abs() });
        let (cut, kept) = (end(cut)?, end(kept)?);
        Some(if cut.s < kept.s { [cut, kept] } else { [kept, cut] })
    }
}

/// The axis along which two places on the frame lie further apart.
fn longer(a: [f64; 2], b: [f64; 2]) -> usize {
    usize::from((b[1] - a[1]).abs() > (b[0] - a[0]).abs())
}

/// The pixel a place on the frame is in.
fn pixel(at: [f64; 2]) -> [i64; 2] {
    at.map(|x| (x + 0.5).floor() as i64)
}

impl<S, H: Deref<Target: laid::Indexed<S>>, C: Camera> Finds for Trace<S, H, C> {
    fn find<O: Members>(&self, ray: &Ray, tmax: f32, none: O) -> Option<Hit<O>> {
        if tmax.is_nan() || tmax < 0.0 {
            return None;
        }
        let line = Line::of(ray);
        let [a, b] = self.ends(&line, f64::from(tmax.min(FAR)))?;
        let axis = longer(a.at, b.at);
        let long = [0, 1].map(|k| b.at[k] - a.at[k]);
        if long[axis].abs() < POINT {
            let found = self.slabs.first(pixel(a.at), &line, a.s, b.s)?;
            return Some(hits_query::met(none, &line, found));
        }
        // The part of the line, from 0 to 1, on the frame.
        let (mut from, mut to) = (0.0f64, 1.0f64);
        for k in 0..2 {
            let (lo, hi) = (-0.5 - a.at[k], f64::from(self.slabs.screen[k]) - 0.5 - a.at[k]);
            if long[k] != 0.0 {
                let (x, y) = (lo / long[k], hi / long[k]);
                (from, to) = (from.max(x.min(y)), to.min(x.max(y)));
            } else if lo > 0.0 || hi <= 0.0 {
                return None;
            }
        }
        if from > to {
            return None;
        }
        // How far along the ray the place `u` along the line is.
        let s = |u: f64| {
            let (p, q) = ((1.0 - u) / a.w, u / b.w);
            ((p * a.s + q * b.s) / (p + q)).clamp(a.s, b.s)
        };
        let at = |u: f64| [0, 1].map(|k| a.at[k] + u * long[k]);
        let stretch = |u: f64| pixel(at(u))[axis].div_euclid(self.stride);
        let (mut i, last) = (stretch(from), stretch(to));
        let step = if long[axis] > 0.0 { 1 } else { -1 };
        loop {
            // The stretch's two edges along the line, held to the part on the frame.
            let edge = |i: i64| (((i * self.stride) as f64 - 0.5 - a.at[axis]) / long[axis]).clamp(from, to);
            let (x, y) = (edge(i), edge(i + 1));
            let (enter, leave) = (x.min(y), x.max(y));
            let middle = pixel(at((enter + leave) / 2.0));
            if let Some(found) = self.slabs.first(middle, &line, s(enter), s(leave)) {
                return Some(hits_query::met(none, &line, found));
            }
            if i == last {
                return None;
            }
            i += step;
        }
    }
}

/// The slabs' depth in cells and the stride in pixels.
pub struct Node {
    depth: f64,
    stride: i64,
}

/// Its query, for scalar code built together (hits and camera compiled in where the build gives
/// them as their providers' own values) and its node's own `call` alike.
#[inline]
pub fn query<S, H: Deref<Target: laid::Indexed<S>>, C: Camera>(node: &Node, hits: H, camera: C, view: &View) -> Trace<S, H, C> {
    Trace { slabs: Slabs::new(hits, camera, view, node.depth), stride: node.stride }
}
// Built code borrows its hits' type from the port: one function per set of parts held.
ray_query::holdings!(query<>(node: &Node, hits: &[Hit<O>], camera: impl Camera, view: &View) -> impl Finds);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let hits = io.input::<laid::Value>(0).clone();
        let camera = io.input::<camera::Value>(1).clone();
        let trace = query(self, hits, camera, io.input(2));
        ray_query::put(io, 0, trace);
    }
}

pub type Is<'s> = crate::nodes::hits_query::HitsQuery<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![field::parted::<ray_query::Hits>("hits"), camera::port("camera"), camera_data::port("view")],
        outputs: vec![ray_query::port("query")],
        knobs: vec![
            hits_query::thickness(),
            KnobDecl {
                name: "stride",
                default: Some(1.0),
                doc: "how many pixels each step along the line passes, one of them asked",
                range: Some((1.0, 8.0)),
                step: 1.0,
                spacing: Spacing::Linear,
                ..KnobDecl::NONE
            },
        ],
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
        meta: &[("is", "technique")],
        loss: mr_core::Loss::Design,
        ..Component::new(
            "The ray's line on the frame walked some pixels at a time, each stretch held against what one of its pixels saw (lossy: the stretch's other pixels are not asked).",
            mr_core::node_maker(|k| Box::new(Node { depth: hits_query::depth(k), stride: (k.get("stride") as i64).max(1) })),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::edges::{
        camera::Pinhole,
        ray_query::{Plain, RayQuery},
    };

    /// What `ray` meets of a wall at z = 8 seen from the origin along +z, one cell deep, asked
    /// `stride` pixels at a time.
    fn cast(origin: [f32; 3], dir: [f32; 3], stride: i64) -> Option<Hit<Plain>> {
        let view = View { w: 33, h: 33, ..View::EMPTY };
        let camera = Pinhole::looking([0.0; 3], [0.0, 0.0, 1.0], 90.0, 0.0);
        let through = |i: u32| camera.ray([i % 33, i / 33], [33, 33]).ray.dir;
        let hits: Vec<Hit<Plain>> = (0..33 * 33).map(|i| Hit::new(8.0 / through(i)[2], [0, 0, 8], 7)).collect();
        let hits = Arc::new(laid::HitField::of(0, &hits));
        query(&Node { depth: 1.0, stride }, hits, camera, &view).cast(&Ray { origin, dir }, 100.0)
    }

    /// From before the eye's plane, from behind it, towards the eye from behind the wall and
    /// along a pixel's own ray, at every stride (all pixels saw the same wall). A slab's face is
    /// square to its own pixel's ray, not to the wall, so a slanted ray meets it a little off
    /// the wall, the more the further off the pixel asked is.
    #[test]
    fn a_wall_is_met_where_it_is() {
        for stride in [1, 3, 8] {
            let room = 0.1 * stride as f32;
            let met = |o, d, t: f32| {
                let hit = cast(o, d, stride).unwrap_or_else(|| panic!("{o:?} along {d:?}, stride {stride}: nothing"));
                assert!((hit.t - t).abs() <= room && hit.material == 7, "{o:?} along {d:?}, stride {stride}: {hit:?}, not {t}");
            };
            met([1.0, 0.5, 2.0], [0.25, 0.125, 1.0], 6.0);
            met([1.0, 0.5, -2.0], [0.25, 0.125, 1.0], 10.0);
            met([0.0, 0.0, 0.0], [0.0, 0.0, 2.0], 4.0);
            assert_eq!(cast([0.0, 0.5, 2.0], [1.0, 0.0, 0.0], stride), None);
            assert_eq!(cast([0.0, 0.5, -2.0], [1.0, 0.0, -1.0], stride), None);
        }
    }
}
