//! The reference of shading by the world's lights blocked by the world, as plainly as it is
//! stated, each feature written once and each may be left out. One surface is shaded as
//! `sky::sun::shade` states it ([`surface`]), a light seen from the hit point being the share
//! of rays towards it meeting nothing before it (`lights::reach`, [`sampled`]). With the
//! feature `extent` (its lights read `lights::across`) that is `rays` rays across the light,
//! checking rounding only: ray i towards d + x u + y v, d the light's direction and (u, v) its
//! `lights::extent`, (x, y) the pixel's place i on the light's shape (`lights::Shape::place`
//! over 2048), the direction computed in f64, rounded to f32 only as the ray is cast; the share
//! k / rays in f64, rounded to f32. A light of no extent, or without the feature: one ray along
//! d, the hard shadow. It takes the technique's own places, so its score shows f32 rounding
//! alone, nothing of the sampling error: that the places sample the shape rightly is shown
//! against [`seen_fraction`], the seen fraction of the shape itself (its unit tests). With the
//! feature `transparency` ([`through`]) the surfaces met along the camera's ray through those
//! letting light through are listed and composited back to front in f64, each shaded as one
//! surface; without it, the first surface alone. With the feature `textures` (pictures fed on
//! the port `pictures`): the material's colour is the texel at the place on the side hit where
//! its material has a picture there.
mod known;
mod known_through;


use crate::edges::{
    camera::Camera,
    field::self,
    the_world::lighting::sky::{self, sun, Lights},
    the_world::materials,
    ray_query::{self, Full, Hit, Orientation, RayQuery, Set},
    the_world::lighting::lights::{self, Extended, Light},
    the_world::materials::pictures::Textures,
};
use mr_core::{Members, Component, DynNode, Io, Ray};
use crate::image::Rgb;
use crate::nodes::sunlit_shading::{self, Inputs, Transparent};

/// The most rays per hit.
const MOST: u32 = 16;
/// Direction `(x, y)` (on the unit disc or square) across `light` seen from `origin`, in f64:
/// d + x u + y v, d its direction and (u, v) its extent (`lights::toward`, `lights::extent`).
fn towards(light: &Light, origin: [f32; 3], x: f64, y: f64) -> [f32; 3] {
    let d = lights::toward(light, origin).map(f64::from);
    let (u, v) = lights::extent(light, origin);
    [0, 1, 2].map(|k| (d[k] + (x * f64::from(u[k]) + y * f64::from(v[k]))) as f32)
}

/// Whether `light` has no extent seen from `origin` (one ray along its direction shows it).
fn narrow(light: &Light, origin: [f32; 3]) -> bool {
    let (u, v) = lights::extent(light, origin);
    u.iter().chain(&v).all(|&c| c == 0.0)
}

/// The fraction of `light`'s shape (directions d + x u + y v of [`towards`], (x, y) on its
/// `lights::shape`) seen from `origin`, its rays meeting nothing of `query` up to its
/// `lights::reach`, independent of any technique's places: one ray in f64 at the middle of each
/// of the shape's equal-area cells (`lights::Shape::cells`), so the answer is off the true
/// fraction only by the cells the shadow's outline crosses, within `lights::Shape::bound` per
/// straight edge of the outline crossing the shape (the disc 130 / 4096, the square 127 / 4096).
/// No extent: one ray along d.
#[cfg(test)]
pub(crate) fn seen_fraction<I: Set, Q: RayQuery<I> + ?Sized>(query: &Q, origin: [f32; 3], light: &Light) -> f64 {
    if narrow(light, origin) {
        return f64::from(sunlit_shading::shadow(query, origin, light, lights::toward(light, origin)));
    }
    let reach = lights::reach(light, origin);
    let cells = lights::shape(light).cells();
    let free = cells.iter().filter(|&&[x, y]| query.cast(&Ray { origin, dir: towards(light, origin, x, y) }, reach).is_none()).count();
    free as f64 / cells.len() as f64
}

/// The share of `rays` rays from `origin` towards `light`'s shape meeting nothing
/// of `query`, ray i at `place(i)` (on the shape in units of 1 / `sky::sun::HALF`), its
/// direction in f64 ([`towards`]), the share in f64; no extent, or not `across`: one ray along d.
fn sampled<I: Set, Q: RayQuery<I> + ?Sized>(query: &Q, origin: [f32; 3], light: &Light, rays: u32, across: bool, place: impl Fn(u32) -> [i32; 2]) -> f64 {
    let one = !across || narrow(light, origin);
    let rays = if one { 1 } else { rays };
    let reach = lights::reach(light, origin);
    let free = (0..rays)
        .filter(|&i| {
            let dir = if one {
                lights::toward(light, origin)
            } else {
                let [a, b] = place(i);
                towards(light, origin, f64::from(a) / f64::from(sun::HALF), f64::from(b) / f64::from(sun::HALF))
            };
            query.cast(&Ray { origin, dir }, reach).is_none()
        })
        .count();
    free as f64 / f64::from(rays)
}

/// The colour of one surface, hit `h` met along `ray` at pixel `px`, by a query of hits holding
/// `I` (none of its parts read): a miss shows the sky; else the surface's colour (as `seen`
/// reads it) under the sky's light and each light, seen as [`sampled`] says (across its extent
/// where `across`).
#[allow(clippy::too_many_arguments)]
fn surface<S: Members, I: Set, Q: RayQuery<I> + ?Sized>(
    h: &Hit<S>, ray: &Ray, px: [u32; 2], rays: u32, across: bool, list: &[materials::Material], l: &Lights, ls: &[Light], query: &Q, seen: materials::Seen,
) -> Rgb {
    if h.material == 0 {
        return Rgb(l.sky);
    }
    let n = h.part::<Orientation>();
    let c = seen.surface(h, list);
    sun::shade(c, n, h.t, ray, l, ls, |origin, li, _| sampled(query, origin, li, rays, across, |i| lights::shape(li).place(px, i)) as f32)
}

