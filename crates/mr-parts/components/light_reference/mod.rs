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
//! feature `transparency` the surfaces a ray meets through those letting light through are listed
//! ([`met`]): those along the camera's ray composited back to front in f64, each shaded as one
//! surface ([`through`]); of a ray towards a light the product in f64 of the shares they let
//! through ([`passing`]); without it, the first surface alone, stopping every such ray.
//! A bounce or occlusion ray is stopped by every surface. With the feature `bounces` a surface's
//! colour gains its material's colour times what one bounce brings (`Node::brought`), its bounces drawn
//! anew each frame. With the feature `occlusion` the sky's light on a surface is dimmed by the
//! share of it the surfaces near hide ([`open`]); as that approximates the light bounced, with
//! both only the bounces are done. With the feature `textures` (pictures fed on
//! the port `pictures`): the material's colour is the texel at the place on the side hit where
//! its material has a picture there, what a bounce meets too.
mod known;
mod known_bounce;
#[cfg(test)]
mod known_occlusion;
mod known_through;


use crate::edges::{
    camera::Camera,
    field::self,
    the_world::lighting::sky::{self, sun, Lights},
    the_world::materials::{self, transmission},
    ray_query::{self, Full, Hit, Orientation, RayQuery, Set},
    the_world::lighting::lights::{self, Extended, Light},
};
use mr_core::{Members, Component, DynNode, Io, Ray};
use crate::featured::{BOUNCES, OCCLUSION};
use crate::image::Rgb;
use crate::nodes::sunlit_shading::{self, Bounced, Inputs, Occluded, Panes, Transparent};
use crate::random::hash;
use crate::spot::Spot;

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

/// The surfaces met along a ray from `h`, met along `ray`, each with the ray it was met by: the
/// query of `panes` asked again from where the ray leaves each surface letting light through plus
/// 1/1024, up to `reach` of how far the ray has gone from `ray`'s origin, until a surface lets
/// nothing through, nothing is met (a miss, listed last), or `layers` were met.
fn met<J: Set, B: RayQuery<J> + ?Sized>(panes: &Panes<B>, h: Hit<Full>, ray: &Ray, reach: impl Fn(f32) -> f32) -> Vec<(Hit<Full>, Ray)> {
    let (mut met, mut gone) = (vec![(h, *ray)], 0.0);
    while met.len() < panes.layers as usize {
        let (h, ray) = met[met.len() - 1];
        if h.material == 0 || panes.share(&h) == [0.0; 3] {
            break;
        }
        let t = sunlit_shading::leaving(&h);
        gone += t;
        let on = sunlit_shading::from(&ray, t);
        met.push((panes.met(&on, reach(gone)), on));
    }
    met
}

/// The share of light, per colour, going along `ray` up to `reach`: of the surfaces [`met`] the
/// product in f64 of the shares they let through, 0 where the list ends in one.
fn passing<J: Set, B: RayQuery<J> + ?Sized>(panes: &Panes<B>, ray: &Ray, reach: f32) -> [f64; 3] {
    let met = met(panes, panes.met(ray, reach), ray, |gone| reach - gone);
    let (last, before) = met.split_last().expect("the first");
    if last.0.material != 0 {
        return [0.0; 3];
    }
    before.iter().fold([1.0; 3], |out, (h, _)| {
        let s = panes.share(h);
        [0, 1, 2].map(|k| out[k] * f64::from(s[k]))
    })
}

/// The share, per colour, of `light` seen from `origin`: the mean over `rays` rays towards its
/// shape of what goes along each, all where it meets nothing of `query` and else nothing, or
/// with `panes` what goes [`passing`] through them; ray i at `place(i)` (on the shape in units of
/// 1 / `sky::sun::HALF`), its
/// direction in f64 ([`towards`]), the share in f64; no extent, or not `across`: one ray along d.
#[allow(clippy::too_many_arguments)]
fn sampled<I: Set, Q: RayQuery<I> + ?Sized, J: Set, B: RayQuery<J> + ?Sized>(
    query: &Q, panes: Option<&Panes<B>>, origin: [f32; 3], light: &Light, rays: u32, across: bool, place: impl Fn(u32) -> [i32; 2],
) -> [f64; 3] {
    let one = !across || narrow(light, origin);
    let rays = if one { 1 } else { rays };
    let reach = lights::reach(light, origin);
    let mut sum = [0.0; 3];
    for i in 0..rays {
        let dir = if one {
            lights::toward(light, origin)
        } else {
            let [a, b] = place(i);
            towards(light, origin, f64::from(a) / f64::from(sun::HALF), f64::from(b) / f64::from(sun::HALF))
        };
        let ray = Ray { origin, dir };
        let share = match panes {
            Some(panes) => passing(panes, &ray, reach),
            None if query.cast(&ray, reach).is_none() => [1.0; 3],
            None => [0.0; 3],
        };
        (0..3).for_each(|k| sum[k] += share[k]);
    }
    sum.map(|s| s / f64::from(rays))
}

