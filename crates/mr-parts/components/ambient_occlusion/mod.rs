//! Shading with sunlight, one shadow ray and a few occlusion rays per hit (subtype `light`
//! `occluded`): a miss shows the sky; a hit's colour is the material's colour times the light
//! on the face's side times the share of the occlusion rays meeting nothing, plus the
//! material's colour times the sun's strength times n . toward where that is above 0 and a ray
//! from the hit point towards the sun meets nothing up to t = 1000. Occlusion rays: the first
//! `rays` of the eight cube diagonals, each turned to the face's side, reaching t = 2 (in units
//! of the diagonal); a hit with no orientation is unoccluded. The hit point: the camera's ray
//! at the hit's `t`, plus the orientation times 1/1024. Scalar by its node object (its query
//! read as one of plain hits) and built together by its element function (per holding of its
//! hits and of its query); WGSL calling the query as primary rays do.
use std::marker::PhantomData;
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data,
    field::{self, Field},
    the_world::lighting::sky::{self, sun, Lights},
    the_world::materials::{self, pictures::{self, Textures, Textured}},
    ray_query::{self, Hit, Orientation, Place, Plain, RayQuery, Set},
    the_world::lighting::lights::{self, Light},
};
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, PickParts, Ray, Read, Write};
use crate::image::Rgb;

/// How far an occlusion ray goes, in units of its direction (a cube's diagonal, length sqrt 3).
const REACH: f32 = 2.0;

/// Diagonal `i` (0 to 7): per axis x, y, z, -1 where bit 0, 1, 2 of `i` is set, else 1.
fn diagonal(i: u32) -> [f32; 3] {
    [0, 1, 2].map(|a| if i >> a & 1 == 1 { -1.0 } else { 1.0 })
}

/// The colour of hit `h`, met along `ray`, by `rays` occlusion rays of a query of hits holding
/// `I` (none of its parts read).
#[allow(clippy::too_many_arguments)]
fn shade<S: Set, I: Set, Q: RayQuery<I> + ?Sized>(
    h: &Hit<S>, ray: &Ray, list: &[materials::Material], l: &Lights, ls: &[Light], query: &Q, rays: u32, pics: Option<&Textures>,
) -> Rgb {
    if h.material == 0 {
        return Rgb(l.sky);
    }
    let n = h.part::<Orientation>();
    let origin = sun::point(sun::at(ray, h.t), n);
    let mut share = 1.0;
    if n != [0.0; 3] {
        let free = (0..rays)
            .filter(|&i| {
                let e = diagonal(i);
                let dir = if n[0] * e[0] + n[1] * e[1] + n[2] * e[2] < 0.0 { e.map(|x| -x) } else { e };
                query.cast(&Ray { origin, dir }, REACH).is_none()
            })
            .count();
        share = free as f32 / rays as f32;
    }
    let d = sun.toward;
    sun::lit(pictures::surface(list, pics, h.material, || (ray_query::side(n), h.part::<Place>())), n, l, share, d, sun.strength, || if query.cast(&Ray { origin, dir: d }, sun::TMAX).is_none() { 1.0 } else { 0.0 })
}

/// The same per pixel, in WGSL: the side's light times the share of free occlusion rays, the
/// sun seen by one ray.
const WGSL: &str = concat!(
    field::map::quotient_wgsl!(),
    "\n$with textures\n",
    pictures::texel_wgsl!(),
    "$end\n",
    sky::sun::shade_wgsl!("hits", "materials", "sky", "lights", "camera"),
    sky::sun::shadow_wgsl!("query"),
    "
fn $self.open(px: vec2<u32>, origin: vec3<f32>, n: vec3<f32>) -> f32 {
    if (all(n == vec3<f32>(0.0))) { return 1.0; }
    let rays = clamp(u32($knob.rays), 1u, 8u);
    var free = 0u;
    for (var i = 0u; i < rays; i++) {
        // Diagonal i: -1 on each axis whose bit of i is set, turned to the face's side.
        var e = vec3<f32>(1.0);
        if ((i & 1u) != 0u) { e.x = -1.0; }
        if ((i & 2u) != 0u) { e.y = -1.0; }
        if ((i & 4u) != 0u) { e.z = -1.0; }
        if (n.x * e.x + n.y * e.y + n.z * e.z < 0.0) { e = -e; }
        let q = $query.cast(Ray(origin, e), 2.0);
        if (q.material == 0u) { free += 1u; }
    }
    return $self.quotient(i32(free), i32(rays));
}

fn $self.seen(px: vec2<u32>, origin: vec3<f32>, l: Light, d: vec3<f32>) -> f32 { return $self.shadow(origin, l, d); }
"
);

