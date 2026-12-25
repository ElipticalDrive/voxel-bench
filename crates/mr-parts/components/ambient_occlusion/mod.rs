//! Shading with sunlight, one shadow ray and, with the feature `occlusion`, a few occlusion rays
//! per hit: a miss shows the sky; a hit's colour is the material's colour times the light
//! on the face's side times the share of the occlusion rays meeting nothing, plus the
//! material's colour times the sun's strength times n . toward where that is above 0 and a ray
//! from the hit point towards the sun meets nothing up to t = 1000. Occlusion rays: the first
//! `occlusion_rays` of the eight cube diagonals, each turned to the face's side, reaching t = 2 (in units
//! of the diagonal); a hit with no orientation is
//! unoccluded, as every hit is without the feature, no occlusion ray cast. The hit point: the camera's ray
//! at the hit's `t`, plus the orientation times 1/1024. Scalar by its node object (its query
//! read as one of plain hits) and built together by its element function (per holding of its
//! hits and of its query); WGSL calling the query as primary rays do.

use crate::edges::{
    camera::Camera,
    field::self,
    the_world::lighting::sky::{self, sun, Lights},
    the_world::materials,
    ray_query::{self, Hit, Orientation, RayQuery, Set},
    the_world::lighting::lights::{self, Light},
};
use mr_core::{Members, Component, DynNode, Io, Ray};
use crate::featured::OCCLUSION;
use crate::image::Rgb;
use crate::nodes::sunlit_shading::{self, Inputs, Occluded};

/// How far an occlusion ray goes, in units of its direction (a cube's diagonal, length sqrt 3).
const REACH: f32 = 2.0;

/// Diagonal `i` (0 to 7): per axis x, y, z, -1 where bit 0, 1, 2 of `i` is set, else 1.
fn diagonal(i: u32) -> [f32; 3] {
    [0, 1, 2].map(|a| if i >> a & 1 == 1 { -1.0 } else { 1.0 })
}

/// The colour of hit `h`, met along `ray`, by `rays` occlusion rays (where `occluded`) of a query of hits holding
/// `I` (none of its parts read).
#[allow(clippy::too_many_arguments)]
fn shade<S: Members, I: Set, Q: RayQuery<I> + ?Sized>(
    h: &Hit<S>, ray: &Ray, list: &[materials::Material], l: &Lights, ls: &[Light], faintest: f32, query: &Q, occluded: bool, rays: u32, seen: materials::Seen,
) -> Rgb {
    if h.material == 0 {
        return Rgb(l.sky);
    }
    let n = h.part::<Orientation>();
    let origin = sun::point(sun::at(ray, h.t), n);
    let mut share = 1.0;
    if occluded && n != [0.0; 3] {
        let free = (0..rays)
            .filter(|&i| {
                let e = diagonal(i);
                let dir = if n[0] * e[0] + n[1] * e[1] + n[2] * e[2] < 0.0 { e.map(|x| -x) } else { e };
                query.cast(&Ray { origin, dir }, REACH).is_none()
            })
            .count();
        share = free as f32 / rays as f32;
    }
    let c = seen.surface(h, list);
    sun::lit(c, n, l, share, ls, origin, faintest, |_, li, d| [sunlit_shading::shadow(query, origin, li, d); 3])
}

/// The same per pixel, in WGSL: the side's light times the share of free occlusion rays, the
/// sun seen by one ray.
const WGSL: &str = concat!(
    field::map::quotient_wgsl!(),
    materials::seen_wgsl!("hits"),
    sky::sun::shade_wgsl!("hits", "materials", "sky", "lights", "camera"),
    sky::sun::shadow_wgsl!("query"),
    "
fn $self.open(px: vec2<u32>, h: $type.hits, origin: vec3<f32>, n: vec3<f32>) -> f32 {
$with occlusion
    if (all(n == vec3<f32>(0.0))) { return 1.0; }
    let rays = clamp(u32($knob.occlusion_rays), 1u, 8u);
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
$else
    return 1.0;
$end
}

fn $self.seen(px: vec2<u32>, origin: vec3<f32>, which: u32, l: Light, d: vec3<f32>) -> f32 { return $self.shadow(origin, l, d); }
"
);

/// The node: its occlusion rays, how strong a light counts (`lights::faintest`) and the features
/// it is made with.
pub struct Node {
    rays: u32,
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
) -> Rgb {
    Rgb(shade(h, &cam.ray(px, extent), list, l, ls, node.faintest, query, f.holds::<Occluded>(), node.rays, seen).0)
}
materials::seen_holdings!([ray_query::holdings] colour<C: Camera, Q: RayQuery<I>>(node: &Node, px: [u32; 2], extent: [u32; 2],
    h: &Hit<O>, list: &materials::Value, l: &Lights, ls: &lights::Value, cam: &C, query: &Q) -> Rgb;
    []; [occlusion: Occluded]);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let (rays, occluded) = (self.rays, self.features.holds::<Occluded>());
        sunlit_shading::run(io, self.features, |_, h, ray, i: &Inputs| shade(h, ray, i.list, &i.sky, i.lights, self.faintest, i.query, occluded, rays, i.seen));
    }
}

pub type Is<'s> = crate::nodes::sunlit_shading::SunlitShading<'s>;

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: sunlit_shading::ports(sunlit_shading::hits(), sunlit_shading::effect(sky::lit::port("sky"), OCCLUSION)),
        outputs: vec![field::port::<Rgb>("colour")],
        knobs: crate::edges::the_world::lighting::sky::knobs::OCCLUSION_RAYS.to_vec(),
        functions: vec![sunlit_shading::function(vec!["scalar", "wgsl"])],
        code: vec![
            ("wgsl", WGSL),
            ("scalar", materials::seen_code!([ray_query::holdings_code] ("colour", "hits", "query"); []; [occlusion])),
        ],
        meta: &[("is", "technique")],
        // Rounding: exact on the CPU; on a GPU the hit point rounds otherwise (the camera's ray
        // and the query's t by another formula), which a point light's inverse-square term
        // amplifies: 105 steps seen (light_mix, NVIDIA), 172 on llvmpipe, a direction light's
        // term exact.
        loss: mr_core::Loss::Rounding(&[("cpu", 0), ("gpu", 172)]),
        ..Component::new(
            "The material's colour times the side's light times (with occlusion) the share of free occlusion rays, plus times the sun's strength and n . toward where a ray from the hit point to the sun meets nothing; sky on a miss.",
            mr_core::node_maker(|k| {
                let rays = (k.get("occlusion_rays") as u32).clamp(1, 8);
                Box::new(Node { rays, faintest: lights::faintest(k), features: mr_core::made_with::<holds::Features>(k) })
            }),
        )
    })
}
