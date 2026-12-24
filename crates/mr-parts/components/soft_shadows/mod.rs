//! Shading with the world's lights across their extent, through surfaces letting light through:
//! one surface as `sky::sun::shade` states it, a light seen from the hit point being the share of `rays`
//! shadow rays meeting nothing before the light (`lights::reach`, in units of their direction):
//! ray i towards d + x u + y v, d the light's direction, (u, v) its `lights::extent` (a
//! direction light's disc of its angular size, an area's edges), (x, y) the pixel's place i on
//! the light's shape (`lights::Shape::place`, divided by 2048), each step an f32 one; the share
//! k / rays correctly rounded (in WGSL by `field::map::quotient_wgsl!`). A light of no extent (angular
//! size 0, a point), or made without the feature `extent` (its lights read `lights::across`):
//! one ray along d, the shading of one shadow ray bit for bit. With the feature `transparency`
//! (scalar only; its WGSL lacks it): front to back along the camera's ray, each surface met so
//! shaded, weighted by the share of light the surfaces before it let through and by the share it
//! does not let through itself (`sunlit_shading::through`: its material's number, refined by
//! its texture with textures, `materials::transmission`), the query asked again behind each, up
//! to `layers` surfaces (a knob); and each shadow ray so goes on through the surfaces it meets,
//! bringing the product of the shares they let through (`sunlit_shading::seen`), exactly summed.
//! Without it, the first surface alone, every surface stopping a shadow ray. Scalar by its
//! node object (its query read as one of plain hits) and built together by its element function
//! (per holding of its hits and of its query); WGSL calling the query as primary rays do.

use crate::edges::{
    camera::Camera,
    field,
    the_world::lighting::{lights::{self, Extended, Light}, sky::{self, sun, Lights}},
    the_world::materials::{self, transmission},
    ray_query::{self, Hit, Orientation, RayQuery, Set},
};
use crate::nodes::sunlit_shading::{self, Inputs, Panes, Transparent};
use mr_core::{Members, Component, DynNode, Io, Ray};
use crate::image::Rgb;

/// The most rays per hit.
const MOST: u32 = 16;

/// The share of `light` seen from `origin` along `d` at pixel `px`, per colour, by `rays` rays
/// across its extent where `across` (made with the feature `extent`), else by one ray along `d`,
/// by a query of hits holding `I`, through `panes` where given.
#[allow(clippy::too_many_arguments)]
fn seen<I: Set, Q: RayQuery<I> + ?Sized, J: Set, B: RayQuery<J> + ?Sized>(
    query: &Q, panes: Option<&Panes<B>>, origin: [f32; 3], light: &Light, d: [f32; 3], px: [u32; 2], rays: u32, across: bool,
) -> [f32; 3] {
    let one = || sunlit_shading::seen(query, panes, origin, light, 1, |_| d);
    if !across {
        return one();
    }
    let (u, v) = lights::extent(light, origin);
    if u.iter().chain(&v).all(|&c| c == 0.0) {
        return one();
    }
    sunlit_shading::seen(query, panes, origin, light, rays, |i| {
        let [a, b] = lights::shape(light).place(px, i);
        let (x, y) = (a as f32 * (1.0 / sun::HALF as f32), b as f32 * (1.0 / sun::HALF as f32));
        [0, 1, 2].map(|k| d[k] + (x * u[k] + y * v[k]))
    })
}

/// The colour of hit `h`, met along `ray` at pixel `px`, by a query of hits holding `I` (none
/// of its parts read), each light across its extent where `across`, through `panes` where given.
#[allow(clippy::too_many_arguments)]
fn shade<S: Members, I: Set, Q: RayQuery<I> + ?Sized, J: Set, B: RayQuery<J> + ?Sized>(
    h: &Hit<S>, ray: &Ray, px: [u32; 2], rays: u32, across: bool, list: &[materials::Material], l: &Lights, ls: &[Light], faintest: f32, query: &Q,
    panes: Option<&Panes<B>>, pics: materials::Seen,
) -> Rgb {
    if h.material == 0 {
        return Rgb(l.sky);
    }
    let n = h.part::<Orientation>();
    let c = pics.surface(h, list);
    sun::shade(c, n, h.t, ray, l, ls, faintest, |o, _, li, d| seen(query, panes, o, li, d, px, rays, across))
}

