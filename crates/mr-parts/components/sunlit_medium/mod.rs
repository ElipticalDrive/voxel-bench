//! Shading with sunlight seen through a uniform medium lit by the sun (subtype `light`
//! `medium`, light shafts): the surface's colour c as one shadow ray shows it
//! (`lights::sun::shade`, the sky on a miss), seen along the camera's ray through a medium of
//! `density` per unit of t up to the hit's t, or up to [`FAR`] on a miss: L that length, the
//! pixel is c exp(-density L) plus the sun's strength times S, the two summed by
//! `crate::mean::sum`. S is the in-scattered share: the ray cut in `steps` equal parts, part i
//! (from the eye) from L i / steps to L (i + 1) / steps, its share e_i q of 1 - exp(-density
//! L), e_i = exp(-density (L (i / steps))) and q = `lights::medium::share`(density (L /
//! steps)), 1 - exp(-density L / steps) without cancellation; S the sum (`crate::mean::Exact`)
//! over the parts seen: those whose middle, the ray at L ((i + 1/2) / steps)
//! (`lights::sun::at`), sends one shadow ray towards the sun meeting nothing up to t = 1000.
//! The shares telescope: where every part is seen S is 1 - exp(-density L) up to rounding, the
//! medium's closed form with the sun's strength scattered in. Density 0 through the same
//! arithmetic (exp(0) = 1, q = 0): the shading of one shadow ray bit for bit. Rounding: each
//! share within a few steps of its value whatever the density (no difference of near values),
//! but the argument of each exponential is rounded, so the scalar pixel keeps within 3 steps of
//! the same sum in f64 below optical depth density L 1, 4 below 4, beyond up to 3/2 density L
//! (`BOUND`, asserted by its unit test); on a GPU its `exp` is not correctly rounded (and its
//! division not), a few steps more. Scalar by its node object (its query read as one of plain
//! hits) and built together by its element function (per holding of its hits and of its
//! query); WGSL calling the query as primary rays do.
#[cfg(test)]
mod tests;

use std::marker::PhantomData;
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data,
    field::{self, Field},
    lights::{self, sun, Lights},
    materials::{self, pictures::{self, Pictures, Textured}},
    ray_query::{self, Hit, Orientation, Place, Plain, RayQuery, Set},
    sunlight::{self, Sunlight},
};
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, PickParts, Ray, Read, Write};
use crate::image::Rgb;

/// How far the medium reaches along a ray meeting nothing.
pub const FAR: f32 = 128.0;
/// The most parts of a ray.
const MOST: u32 = 32;
/// The steps (f32s in between) the scalar march keeps within of its own sum in f64, by the
/// optical depth density L: 3 below 1, 4 below 4, beyond 3/2 density L (the argument of each
/// exponential rounded up to three times, each time off by half a step of it, so its value by
/// up to 3/2 density L steps where the farthest parts make the pixel).
#[cfg(test)]
const BOUND: fn(f64) -> u32 = |depth| if depth < 1.0 { 3 } else if depth < 4.0 { 4 } else { (1.5 * depth).ceil() as u32 };

/// The colour of hit `h`, met along `ray`, by a query of hits holding `I` (none of its parts
/// read), seen through the medium of `node`.
#[allow(clippy::too_many_arguments)]
fn shade<S: Set, I: Set, Q: RayQuery<I> + ?Sized, F>(
    h: &Hit<S>, ray: &Ray, node: &Node<F>, list: &[materials::Material], l: &Lights, sun: &Sunlight, query: &Q, pics: Option<&Pictures>,
) -> Rgb {
    let free = |origin: [f32; 3]| query.cast(&Ray { origin, dir: sun.toward }, sun::TMAX).is_none();
    let (c, length) = if h.material == 0 {
        (l.sky, FAR)
    } else {
        let n = h.part::<Orientation>();
        let c = sun::shade(pictures::surface(list, pics, h.material, || (ray_query::side(n), h.part::<Place>())), n, h.t, ray, l, sun.toward, sun.strength, |o| if free(o) { 1.0 } else { 0.0 });
        (c, h.t)
    };
    let density = node.density;
    let fade = (-density * length).exp();
    let steps = node.steps as f32;
    let q = lights::medium::share(density * (length / steps));
    let mut shares = crate::mean::Exact::default();
    for i in 0..node.steps {
        if free(sun::at(ray, length * ((i as f32 + 0.5) / steps))) {
            shares.add((-density * (length * (i as f32 / steps))).exp() * q, 1);
        }
    }
    let scattered = shares.sum();
    [0, 1, 2].map(|k| crate::mean::sum([c[k] * fade, sun.strength[k] * scattered]))
}

