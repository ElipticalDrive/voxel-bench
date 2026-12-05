//! The reference of shading with sunlight and shadow rays, per pixel as plainly as it is stated:
//! a miss shows the sky; a hit's colour is the material's colour (as the materials type states
//! it) times the light on the face's side (a hit with no orientation, from inside a cell, as
//! facing up), plus the material's colour times the sun's strength times n . toward where that
//! is above 0 and a ray from the hit point towards the sun meets nothing up to t = 1000. The hit
//! point: the camera's ray for the pixel at the hit's `t`, plus the orientation times 1/1024,
//! per component in that order, each step an f32 one.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data,
    field::{self, Field},
    lights::{self, Lights},
    materials,
    ray_query::{self, Hit, Orientation, Plain, RayQuery, Set},
    sunlight::{self, Sunlight},
};
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Ray, Read, Write};
use crate::image::Rgb;

/// How far the hit point is moved off the face, along its orientation.
const OFFSET: f32 = 1.0 / 1024.0;
/// How far a shadow ray goes.
const TMAX: f32 = 1000.0;

/// The colour of hit `h`, met along `ray`, by a query of hits holding `I` (none of its parts
/// read).
fn shade<S: Set, I: Set, Q: RayQuery<I> + ?Sized>(h: &Hit<S>, ray: &Ray, list: &[materials::Material], l: &Lights, sun: &Sunlight, query: &Q) -> Rgb {
    if h.material == 0 {
        return l.sky;
    }
    let c = materials::colour(list, h.material);
    let n = h.part::<Orientation>();
    let side = l.side(n);
    let d = sun.toward;
    let facing = n[0] * d[0] + n[1] * d[1] + n[2] * d[2];
    let mut direct = 0.0;
    if facing > 0.0 {
        let origin = [0, 1, 2].map(|k| ray.origin[k] + ray.dir[k] * h.t + n[k] * OFFSET);
        if query.cast(&Ray { origin, dir: d }, TMAX).is_none() {
            direct = facing;
        }
    }
    [0, 1, 2].map(|k| c[k] * side + c[k] * sun.strength[k] * direct)
}

/// The node; its field: the parts its hits hold.
pub struct Node(u32);

/// `colour` per pixel, for scalar code built together (one function per holding of its hits
/// and of the query it calls, so the build names the types: [`holds`]); generic over the camera
/// and the query, so either is compiled in where the build gives it as its provider's own value.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn colour<O: Set, I: Set, C: Camera + ?Sized, Q: RayQuery<I> + ?Sized>(
    _: &Node,
    px: [u32; 2],
    extent: [u32; 2],
    h: &Hit<O>,
    list: &materials::Value,
    l: &Lights,
    sun: &Sunlight,
    cam: &C,
    query: &Q,
) -> Rgb {
    shade(h, &cam.ray(px, extent), list, l, sun, query)
}
ray_query::holdings!(colour<C: Camera, Q: RayQuery<I>>(node: &Node, px: [u32; 2], extent: [u32; 2],
    h: &Hit<O>, list: &materials::Value, l: &Lights, sun: &Sunlight, cam: &C, query: &Q) -> Rgb);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.0;
        ray_query::run(self, held, io)
    }
}

impl ray_query::Holding for Node {
    fn run<S: Set>(&mut self, io: &mut Io) {
        let hits: field::Value<Hit<S>> = io.input::<field::Value<Hit<S>>>(0).clone();
        let list: &materials::Value = io.input(2);
        let l: Lights = *io.input::<Lights>(3);
        let sun: Sunlight = *io.input::<Sunlight>(4);
        let cam: &camera::Value = io.input(5);
        let query = ray_query::input::<Plain>(io, 6);
        let (extent, rows) = (io.extent, io.rows);
        let row = hits.rows(extent[0], rows);
        let at = |px: [u32; 2]| &row[(px[1] - rows[0]) as usize * extent[0] as usize + px[0] as usize];
        let out = Field::from_fn(extent, rows, |px| shade(at(px), &cam.ray(px, extent), list, &l, &sun, &*query));
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![
            field::parted::<ray_query::Hits>("hits").reads(ray_query::ORIENTATION),
            camera_data::port("view"),
            materials::port("materials"),
            lights::port("lights"),
            sunlight::port("sun"),
            camera::port("camera"),
            ray_query::port("query"),
        ],
        outputs: vec![field::port::<Rgb>("colour")],
        functions: vec![FnDecl {
            reads: vec![
                Read::Input { input: 0, how: Access::AtOwn },
                Read::Input { input: 2, how: Access::AtAny },
                Read::Input { input: 3, how: Access::AtAny },
                Read::Input { input: 4, how: Access::AtAny },
                Read::Input { input: 5, how: Access::Calls },
                Read::Input { input: 6, how: Access::Calls },
            ],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("colour", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        code: vec![("scalar", ray_query::holdings_code!("colour", "hits", "query"))],
        meta: &[("is", "reference"), ("light", "shadowed")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: the material's colour times the side's light, plus times the sun's strength and n . toward where a ray from the hit point to the sun meets nothing; sky on a miss.",
            mr_core::node_maker(|k| Box::new(Node(ray_query::held_in(k, 0)))),
        )
    }
}
