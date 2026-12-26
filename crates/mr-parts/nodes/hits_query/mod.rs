//! A ray query answered from a view's hits: every pixel's hit stands for a slab behind the
//! surface it met, and a ray meets the slabs of the pixels it is seen passing. What its
//! components share: the knob `thickness` ([`thickness`]), the slabs ([`Slabs`]) and the hit
//! a point in one gives ([`met`]).
//!
//! What the type cannot state: that `camera` must be the one that cast `hits`, on a frame of the
//! size `view` says (any hits and any camera may be wired there); that is the structure's edges'.
use std::marker::PhantomData;
use std::ops::Deref;

use crate::edges::{
    camera::{self, Camera},
    camera_data::{self, View},
    ray_query::{self, Hit, Members, laid},
};
use mr_core::{KnobDecl, Knobs, MetaField, Spacing};

mr_core::node_type! {
    HitsQuery: "A ray query answered from a view's hits. For ray o + s d, s in [0, tmax]: the least s whose point q falls in a pixel k (the camera's `pixel`, floor(x + 0.5): a point on a pixel's edge is the higher index's) whose hit is not a miss, with (q - o_k) . d_k / (d_k . d_k) in [t_k, t_k + 2^thickness], both ends included; (o_k, d_k) is k's camera ray, t_k its hit's t. The hit has t = s rounded once, the cell just behind q along the ray and k's material; a ray starting inside a slab hits at 0. The camera must be the one that cast the hits.";
    takes { hits: laid::Value, camera: camera::Value, view: camera_data::View }
    gives { query: ray_query::Value }
    of { query: [hits] }
    form: &[MetaField::IS_COMPARED],
}

/// The knob every component of the type declares.
pub fn thickness() -> KnobDecl {
    KnobDecl {
        name: "thickness",
        default: Some(0.0),
        doc: "how deep what a pixel saw is taken to be, as the log2 of cells: 2^thickness",
        range: Some((-4.0, 4.0)),
        step: 0.25,
        spacing: Spacing::Linear,
        ..KnobDecl::NONE
    }
}

/// The depth in cells the knob `thickness` states.
pub fn depth(k: &Knobs) -> f64 {
    k.get("thickness").exp2()
}

/// A ray in `f64`: its origin and its direction, as given.
#[derive(Clone, Copy)]
pub struct Line {
    pub o: [f64; 3],
    pub d: [f64; 3],
}

impl Line {
    pub fn of(ray: &mr_core::Ray) -> Line {
        Line { o: ray.origin.map(f64::from), d: ray.dir.map(f64::from) }
    }
}

/// The slabs of a view's hits, `hits` holding `S` (built code's own hits or a node's field).
pub struct Slabs<S, H, C> {
    hits: H,
    camera: C,
    /// The frame's width and height.
    pub screen: [u32; 2],
    depth: f64,
    held: PhantomData<fn() -> S>,
}

impl<S, H: Deref<Target: laid::Indexed<S>>, C: Camera> Slabs<S, H, C> {
    pub fn new(hits: H, camera: C, view: &View, depth: f64) -> Slabs<S, H, C> {
        Slabs { hits, camera, screen: [view.w, view.h], depth, held: PhantomData }
    }

    /// Where on the frame the camera sees the point `s` along `line` (the point rounded to
    /// `f32`, as a camera takes it), pixel centres at whole numbers; `None` where it does not.
    #[inline]
    pub fn seen(&self, line: &Line, s: f64) -> Option<[f64; 2]> {
        let q = [0, 1, 2].map(|a| (line.o[a] + s * line.d[a]) as f32);
        self.camera.pixel(q, self.screen).filter(|p| p.iter().all(|x| x.is_finite())).map(|p| p.map(f64::from))
    }

    /// The least s in [`from`, `to`] at which `line` is in the slab of pixel `k`, with the
    /// pixel's material: its depth along the pixel's ray is linear in s. `None` where it never
    /// is, the pixel's hit is a miss or the pixel is outside the frame.
    #[inline]
    pub fn first(&self, k: [i64; 2], line: &Line, from: f64, to: f64) -> Option<(f64, u16)> {
        if (0..2).any(|a| k[a] < 0 || k[a] >= i64::from(self.screen[a])) {
            return None;
        }
        let hit = laid::Indexed::hit(&*self.hits, k[1] as usize * self.screen[0] as usize + k[0] as usize);
        if hit.material == 0 {
            return None;
        }
        let own = self.camera.ray(k.map(|x| x as u32), self.screen).ray;
        let (o, d) = (own.origin.map(f64::from), own.dir.map(f64::from));
        let along = |v: [f64; 3]| (v[0] * d[0] + v[1] * d[1] + v[2] * d[2]) / (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]);
        let (at, grows) = (along([0, 1, 2].map(|a| line.o[a] - o[a])), along(line.d));
        let near = f64::from(hit.t);
        let far = near + self.depth;
        let start = at + grows * from;
        let s = if start < near && grows > 0.0 {
            (near - at) / grows
        } else if start > far && grows < 0.0 {
            (far - at) / grows
        } else if start >= near && start <= far {
            from
        } else {
            return None;
        };
        (s <= to).then_some((s.max(from), hit.material))
    }
}

/// The hit `s` along `line` in a slab of `material`.
#[inline]
pub fn met<O: Members>(none: O, line: &Line, (s, material): (f64, u16)) -> Hit<O> {
    Hit::of(none, s as f32, ray_query::cell_behind64(line.o, line.d, s, line.d), material)
}
