//! Shading with sunlight seen through a uniform medium lit by the sun (subtype `light`
//! `seen_through`, light shafts): the surface's colour c as one shadow ray shows it
//! (`sky::sun::shade`, the sky on a miss), seen along the camera's ray through a medium of
//! `density` per unit of t up to the hit's t, or up to [`FAR`] on a miss: L that length, the
//! pixel is c exp(-density L) plus, per light, its strength (at the ray's middle, L / 2) times
//! its S, all summed by `crate::mean::Exact`. A light's S is its in-scattered share: the ray cut in `steps` equal parts, part i
//! (from the eye) from L i / steps to L (i + 1) / steps, its share e_i q of 1 - exp(-density
//! L), e_i = exp(-density (L (i / steps))) and q = `sky::seen_through::share`(density (L /
//! steps)), 1 - exp(-density L / steps) without cancellation; S the sum (`crate::mean::Exact`)
//! over the parts seen: those whose middle, the ray at L ((i + 1/2) / steps)
//! (`sky::sun::at`), sends one shadow ray towards the light meeting nothing before it.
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

use crate::edges::{
    camera::Camera,
    field::self,
    the_world::lighting::sky::{self, sun, Lights},
    the_world::materials::{self, pictures::{self, Textures, Textured}},
    ray_query::{self, Hit, Orientation, Place, RayQuery, Set},
    the_world::lighting::lights::{self, Light},
};
use mr_core::{Component, DynNode, FnDecl, Io, Ray};
use crate::image::Rgb;
use crate::nodes::sunlit_shading::{self, Inputs};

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
fn shade<S: Set, I: Set, Q: RayQuery<I> + ?Sized, F, const H: u32>(
    h: &Hit<S>, ray: &Ray, node: &Node<F, H>, list: &[materials::Material], l: &Lights, ls: &[Light], query: &Q, pics: Option<&Textures>,
) -> Rgb {
    let (c, length) = if h.material == 0 {
        (Rgb(l.sky), FAR)
    } else {
        let n = h.part::<Orientation>();
        let c = pictures::surface(list, pics, h.material, || (ray_query::side(n), h.part::<Place>()));
        (sun::shade(c, n, h.t, ray, l, ls, |o, li, d| sunlit_shading::shadow(query, o, li, d)), h.t)
    };
    let density = node.density;
    let fade = (-density * length).exp();
    let steps = node.steps as f32;
    let q = sky::seen_through::share(density * (length / steps));
    let mut sums = [crate::mean::Exact::default(); 3];
    (0..3).for_each(|k| sums[k].add(c[k] * fade, 1));
    for li in ls {
        let mut shares = crate::mean::Exact::default();
        for i in 0..node.steps {
            let p = sun::at(ray, length * ((i as f32 + 0.5) / steps));
            if sunlit_shading::shadow(query, p, li, lights::toward(li, p)) == 1.0 {
                shares.add((-density * (length * (i as f32 / steps))).exp() * q, 1);
            }
        }
        let scattered = shares.sum();
        let s = lights::strength(li, sun::at(ray, length * 0.5));
        (0..3).for_each(|k| sums[k].add(s[k] * scattered, 1));
    }
    Rgb(sums.map(|e| e.sum()))
}

/// The same per pixel, in WGSL: the surface as one shadow ray shows it, then the march.
const WGSL: &str = concat!(
    "\n$with textures\n",
    pictures::texel_wgsl!(),
    "$end\n",
    sky::sun::shade_wgsl!("hits", "materials", "sky", "lights", "camera"),
    sky::sun::shadow_wgsl!("query"),
    "
fn $self.open(px: vec2<u32>, origin: vec3<f32>, n: vec3<f32>) -> f32 { return 1.0; }

fn $self.seen(px: vec2<u32>, origin: vec3<f32>, l: Light, d: vec3<f32>) -> f32 { return $self.shadow(origin, l, d); }

fn $self.shafts(px: vec2<u32>, screen: vec2<u32>, h: $type.hits) -> Rgb {
    let surface = $self.shaded(px, screen, h);
    var length = 128.0;
    if (h.material != 0u) { length = h.t; }
    let density = max(f32($knob.density), 0.0);
    let fade = exp(-density * length);
    let r = $camera.ray(px, screen);
    let count = clamp(u32($knob.steps), 1u, 32u);
    let steps = f32(count);
    let q = lights_share(density * (length / steps));
    var er: array<i32, 21>;
    var eg: array<i32, 21>;
    var eb: array<i32, 21>;
    $self.exact_add(&er, surface.x * fade, 1);
    $self.exact_add(&eg, surface.y * fade, 1);
    $self.exact_add(&eb, surface.z * fade, 1);
    for (var j = 0u; j < $count.lights; j++) {
        let li = $any.lights(j);
        var shares: array<i32, 21>;
        for (var i = 0u; i < count; i++) {
            let p = r.origin + r.dir * (length * ((f32(i) + 0.5) / steps));
            if ($self.shadow(p, li, light_toward(li, p)) == 1.0) {
                $self.exact_add(&shares, exp(-density * (length * (f32(i) / steps))) * q, 1);
            }
        }
        let scattered = $self.exact_sum(&shares);
        let s = light_strength(li, r.origin + r.dir * (length * 0.5));
        $self.exact_add(&er, s.x * scattered, 1);
        $self.exact_add(&eg, s.y * scattered, 1);
        $self.exact_add(&eb, s.z * scattered, 1);
    }
    return $self.at(vec3<f32>($self.exact_sum(&er), $self.exact_sum(&eg), $self.exact_sum(&eb)));
}
"
);

