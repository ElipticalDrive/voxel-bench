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
//! does not let through itself (`sunlit_shading::through`: the texture `transmission` of the
//! world's map its material names, only with textures), the query asked again behind each, up
//! to `layers` surfaces (a knob); without it, the first surface alone. Scalar by its
//! node object (its query read as one of plain hits) and built together by its element function
//! (per holding of its hits and of its query); WGSL calling the query as primary rays do.

use crate::edges::{
    camera::Camera,
    field,
    the_world::lighting::{lights::{self, Extended, Light}, sky::{self, sun, Lights}},
    the_world::materials,
    ray_query::{self, Hit, Orientation, RayQuery, Set},
};
use crate::nodes::sunlit_shading::{self, Inputs, Transparent};
use mr_core::{Members, Component, DynNode, Io, Ray};
use crate::image::Rgb;

/// The most rays per hit.
const MOST: u32 = 16;

/// The share of `light` seen from `origin` along `d` at pixel `px` by `rays` rays across its
/// extent where `across` (made with the feature `extent`), else by one ray along `d`, by a query
/// of hits holding `I`.
#[allow(clippy::too_many_arguments)]
fn seen<I: Set, Q: RayQuery<I> + ?Sized>(query: &Q, origin: [f32; 3], light: &Light, d: [f32; 3], px: [u32; 2], rays: u32, across: bool) -> f32 {
    if !across {
        return sunlit_shading::shadow(query, origin, light, d);
    }
    let (u, v) = lights::extent(light, origin);
    if u.iter().chain(&v).all(|&c| c == 0.0) {
        return sunlit_shading::shadow(query, origin, light, d);
    }
    let reach = lights::reach(light, origin);
    let free = (0..rays)
        .filter(|&i| {
            let [a, b] = lights::shape(light).place(px, i);
            let (x, y) = (a as f32 * (1.0 / sun::HALF as f32), b as f32 * (1.0 / sun::HALF as f32));
            let dir = [0, 1, 2].map(|k| d[k] + (x * u[k] + y * v[k]));
            query.cast(&Ray { origin, dir }, reach).is_none()
        })
        .count();
    free as f32 / rays as f32
}

/// The colour of hit `h`, met along `ray` at pixel `px`, by a query of hits holding `I` (none
/// of its parts read), each light across its extent where `across`.
#[allow(clippy::too_many_arguments)]
fn shade<S: Members, I: Set, Q: RayQuery<I> + ?Sized>(
    h: &Hit<S>, ray: &Ray, px: [u32; 2], rays: u32, across: bool, list: &[materials::Material], l: &Lights, ls: &[Light], query: &Q, pics: materials::Seen,
) -> Rgb {
    if h.material == 0 {
        return Rgb(l.sky);
    }
    let n = h.part::<Orientation>();
    let c = pics.surface(h, list);
    sun::shade(c, n, h.t, ray, l, ls, |o, li, d| seen(query, o, li, d, px, rays, across))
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
fn $self.open(px: vec2<u32>, origin: vec3<f32>, n: vec3<f32>) -> f32 { return 1.0; }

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

/// The node: the parts its hits hold, its rays per hit and light and the most surfaces met along
/// one ray.
pub struct Node {
    rays: u32,
    layers: u32,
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
) -> Rgb {
    let (across, behind) = (f.holds::<Extended>(), f.holds::<Transparent>().then_some(query));
    let c = sunlit_shading::through(h, &cam.ray(px, extent), behind, seen.textures(), sunlit_shading::OFFSET, node.layers, |h, ray| {
        shade(h, ray, px, node.rays, across, list, l, ls, query, seen)
    });
    Rgb(c.0)
}
materials::seen_holdings!([ray_query::holdings] colour<C: Camera, Q: RayQuery<I>>(node: &Node, px: [u32; 2], extent: [u32; 2],
    h: &Hit<O>, list: &materials::Value, l: &Lights, ls: &lights::Value, cam: &C, query: &Q) -> Rgb;
    []; [extent: Extended, transparency: Transparent]);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let (rays, layers, across) = (self.rays, self.layers, self.features.holds::<Extended>());
        sunlit_shading::run(io, self.features, |px, h, ray, i: &Inputs| {
            sunlit_shading::through(h, ray, i.behind, i.seen.textures(), sunlit_shading::OFFSET, layers, |h, ray| {
                shade(h, ray, px, rays, across, i.list, &i.sky, i.lights, i.query, i.seen)
            })
        });
    }
}

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: sunlit_shading::ports_through(sky::lit::port("sky"), lights::across("lights")),
        outputs: vec![field::port::<Rgb>("colour")],
        knobs: crate::edges::the_world::lighting::sky::knobs::SOFT_SHADOWS.iter().cloned().chain([sunlit_shading::layers_knob()]).collect(),
        functions: vec![sunlit_shading::function(vec!["scalar", "wgsl"])],
        code: vec![
            ("wgsl", WGSL),
            ("scalar", materials::seen_code!([ray_query::holdings_code] ("colour", "hits", "query"); []; [extent, transparency])),
        ],
        meta: &[("is", "technique"), ("light", "shadowed")],
        // Rounding: exact on the CPU; on a GPU the hit point rounds otherwise (the camera's ray
        // and the query's t by another formula), which a point light's inverse-square term
        // amplifies: 105 steps seen (light_mix, NVIDIA), 172 on llvmpipe, a direction light's
        // term exact. With transparency its front-to-back sums in f32 differ from the
        // reference's back-to-front ones in f64, by a step on a world of panes (glass_shell), by
        // 2 through the surfaces a cell walk meets behind one another at 8 layers, 3 at 64.
        loss: mr_core::Loss::Rounding(&[("cpu", 3), ("gpu", 172)]),
        ..Component::new(
            "The material's colour times the side's light, plus per light times its strength, n . toward and the share of shadow rays towards places across its extent meeting nothing; sky on a miss.",
            mr_core::node_maker(|k| {
                Box::new(Node {
                    rays: (k.get("rays") as u32).clamp(1, MOST),
                    layers: sunlit_shading::layers(k),
                    features: mr_core::made_with::<holds::Features>(k),
                })
            }),
        )
    })
}

#[cfg(test)]
mod tests;