/// What every surface of a pixel is shaded from: the pixel, the world's materials and lights, the
/// query between a point and each light, the textures (`seen`) and, with transparency, what its
/// rays go on through.
struct Around<'a, Q: ?Sized, B: ?Sized> {
    px: [u32; 2],
    list: &'a [materials::Material],
    l: &'a Lights,
    ls: &'a [Light],
    query: &'a Q,
    seen: materials::Seen<'a>,
    panes: Option<Panes<'a, B>>,
}

/// The direction drawn for pixel `px` in frame `frame`: s = hash(seed ^ hash(x ^ hash(y ^
/// hash(frame)))), then per component s = hash(s) and the component (s >> 8) / 2^23 - 1.
fn drawn(seed: u32, px: [u32; 2], frame: u32) -> [f32; 3] {
    let mut s = hash(seed ^ hash(px[0] ^ hash(px[1] ^ hash(frame))));
    let mut d = [0.0; 3];
    for c in &mut d {
        s = hash(s);
        *c = (s >> 8) as f32 / 8_388_608.0 - 1.0;
    }
    d
}

/// The orientation of a hit at `p` in `cell`: along the axis where `p` lies nearest a bound of
/// the cell (the first of equally near ones), pointing out of it (a bound at distance as near
/// below as above: the lower).
fn oriented(p: [f32; 3], cell: [i32; 3]) -> [f32; 3] {
    let mut best: Option<(f32, usize, f32)> = None;
    for a in 0..3 {
        let below = (p[a] - cell[a] as f32).abs();
        let above = (cell[a] as f32 + 1.0 - p[a]).abs();
        let (far, sign) = if above < below { (above, 1.0) } else { (below, -1.0) };
        if best.is_none_or(|b| far < b.0) {
            best = Some((far, a, sign));
        }
    }
    let (_, a, sign) = best.expect("three axes");
    let mut n = [0.0; 3];
    n[a] = sign;
    n
}

/// How far an occlusion ray goes, in units of its direction (a cube's diagonal, length sqrt 3).
const NEAR: f32 = 2.0;

/// The share of the sky's light on a surface oriented `n` reaching the point `p` off it: of the
/// first `rays` of the eight cube diagonals (diagonal i: per axis x, y, z, -1 where bit 0, 1, 2
/// of i is set, else 1), each negated where it points behind the surface (n . d < 0), the share
/// whose ray from `p` meets nothing up to [`NEAR`]; 1 for a surface with no orientation.
fn open<I: Set, Q: RayQuery<I> + ?Sized>(query: &Q, n: [f32; 3], p: [f32; 3], rays: u32) -> f32 {
    if n == [0.0; 3] {
        return 1.0;
    }
    let free = (0..rays)
        .filter(|i| {
            let e = [0, 1, 2].map(|a| if i >> a & 1 == 1 { -1.0 } else { 1.0 });
            let dir = if n[0] * e[0] + n[1] * e[1] + n[2] * e[2] < 0.0 { e.map(|x: f32| -x) } else { e };
            query.cast(&Ray { origin: p, dir }, NEAR).is_none()
        })
        .count();
    free as f32 / rays as f32
}

/// How far a bounce ray goes, in units of its direction.
const BOUNCE: f32 = 8.0;

