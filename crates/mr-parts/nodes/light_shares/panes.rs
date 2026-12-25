//! Rays towards a light going on through surfaces letting light through: what such a ray needs
//! ([`Panes`]), the share of light going along it, and the share of a light seen by several across
//! it ([`seen`], [`across`]), for every technique casting rays towards the lights; and the same in
//! WGSL, where every surface stops a ray ([`seen_wgsl!`]).
use crate::edges::{
    camera, light_share,
    ray_query::{self, Exit, Full, Hit, RayQuery, Set},
    the_world::{
        lighting::{lights::{self, Light}, sky::sun},
        materials::{pictures::Textures, transmission::{self, Transmission}},
    },
};
use mr_core::Ray;

/// The knob `layers` of a component seeing through surfaces ([`Panes`]): the most surfaces met
/// along one ray, the light let through the last of them lost; its technique and its reference
/// state it alike.
pub(crate) fn layers_knob() -> mr_core::KnobDecl {
    mr_core::KnobDecl {
        name: "layers",
        default: 8.0,
        doc: "the most surfaces met along one ray, 1 or more (whole); the light let through the last of them is lost",
        range: Some((1.0, 64.0)),
        step: 1.0,
        spacing: mr_core::Spacing::Logarithmic,
        ..Default::default()
    }
}

/// The knob `layers` of `k` ([`layers_knob`]), at least 1.
pub fn layers(k: &mr_core::Knobs) -> u32 {
    (k.get("layers") as u32).max(1)
}

/// How far a ray goes on behind the place it leaves a surface, in units of its direction.
pub(crate) const OFFSET: f32 = 1.0 / 1024.0;

/// What a ray needs to go on through the surfaces letting light through, held only with
/// transparency: the query asked again behind each, the light the materials let through, the
/// textures refining it, and the most surfaces met along one ray ([`layers_knob`]).
pub struct Panes<'a, Q: ?Sized> {
    query: &'a Q,
    list: &'a [Transmission],
    pics: Option<&'a Textures>,
    pub(crate) layers: u32,
}

impl<'a, Q: ?Sized> Panes<'a, Q> {
    /// Of the query, the input `transmission` (given only with transparency; `None` without) and
    /// the textures of a node, where it takes them.
    #[inline]
    pub fn of(query: &'a Q, list: Option<&'a transmission::Value>, pics: Option<&'a Textures>, layers: u32) -> Option<Self> {
        list.map(|list| Panes { query, list, pics, layers })
    }

    /// The share of light, per colour, hit `h` lets through ([`transmission::share`] at its side
    /// and place); none on a miss.
    #[inline]
    pub(crate) fn share(&self, h: &Hit<Full>) -> [f32; 3] {
        transmission::share(self.list, self.pics, h.material, || (ray_query::side(h.part::<ray_query::Orientation>()), h.part::<ray_query::Place>()))
    }

    /// The hit of the query along `ray` up to `reach`, holding every part: those it gives, and
    /// the place its caster gives ([`Hit::placed`]); a miss where it meets nothing, or `reach`
    /// is below 0.
    #[inline]
    pub(crate) fn met<I: Set>(&self, ray: &Ray, reach: f32) -> Hit<Full>
    where
        Q: RayQuery<I>,
    {
        let met = if reach < 0.0 { None } else { self.query.cast(ray, reach) };
        met.map_or(Hit::MISS, |b| b.to::<Full>().placed(&camera::Cast::point(*ray)))
    }

    /// The share of light going along `ray` from its origin up to `reach`, in `N` numbers
    /// ([`light_share::numbers`]): 1 where it meets nothing, else the product of the shares the surfaces
    /// met let through, 0 once one lets nothing through or `layers` surfaces were met. Each step
    /// an f32 one.
    #[inline]
    fn passing<I: Set, const N: usize>(&self, ray: &Ray, reach: f32) -> [f32; N]
    where
        Q: RayQuery<I>,
    {
        let (mut ray, mut gone, mut left) = (*ray, 0.0, [1.0f32; N]);
        for _ in 0..self.layers {
            let h = self.met(&ray, reach - gone);
            if h.material == 0 {
                return left;
            }
            let s: [f32; N] = light_share::numbers(self.share(&h));
            (0..N).for_each(|k| left[k] *= s[k]);
            if left == [0.0; N] {
                break;
            }
            let t = leaving(&h);
            (ray, gone) = (from(&ray, t), gone + t);
        }
        [0.0; N]
    }
}

