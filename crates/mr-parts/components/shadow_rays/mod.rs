//! Shading with sunlight and one shadow ray per hit: a miss shows the sky; a hit's colour is the
//! material's colour times the light on the face's side, plus the material's colour times the
//! sun's strength times n . toward where that is above 0 and a ray from the hit point towards
//! the sun meets nothing up to t = 1000. The hit point: the camera's ray for the pixel at the
//! hit's `t`, plus the orientation times 1/1024. Scalar by its node object (its query read as
//! one of plain hits) and built together by its element function (per holding of its hits and
//! of its query); WGSL calling the query as primary rays do. With the feature `textures`
//! (pictures fed on the port `pictures`): the material's colour is the texel at the place on
//! the side hit where its material has a picture there.
use std::marker::PhantomData;
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data,
    field::{self, Field},
    the_world::lighting::sky::{self, sun, Lights},
    the_world::materials::{self, pictures::{self, Textures, Textured}},
    ray_query::{self, Hit, Orientation, Place, Plain, RayQuery, Set},
    the_world::lighting::sunlight::Sunlight,
};
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, PickParts, Ray, Read, Write};
use crate::image::Rgb;

/// The colour of hit `h`, met along `ray`, by a query of hits holding `I` (none of its parts
/// read): the sun seen wholly where one ray towards it meets nothing; with `pics`, the surface's
/// colour by them.
#[allow(clippy::too_many_arguments)]
fn shade<S: Set, I: Set, Q: RayQuery<I> + ?Sized>(
    h: &Hit<S>, ray: &Ray, list: &[materials::Material], l: &Lights, sun: &Sunlight, query: &Q, pics: Option<&Textures>,
) -> Rgb {
    if h.material == 0 {
        return Rgb(l.sky);
    }
    let n = h.part::<Orientation>();
    let at = || (ray_query::side(n), h.part::<Place>());
    sun::shade(pictures::surface(list, pics, h.material, at), n, h.t, ray, l, sun.toward, sun.strength, |origin| if query.cast(&Ray { origin, dir: sun.toward }, sun::TMAX).is_none() { 1.0 } else { 0.0 })
}

/// The same per pixel, in WGSL: the side's light unoccluded, the sun seen by one ray.
const WGSL: &str = concat!(
    "\n$with textures\n",
    pictures::texel_wgsl!(),
    "$end\n",
    sky::sun::shade_wgsl!("hits", "materials", "lights", "sun", "camera"),
    sky::sun::shadow_wgsl!("query"),
    "
fn $self.open(px: vec2<u32>, origin: vec3<f32>, n: vec3<f32>) -> f32 { return 1.0; }

fn $self.seen(px: vec2<u32>, origin: vec3<f32>, d: vec3<f32>) -> f32 { return $self.shadow(origin, d); }
"
);

/// The node, made with the features `F`; its field: the parts its hits hold.
pub struct Node<F>(u32, PhantomData<F>);

/// `colour` per pixel, for scalar code built together (one function per holding of its hits
/// and of the query it calls, so the build names the types: [`holds`]); generic over the camera
/// and the query, so either is compiled in where the build gives it as its provider's own value;
/// made with the features `F` (given last).
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn colour<O: Set, I: Set, C: Camera + ?Sized, Q: RayQuery<I> + ?Sized, F: Set>(
    _: &Node<F>,
    px: [u32; 2],
    extent: [u32; 2],
    h: &Hit<O>,
    list: &materials::Value,
    l: &Lights,
    sun: &Sunlight,
    cam: &C,
    query: &Q,
    _: F,
    pics: Option<&pictures::Value>,
) -> Rgb {
    shade(h, &cam.ray(px, extent), list, l, sun, query, pics.map(|p| &**p))
}
ray_query::holdings!(colour<C: Camera, Q: RayQuery<I>>(node: &Node<F>, px: [u32; 2], extent: [u32; 2],
    h: &Hit<O>, list: &materials::Value, l: &Lights, sun: &Sunlight, cam: &C, query: &Q) -> Rgb;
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
        let sun: Sunlight = *io.input::<Sunlight>(4);
        let cam: &camera::Value = io.input(5);
        let query = ray_query::input::<Plain>(io, 6);
        let pics = mr_core::holds::<F, Textured>().then(|| &**io.input::<pictures::Value>(7));
        let (extent, rows) = (io.extent, io.rows);
        let row = hits.rows(extent[0], rows);
        let at = |px: [u32; 2]| &row[(px[1] - rows[0]) as usize * extent[0] as usize + px[0] as usize];
        let out = Field::from_fn(extent, rows, |px| shade(at(px), &cam.ray(px, extent), list, &l, &sun, &*query, pics));
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

/// Makes its node with the features it is given; its field: the parts its hits hold.
struct Make(u32);

impl PickParts for Make {
    type Out = Box<dyn DynNode>;
    fn make<F: Set>(self) -> Box<dyn DynNode> {
        Box::new(Node::<F>(self.0, PhantomData))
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
            sky::lit::port("lights"),
            crate::edges::the_world::port("sun").reads("lighting.sun"),
            camera::port("camera"),
            ray_query::port("query"),
            crate::edges::the_world::port("pictures").reads("materials.pictures").only_with(crate::featured::TEXTURES).optional(),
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
        meta: &[("is", "technique"), ("light", "shadowed")],
        ..Component::new(
            "The material's colour times the side's light, plus times the sun's strength and n . toward where a ray from the hit point to the sun meets nothing; sky on a miss.",
            mr_core::node_maker(|k| mr_core::pick_with::<holds::Features, _>(k, Make(ray_query::held_in(k, 0)))),
        )
    })
}