/// The colour of the pixel whose camera ray is `ray` and first hit `h`, each surface shaded by
/// `shade`: without `panes` (transparency off), the first surface alone; with it, of the surfaces
/// [`met`] along the ray, from the last the colour so far is the surface's colour times the share
/// it does not let through plus the colour behind it times the share it lets through
/// ([`Panes::share`]), each step an f64 one; the light let through the last met is lost.
fn through<S: Members, J: Set, B: RayQuery<J> + ?Sized>(
    h: &Hit<S>, ray: &Ray, panes: Option<&Panes<B>>, shade: impl Fn(&Hit<Full>, &Ray) -> Rgb,
) -> Rgb {
    let h = h.kept_in(Full::NONE);
    let Some(panes) = panes else { return shade(&h, ray) };
    let mut out = [0.0f64; 3];
    for (h, ray) in met(panes, h, ray, |_| sunlit_shading::BEHIND).iter().rev() {
        let c = shade(h, ray);
        let s = panes.share(h);
        (0..3).for_each(|j| out[j] = c[j] as f64 * (1.0 - s[j] as f64) + out[j] * s[j] as f64);
    }
    Rgb(out.map(|x| x as f32))
}

/// The node: its rays per hit and light, its occlusion rays per hit, the most surfaces met along one ray (`layers`), the
/// seed of its bounces, the frame's number (how many frames `advance` began), how strong a
/// light counts (`lights::faintest`) and the features it is made with.
pub struct Node {
    rays: u32,
    occlusion_rays: u32,
    layers: u32,
    seed: u32,
    frame: u32,
    faintest: f32,
    features: mr_core::Chosen<holds::Features>,
}

/// A new frame begins: its bounces drawn anew.
#[inline]
pub fn advance(node: &mut Node) {
    node.frame = node.frame.wrapping_add(1);
}

impl Node {
    /// The light of the sky (the share `open` of its side's) and of each light (seen as [`sampled`] says) on a surface of colour
    /// `c` oriented `n` at point `p` off it.
    fn lit<I: Set, Q: RayQuery<I> + ?Sized, J: Set, B: RayQuery<J> + ?Sized>(
        &self, f: &impl Members, c: [f32; 3], n: [f32; 3], p: [f32; 3], open: f32, a: &Around<Q, B>,
    ) -> Rgb {
        let across = f.holds::<Extended>();
        sun::lit(c, n, a.l, open, a.ls, p, self.faintest, |_, li, _| {
            sampled(a.query, a.panes.as_ref(), p, li, self.rays, across, |i| lights::shape(li).place(a.px, i)).map(|s| s as f32)
        })
    }

    /// What one bounce brings to the point `p` off a surface oriented `n`: from `p` along the
    /// direction [`drawn`] for the pixel and frame, negated where it points behind the surface
    /// (n . d < 0), up to [`BOUNCE`]: the sky where it meets nothing, else what it meets, [`lit`]
    /// there (`p` + d t, [`oriented`], its colour read at a point), bouncing no further.
    fn brought<I: Set, Q: RayQuery<I> + ?Sized, J: Set, B: RayQuery<J> + ?Sized>(
        &self, f: &impl Members, n: [f32; 3], p: [f32; 3], a: &Around<Q, B>,
    ) -> Rgb {
        let mut dir = drawn(self.seed, a.px, self.frame);
        if n[0] * dir[0] + n[1] * dir[1] + n[2] * dir[2] < 0.0 {
            dir = dir.map(|v| -v);
        }
        let ray = Ray { origin: p, dir };
        let Some(met) = a.query.cast(&ray, BOUNCE) else { return Rgb(a.l.sky) };
        let q = sun::at(&ray, met.t);
        let m = oriented(q, met.cell);
        let place = ray_query::place(&ray, met.t, met.cell, m);
        let spot = Spot { material: met.material, side: ray_query::side(m), place, ..Spot::default() };
        self.lit(f, a.seen.surface(spot, a.list), m, sun::point(q, m), 1.0, a)
    }

    /// The colour of one surface, hit `h` met along `ray`: a miss shows the sky; else the
    /// surface `lit`, plus with bounces its colour times what a bounce `brought`; with occlusion
    /// and no bounces the sky's light on it as far as [`open`].
    fn surface<S: Members, I: Set, Q: RayQuery<I> + ?Sized, J: Set, B: RayQuery<J> + ?Sized>(
        &self, f: &impl Members, h: &Hit<S>, ray: &Ray, a: &Around<Q, B>,
    ) -> Rgb {
        if h.material == 0 {
            return Rgb(a.l.sky);
        }
        let (n, c) = (h.part::<Orientation>(), a.seen.surface(h, a.list));
        let p = sun::point(sun::at(ray, h.t), n);
        if !f.holds::<Bounced>() {
            let share = if f.holds::<Occluded>() { open(a.query, n, p, self.occlusion_rays) } else { 1.0 };
            return self.lit(f, c, n, p, share, a);
        }
        let own = self.lit(f, c, n, p, 1.0, a);
        let brought = self.brought(f, n, p, a);
        Rgb([0, 1, 2].map(|k| own[k] + c[k] * brought[k]))
    }