/// The colour of the pixel whose camera ray is `ray` and first hit `h`, each surface shaded by
/// `shade`: without `behind` (transparency off), the first surface alone; with it, the surfaces
/// met along the ray listed first (the query `behind` asked again from where the ray leaves
/// each surface letting light through plus 1/1024, until a surface lets nothing through, the
/// sky, or `layers` surfaces were met), then from the last the colour so far is the surface's
/// colour times the share it does not let through plus the colour behind it times the share it
/// lets through (`sunlit_shading::share`, the texture `transmission` of the world's map used as
/// data, only with textures), each step an f64 one; the light let through the last met is lost.
fn through<S: Members, J: Set, B: RayQuery<J> + ?Sized>(
    h: &Hit<S>, ray: &Ray, behind: Option<&B>, pics: Option<&Textures>, layers: u32, shade: impl Fn(&Hit<Full>, &Ray) -> Rgb,
) -> Rgb {
    let Some(behind) = behind else { return shade(&h.kept_in(Full::NONE), ray) };
    let mut met = vec![(h.kept_in(Full::NONE), *ray)];
    while met.len() < layers as usize {
        let (h, ray) = met[met.len() - 1];
        if h.material == 0 || sunlit_shading::share(&h, pics) == [0.0; 3] {
            break;
        }
        let past = sunlit_shading::past(&h, &ray, sunlit_shading::OFFSET);
        met.push((sunlit_shading::behind_hit(behind, &past), past));
    }
    let mut out = [0.0f64; 3];
    for (h, ray) in met.iter().rev() {
        let c = shade(h, ray);
        let s = sunlit_shading::share(h, pics);
        (0..3).for_each(|j| out[j] = c[j] as f64 * (1.0 - s[j] as f64) + out[j] * s[j] as f64);
    }
    Rgb(out.map(|x| x as f32))
}

/// The node: its rays per hit and light, the most surfaces met along one ray (`layers`) and the
/// features it is made with.
pub struct Node {
    rays: u32,
    layers: u32,
    features: mr_core::Chosen<holds::Features>,
}

impl Node {
    /// The colour of the pixel `px` whose camera ray is `ray` and first hit `h`: [`through`] the
    /// surfaces met (asking `behind` again behind them, with transparency), each one a
    /// [`surface`] (each light across its extent where `across`).
    #[allow(clippy::too_many_arguments)]
    fn shade<S: Members, I: Set, Q: RayQuery<I> + ?Sized, J: Set, B: RayQuery<J> + ?Sized>(
        &self, across: bool, behind: Option<&B>, h: &Hit<S>, ray: &Ray, px: [u32; 2], list: &[materials::Material], l: &Lights, ls: &[Light], query: &Q,
        seen: materials::Seen,
    ) -> Rgb {
        through(h, ray, behind, seen.textures(), self.layers, |h, ray| surface(h, ray, px, self.rays, across, list, l, ls, query, seen))
    }
}

/// `colour` per pixel, for scalar code built together (one function per holding of its hits
/// and of the query it calls, so the build names the types: [`holds`]); generic over the camera
/// and the query, so either is compiled in where the build gives it as its provider's own value.
/// With transparency the query is asked again behind a surface, its hits then holding where
/// the ray leaves it.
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
    let behind = f.holds::<Transparent>().then_some(query);
    Rgb(node.shade(f.holds::<Extended>(), behind, h, &cam.ray(px, extent), px, list, l, ls, query, seen).0)
}
materials::seen_holdings!([ray_query::holdings] colour<C: Camera, Q: RayQuery<I>>(node: &Node, px: [u32; 2], extent: [u32; 2],
    h: &Hit<O>, list: &materials::Value, l: &Lights, ls: &lights::Value, cam: &C, query: &Q) -> Rgb;
    []; [extent: Extended, transparency: Transparent]);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let (node, across) = (&*self, self.features.holds::<Extended>());
        sunlit_shading::run(io, self.features, |px, h, ray, i: &Inputs| node.shade(across, i.behind, h, ray, px, i.list, &i.sky, i.lights, i.query, i.seen));
    }
}

/// Its known answers: those of one surface ([`known`]) and those through surfaces
/// ([`known_through`]).
fn answers() -> Vec<mr_core::known::Known> {
    known::answers().into_iter().chain(known_through::answers()).collect()
}

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: sunlit_shading::ports_through(sky::lit::port("sky"), lights::across("lights")),
        outputs: vec![field::port::<Rgb>("colour")],
        knobs: crate::edges::the_world::lighting::sky::knobs::SOFT_SHADOWS.iter().cloned().chain([sunlit_shading::layers_knob()]).collect(),
        functions: vec![sunlit_shading::function(vec!["scalar"])],
        code: vec![("scalar", materials::seen_code!([ray_query::holdings_code] ("colour", "hits", "query"); []; [extent, transparency]))],
        meta: &[("is", "reference"), ("light", "shadowed")],
        known: mr_core::known_maker(answers),
        ..Component::new(
            "Reference: rounding only (the technique's own places); per surface the material's colour times the side's light, plus per light times its strength, n . toward and the share of shadow rays towards places across its extent (with extent) meeting nothing; sky on a miss; with transparency the surfaces met composited back to front in f64.",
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