/// The node: the parts its hits hold, the medium's density and the parts of a ray.
pub struct Node<F, const H: u32> {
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
pub fn shafts<O: Set, I: Set, C: Camera + ?Sized, Q: RayQuery<I> + ?Sized, F: Set, const H: u32>(
    node: &Node<F, H>,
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
    Rgb::at::<H>(shade(h, &cam.ray(px, extent), node, list, l, ls, query, pics.map(|p| &**p)).0)
}
ray_query::holdings!(shafts<C: Camera, Q: RayQuery<I>>(node: &Node<F, headroom>, px: [u32; 2], extent: [u32; 2],
    h: &Hit<O>, list: &materials::Value, l: &Lights, ls: &lights::Value, cam: &C, query: &Q) -> Rgb;
    [textures: Textured => ref pics: Option<&pictures::Value>]; const [headroom]);

impl<F: Set, const H: u32> DynNode for Node<F, H> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.held;
        ray_query::run(self, held, io)
    }
}

impl<F: Set, const H: u32> ray_query::Holding for Node<F, H> {
    fn run<S: Set>(&mut self, io: &mut Io) {
        let node = &*self;
        sunlit_shading::run::<S, F, H>(io, |_, h, ray, i: &Inputs| shade(h, ray, node, i.list, &i.sky, i.lights, i.query, i.pics));
    }
}

/// Makes its node with the features it is given, from its fields.
struct Make(Node<(), 0>);

impl crate::image::PickFormed for Make {
    type Out = Box<dyn DynNode>;
    fn make<F: Set, const H: u32>(self) -> Box<dyn DynNode> {
        let Node { held, density, steps, .. } = self.0;
        Box::new(Node::<F, H> { held, density, steps, features: PhantomData })
    }
}

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: sunlit_shading::ports(sunlit_shading::hits(), sky::seen_through::port("sky")),
        outputs: vec![field::port::<Rgb>("colour")],
        knobs: crate::edges::the_world::lighting::sky::knobs::SUNLIT_MEDIUM.to_vec(),
        functions: vec![FnDecl { name: "shafts", ..sunlit_shading::function(vec!["scalar", "wgsl"]) }],
        code: vec![
            ("wgsl", WGSL),
            ("scalar", ray_query::holdings_code!("shafts", "hits", "query"; [textures]; const [headroom])),
        ],
        meta: &[("is", "technique"), ("light", "seen_through")],
        // Rounding: by the optical depth, 3 steps below 1, 4 below 4, beyond 3/2 density L
        // (scalar, `BOUND`); on a GPU a few more (its exp and division not correctly rounded),
        // and under a point light's inverse-square term the hit point's other rounding there
        // (the camera's ray and the query's t by another formula): 78 steps seen (light_mix,
        // NVIDIA; 124 on llvmpipe), 3 under direction lights alone.
        loss: mr_core::Loss::Rounding(&[("cpu", 2), ("gpu", 124)]),
        ..Component::new(
            "The surface as one shadow ray shows it, seen through a uniform medium: times exp(-density t), plus the sun's strength times the shares of 1 - exp(-density t) of the ray's parts whose middle sees the sun; sky on a miss, through the medium up to a far distance.",
            mr_core::node_maker(|k| {
                let density = (k.get("density") as f32).max(0.0);
                crate::image::pick_formed::<holds::Features, _>(k, Make(Node { held: ray_query::held_in(k, 0), density, steps: (k.get("steps") as u32).clamp(1, MOST), features: PhantomData }))
            }),
        )
    })
}