    /// The colour of the pixel whose camera ray is `ray` and first hit `h`: [`through`] the
    /// surfaces met (going on through `a.panes`, with transparency), each one a
    /// `surface`, made with the features `f`.
    fn shade<S: Members, I: Set, Q: RayQuery<I> + ?Sized, J: Set, B: RayQuery<J> + ?Sized>(
        &self, f: &impl Members, h: &Hit<S>, ray: &Ray, a: &Around<Q, B>,
    ) -> Rgb {
        through(h, ray, a.panes.as_ref(), |h, ray| self.surface(f, h, ray, a))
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
    shares: Option<&transmission::Value>,
) -> Rgb {
    let panes = Panes::of(query, shares, &seen, node.layers);
    Rgb(node.shade(&f, h, &cam.ray(px, extent), &Around { px, list, l, ls, query, seen, panes }).0)
}
materials::seen_holdings!([ray_query::holdings] colour<C: Camera, Q: RayQuery<I>>(node: &Node, px: [u32; 2], extent: [u32; 2],
    h: &Hit<O>, list: &materials::Value, l: &Lights, ls: &lights::Value, cam: &C, query: &Q) -> Rgb;
    []; [extent: Extended, transparency: Transparent => ref shares: &transmission::Value, bounces: Bounced, occlusion: Occluded]);

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            return advance(self);
        }
        let node = &*self;
        sunlit_shading::run(io, node.features, |px, h, ray, i: &Inputs| {
            let a = Around { px, list: i.list, l: &i.sky, ls: i.lights, query: i.query, seen: i.seen, panes: i.panes(node.layers) };
            node.shade(&node.features, h, ray, &a)
        });
    }
}

/// Its known answers, made with every feature: those of one surface ([`known`]), those through
/// surfaces ([`known_through`]) and those of a bounce ([`known_bounce`]). Those of its other
/// sets of features: its unit tests.
fn answers() -> Vec<mr_core::known::Known> {
    known::answers(true).into_iter().chain(known_through::answers(true)).chain(known_bounce::answers()).collect()
}

pub type Is<'s> = crate::nodes::sunlit_shading::SunlitShading<'s>;

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: sunlit_shading::ports_through(sunlit_shading::effect(sunlit_shading::effect(sky::lit::port("sky"), BOUNCES), OCCLUSION), lights::across("lights")),
        outputs: vec![field::port::<Rgb>("colour")],
        knobs: sky::knobs::SOFT_SHADOWS.into_iter().chain([sunlit_shading::layers_knob()]).chain(sky::knobs::BOUNCES).chain(sky::knobs::OCCLUSION_RAYS).collect(),
        functions: sunlit_shading::drawing(sunlit_shading::function_through(vec!["scalar"])),
        code: vec![("scalar", materials::seen_code!([ray_query::holdings_code] ("colour", ["advance"], "hits", "query"); []; [extent, transparency, bounces, occlusion]))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(answers),
        ..Component::new(
            "Reference: rounding only (the technique's own places); per surface the material's colour times the side's light, plus per light times its strength, n . toward and the share of shadow rays towards places across its extent (with extent) meeting nothing, plus (with bounces) times what a bounce ray drawn per pixel and frame brings, else (with occlusion) the side's light times the share of free occlusion rays; sky on a miss; with transparency the surfaces met composited back to front in f64, and a shadow ray bringing the product of the shares the surfaces it meets let through.",
            mr_core::node_maker(|k| {
                Box::new(Node {
                    rays: (k.get("rays") as u32).clamp(1, MOST),
                    occlusion_rays: (k.get("occlusion_rays") as u32).clamp(1, 8),
                    layers: sunlit_shading::layers(k),
                    seed: k.get("seed") as u32,
                    frame: 0,
                    faintest: lights::faintest(k),
                    features: mr_core::made_with::<holds::Features>(k),
                })
            }),
        )
    })
}

#[cfg(test)]
mod tests;