/// The same per pixel, in WGSL: the side's light unoccluded, each light seen by the share of
/// free rays towards places across its extent.
const WGSL: &str = concat!(
    crate::random::hash_wgsl!(),
    sky::sun::place_wgsl!(),
    field::map::quotient_wgsl!(),
    materials::seen_wgsl!("hits"),
    sky::sun::shade_wgsl!("hits", "materials", "sky", "lights", "camera"),
    "
fn $self.open(px: vec2<u32>, h: $type.hits, origin: vec3<f32>, n: vec3<f32>) -> f32 { return 1.0; }

// A light of no extent: one ray along d (one cast site only: a second one beside the loop's
// kept the GPU from ending).
// Made without the feature extent: the same, every light of no extent.
fn $self.seen(px: vec2<u32>, origin: vec3<f32>, l: Light, d: vec3<f32>) -> f32 {
    let e = light_extent(l, origin);
    let u = e[0];
    let v = e[1];
$with extent
    let none = all(u == vec3<f32>(0.0)) && all(v == vec3<f32>(0.0));
$else
    let none = true;
$end
    let reach = light_reach(l, origin);
    let rays = select(clamp(u32($knob.rays), 1u, 16u), 1u, none);
    var free = 0;
    for (var i = 0u; i < rays; i++) {
        let p = $self.place(px, i, light_shape(l));
        let x = f32(p.x) * (1.0 / 2048.0);
        let y = f32(p.y) * (1.0 / 2048.0);
        let dir = select(d + (x * u + y * v), d, none);
        let q = $query.cast(Ray(origin, dir), reach);
        if (q.material == 0u) { free += 1; }
    }
    return $self.quotient(free, i32(rays));
}
"
);

/// The node: its rays per hit and light, the most surfaces met along one ray, how strong a light
/// counts (`lights::faintest`) and the features it is made with.
pub struct Node {
    rays: u32,
    layers: u32,
    faintest: f32,
    features: mr_core::Chosen<holds::Features>,
}

/// `colour` per pixel, for scalar code built together (one function per holding of its hits
/// and of the query it calls, so the build names the types: [`holds`]); generic over the camera
/// and the query, so either is compiled in where the build gives it as its provider's own value.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn colour<O: Members, I: Set, C: Camera + ?Sized, Q: RayQuery<I> + ?Sized, F: Members>(
    node: &Node,
    px: [u32; 2],
    extent: [u32; 2],
    h: &Hit<O>,
    list: &materials::Value,
    l: &Lights,
    ls: &lights::Value,
    cam: &C,
    query: &Q,
    f: F,
    seen: materials::Seen,
    shares: Option<&transmission::Value>,
) -> Rgb {
    let (across, panes) = (f.holds::<Extended>(), Panes::of(query, shares, &seen, node.layers));
    let c = sunlit_shading::through(h, &cam.ray(px, extent), panes.as_ref(), |h, ray| {
        shade(h, ray, px, node.rays, across, list, l, ls, node.faintest, query, panes.as_ref(), seen)
    });
    Rgb(c.0)
}
materials::seen_holdings!([ray_query::holdings] colour<C: Camera, Q: RayQuery<I>>(node: &Node, px: [u32; 2], extent: [u32; 2],
    h: &Hit<O>, list: &materials::Value, l: &Lights, ls: &lights::Value, cam: &C, query: &Q) -> Rgb;
    []; [extent: Extended, transparency: Transparent => ref shares: &transmission::Value]);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let (rays, layers, across) = (self.rays, self.layers, self.features.holds::<Extended>());
        sunlit_shading::run(io, self.features, |px, h, ray, i: &Inputs| {
            let panes = i.panes(layers);
            sunlit_shading::through(h, ray, panes.as_ref(), |h, ray| {
                shade(h, ray, px, rays, across, i.list, &i.sky, i.lights, self.faintest, i.query, panes.as_ref(), i.seen)
            })
        });
    }
}

pub type Is<'s> = crate::nodes::sunlit_shading::SunlitShading<'s>;

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: sunlit_shading::ports_through(sky::lit::port("sky"), lights::across("lights")),
        outputs: vec![field::port::<Rgb>("colour")],
        knobs: crate::edges::the_world::lighting::sky::knobs::SOFT_SHADOWS.iter().cloned().chain([sunlit_shading::layers_knob()]).collect(),
        functions: vec![sunlit_shading::function_through(vec!["scalar", "wgsl"])],
        code: vec![
            ("wgsl", WGSL),
            ("scalar", materials::seen_code!([ray_query::holdings_code] ("colour", "hits", "query"); []; [extent, transparency])),
        ],
        meta: &[("is", "technique")],
        // Rounding: exact on the CPU; on a GPU the hit point rounds otherwise (the camera's ray
        // and the query's t by another formula), which a point light's inverse-square term
        // amplifies: 105 steps seen (light_mix, NVIDIA), 172 on llvmpipe, a direction light's
        // term exact. With transparency its front-to-back sums in f32 differ from the
        // reference's back-to-front ones in f64, and the products of the shares its shadow rays
        // pass from the reference's in f64, by up to 2 steps together through the surfaces any
        // walk meets behind one another.
        loss: mr_core::Loss::Rounding(&[("cpu", 2), ("gpu", 172)]),
        ..Component::new(
            "The material's colour times the side's light, plus per light times its strength, n . toward and the share of shadow rays towards places across its extent meeting nothing; sky on a miss.",
            mr_core::node_maker(|k| {
                Box::new(Node {
                    rays: (k.get("rays") as u32).clamp(1, MOST),
                    layers: sunlit_shading::layers(k),
                    faintest: lights::faintest(k),
                    features: mr_core::made_with::<holds::Features>(k),
                })
            }),
        )
    })
}

#[cfg(test)]
mod tests;