/// The same per pixel, in WGSL: the surface as one shadow ray shows it, then the march.
const WGSL: &str = concat!(
    "\n$with textures\n",
    pictures::texel_wgsl!(),
    "$end\n",
    lights::sun::shade_wgsl!("hits", "materials", "lights", "sun", "camera"),
    lights::sun::shadow_wgsl!("query"),
    "
fn $self.open(px: vec2<u32>, origin: vec3<f32>, n: vec3<f32>) -> f32 { return 1.0; }

fn $self.seen(px: vec2<u32>, origin: vec3<f32>, d: vec3<f32>) -> f32 { return $self.shadow(origin, d); }

fn $self.shafts(px: vec2<u32>, screen: vec2<u32>, h: $type.hits) -> Rgb {
    let surface = $self.colour(px, screen, h);
    var length = 128.0;
    if (h.material != 0u) { length = h.t; }
    let density = max(f32($knob.density), 0.0);
    let fade = exp(-density * length);
    let s = $any.sun(0u);
    let r = $camera.ray(px, screen);
    let d = vec3<f32>(s.dx, s.dy, s.dz);
    let count = clamp(u32($knob.steps), 1u, 32u);
    let steps = f32(count);
    let q = lights_share(density * (length / steps));
    var shares: array<i32, 21>;
    for (var i = 0u; i < count; i++) {
        let m = length * ((f32(i) + 0.5) / steps);
        if ($self.shadow(r.origin + r.dir * m, d) == 1.0) {
            $self.exact_add(&shares, exp(-density * (length * (f32(i) / steps))) * q, 1);
        }
    }
    let scattered = $self.exact_sum(&shares);
    return Rgb($self.exact_sum2(surface.x * fade, s.r * scattered), $self.exact_sum2(surface.y * fade, s.g * scattered), $self.exact_sum2(surface.z * fade, s.b * scattered));
}
"
);

/// The node: the parts its hits hold, the medium's density and the parts of a ray.
pub struct Node<F> {
    held: u32,
    density: f32,
    steps: u32,
    features: PhantomData<F>,
}

/// `shafts` per pixel, for scalar code built together (one function per holding of its hits
/// and of the query it calls, so the build names the types: [`holds`]); generic over the camera
/// and the query, so either is compiled in where the build gives it as its provider's own value.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn shafts<O: Set, I: Set, C: Camera + ?Sized, Q: RayQuery<I> + ?Sized, F: Set>(
    node: &Node<F>,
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
    shade(h, &cam.ray(px, extent), node, list, l, sun, query, pics.map(|p| &**p))
}
ray_query::holdings!(shafts<C: Camera, Q: RayQuery<I>>(node: &Node<F>, px: [u32; 2], extent: [u32; 2],
    h: &Hit<O>, list: &materials::Value, l: &Lights, sun: &Sunlight, cam: &C, query: &Q) -> Rgb;
    [textures: Textured => ref pics: Option<&pictures::Value>]);

impl<F: Set> DynNode for Node<F> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.held;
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
        let node = &*self;
        let out = Field::from_fn(extent, rows, |px| shade(at(px), &cam.ray(px, extent), node, list, &l, &sun, &*query, pics));
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

/// The knobs: the medium's density and the parts of a ray.
fn knobs() -> Vec<KnobDecl> {
    vec![
        KnobDecl { name: "density", default: 0.02, doc: "how thick the medium is, per unit of distance along the ray (0: none, the surface as one shadow ray shows it)", ..Default::default() },
        KnobDecl { name: "steps", default: 8.0, doc: "how many equal parts of the ray send a shadow ray towards the sun, 1 to 32 (whole)", ..Default::default() },
    ]
}

/// Makes its node with the features it is given, from its fields.
struct Make(Node<()>);

impl PickParts for Make {
    type Out = Box<dyn DynNode>;
    fn make<F: Set>(self) -> Box<dyn DynNode> {
        let Node { held, density, steps, .. } = self.0;
        Box::new(Node::<F> { held, density, steps, features: PhantomData })
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![
            field::parted::<ray_query::Hits>("hits")
                .reads(ray_query::ORIENTATION)
                .reads_with(ray_query::PLACE, pictures::TEXTURES),
            camera_data::port("view"),
            materials::port("materials"),
            lights::medium::port("lights"),
            sunlight::port("sun"),
            camera::port("camera"),
            ray_query::port("query"),
            pictures::port("pictures"),
        ],
        outputs: vec![field::port::<Rgb>("colour")],
        knobs: knobs(),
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
            ..FnDecl::new("shafts", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        code: vec![
            ("wgsl", WGSL),
            ("scalar", ray_query::holdings_code!("shafts", "hits", "query"; [textures])),
        ],
        meta: &[("is", "technique"), ("light", "medium")],
        // Rounding: by the optical depth, 3 steps below 1, 4 below 4, beyond 3/2 density L
        // (scalar, `BOUND`); on a GPU a few more (its exp and division not correctly rounded).
        loss: mr_core::Loss::Rounding,
        ..Component::new(
            "The surface as one shadow ray shows it, seen through a uniform medium: times exp(-density t), plus the sun's strength times the shares of 1 - exp(-density t) of the ray's parts whose middle sees the sun; sky on a miss, through the medium up to a far distance.",
            mr_core::node_maker(|k| {
                let density = (k.get("density") as f32).max(0.0);
                mr_core::pick_with::<holds::Features, _>(k, Make(Node { held: ray_query::held_in(k, 0), density, steps: (k.get("steps") as u32).clamp(1, MOST), features: PhantomData }))
            }),
        )
    }
}