/// The node; its field: the parts its hits hold.
pub struct Node<F>(u32, u32, PhantomData<F>);

/// `colour` per pixel, for scalar code built together (one function per holding of its hits
/// and of the query it calls, so the build names the types: [`holds`]); generic over the camera
/// and the query, so either is compiled in where the build gives it as its provider's own value.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn colour<O: Set, I: Set, C: Camera + ?Sized, Q: RayQuery<I> + ?Sized, F: Set>(
    node: &Node<F>,
    px: [u32; 2],
    extent: [u32; 2],
    h: &Hit<O>,
    list: &materials::Value,
    l: &Lights,
    ls: &lights::Value,
    cam: &C,
    query: &Q,
    _: F,
    pics: Option<&pictures::Value>,
) -> Rgb {
    shade(h, &cam.ray(px, extent), list, l, ls, query, node.1, pics.map(|p| &**p))
}
ray_query::holdings!(colour<C: Camera, Q: RayQuery<I>>(node: &Node<F>, px: [u32; 2], extent: [u32; 2],
    h: &Hit<O>, list: &materials::Value, l: &Lights, ls: &lights::Value, cam: &C, query: &Q) -> Rgb;
    [textures: Textured => ref pics: Option<&pictures::Value>]);

impl<F: Set> DynNode for Node<F> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.0;
        ray_query::run(self, held, io)
    }
}

impl<F: Set> ray_query::Holding for Node<F> {
    fn run<S: Set>(&mut self, io: &mut Io) {
        let hits: field::Value<Hit<S>> = io.input::<field::Value<Hit<S>>>(0).clone();
        let list: &materials::Value = io.input(2);
        let l: Lights = *io.input::<Lights>(3);
        let ls: &lights::Value = io.input(4);
        let cam: &camera::Value = io.input(5);
        let query = ray_query::input::<Plain>(io, 6);
        let pics = mr_core::holds::<F, Textured>().then(|| &**io.input::<pictures::Value>(7));
        let (extent, rows, rays) = (io.extent, io.rows, self.1);
        let row = hits.rows(extent[0], rows);
        let at = |px: [u32; 2]| &row[(px[1] - rows[0]) as usize * extent[0] as usize + px[0] as usize];
        let out = Field::from_fn(extent, rows, |px| shade(at(px), &cam.ray(px, extent), list, &l, ls, &*query, rays, pics));
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

/// Makes its node with the features it is given; its field: the parts its hits hold, its rays.
struct Make(u32, u32);

impl PickParts for Make {
    type Out = Box<dyn DynNode>;
    fn make<F: Set>(self) -> Box<dyn DynNode> {
        Box::new(Node::<F>(self.0, self.1, PhantomData))
    }
}

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: vec![
            field::parted::<ray_query::Hits>("hits")
                .reads(ray_query::ORIENTATION)
                .reads_with(ray_query::PLACE, pictures::TEXTURES),
            camera_data::port("view"),
            crate::edges::the_world::port("materials").reads("materials.colours"),
            sky::lit::port("sky"),
            crate::edges::the_world::port("lights").reads("lighting.lights").code("wgsl", lights::WGSL),
            camera::port("camera"),
            ray_query::port("query"),
            crate::edges::the_world::port("pictures").reads("materials.pictures").only_with(crate::featured::TEXTURES).optional(),
        ],
        outputs: vec![field::port::<Rgb>("colour")],
        knobs: crate::edges::the_world::lighting::sky::knobs::OCCLUSION_RAYS.to_vec(),
        functions: vec![FnDecl {
            reads: vec![
                Read::Input { input: 0, how: Access::AtOwn },
                Read::Input { input: 2, how: Access::AtAny },
                Read::Input { input: 3, how: Access::AtAny },
                Read::Input { input: 4, how: Access::AtAny },
                Read::Input { input: 5, how: Access::Calls },
                Read::Input { input: 6, how: Access::Calls },
                Read::Input { input: 7, how: Access::AtAny },
            ],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("colour", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        code: vec![
            ("wgsl", WGSL),
            ("scalar", ray_query::holdings_code!("colour", "hits", "query"; [textures])),
        ],
        meta: &[("is", "technique"), ("light", "occluded")],
        ..Component::new(
            "The material's colour times the side's light times the share of free occlusion rays, plus times the sun's strength and n . toward where a ray from the hit point to the sun meets nothing; sky on a miss.",
            mr_core::node_maker(|k| {
                mr_core::pick_with::<holds::Features, _>(k, Make(ray_query::held_in(k, 0), (k.get("rays") as u32).clamp(1, 8)))
            }),
        )
    })
}