/// Where a ray goes on behind the surface `h` it met: where it leaves it plus [`OFFSET`], in
/// units of its direction.
#[inline]
pub(crate) fn leaving(h: &Hit<Full>) -> f32 {
    h.part::<Exit>() + OFFSET
}

/// `ray` from `t` along it on.
#[inline]
pub(crate) fn from(ray: &Ray, t: f32) -> Ray {
    Ray { origin: [0, 1, 2].map(|k| ray.origin[k] + ray.dir[k] * t), dir: ray.dir }
}

/// The share of `light` seen from `origin`, in `N` numbers ([`light_share::numbers`]): the mean over
/// `rays` rays, ray `i` along `dir(i)` up to the light ([`lights::reach`]), of what goes along
/// each: without `panes` (transparency off) all or nothing, every surface stopping it; with them
/// the light the surfaces met let through (the product of their shares, summed exactly over the
/// rays). The one statement of it for a technique casting rays towards the lights.
#[inline]
pub fn seen<I: Set, Q: RayQuery<I> + ?Sized, J: Set, B: RayQuery<J> + ?Sized, const N: usize>(
    query: &Q, panes: Option<&Panes<B>>, origin: [f32; 3], light: &Light, rays: u32, dir: impl Fn(u32) -> [f32; 3],
) -> [f32; N] {
    let reach = lights::reach(light, origin);
    let ray = |i| Ray { origin, dir: dir(i) };
    let Some(panes) = panes else {
        let free = (0..rays).filter(|&i| query.cast(&ray(i), reach).is_none()).count();
        return [free as f32 / rays as f32; N];
    };
    let mut sums = [crate::mean::Exact::default(); N];
    for i in 0..rays {
        let share: [f32; N] = panes.passing(&ray(i), reach);
        (0..N).for_each(|k| sums[k].add(share[k], 1));
    }
    sums.map(|s| s.mean())
}

/// The share of `light` seen from `origin`, `d` the direction towards it, at pixel `px` ([`seen`]):
/// by `rays` rays across its extent where `across` (made with the feature `extent`), ray i along
/// d + x u + y v, (u, v) its `lights::extent` and (x, y) the pixel's place i on its shape
/// (`lights::Shape::place` over 2048), each step an f32 one; else, or of no extent, by one ray
/// along `d`. By a query of hits holding `I`, through `panes` where given.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn across<I: Set, Q: RayQuery<I> + ?Sized, J: Set, B: RayQuery<J> + ?Sized, const N: usize>(
    query: &Q, panes: Option<&Panes<B>>, origin: [f32; 3], light: &Light, d: [f32; 3], px: [u32; 2], rays: u32, across: bool,
) -> [f32; N] {
    let one = || seen(query, panes, origin, light, 1, |_| d);
    if !across {
        return one();
    }
    let (u, v) = lights::extent(light, origin);
    if u.iter().chain(&v).all(|&c| c == 0.0) {
        return one();
    }
    seen(query, panes, origin, light, rays, |i| {
        let [a, b] = lights::shape(light).place(px, i);
        let (x, y) = (a as f32 * (1.0 / sun::HALF as f32), b as f32 * (1.0 / sun::HALF as f32));
        [0, 1, 2].map(|k| d[k] + (x * u[k] + y * v[k]))
    })
}

/// [`across`] in WGSL, every surface stopping a ray, so one number:
/// `fn $self.seen(px: vec2<u32>, origin: vec3<f32>, l: Light, d: vec3<f32>) -> f32`, for a node
/// with the knob `rays`, the feature `extent` and an input `query`, holding `hash_wgsl!`,
/// `place_wgsl!` and `quotient_wgsl!`.
macro_rules! seen_wgsl {
    () => {
        "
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
    };
}
pub(crate) use seen_wgsl;
