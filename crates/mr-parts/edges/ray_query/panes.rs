//! A ray going on through the surfaces it meets that let light through: what it needs ([`Panes`]:
//! the query asked again behind each, how much light one lets through, given by the reader), a
//! step behind a surface ([`leaving`], [`from`]), and as plainly as it is stated, for the
//! references, the surfaces met listed ([`met`]) and composited along the camera's ray
//! ([`through`]).
use super::{Exit, Full, Hit, Orientation, Place, RayQuery, Set, side};
use crate::{cone::Cast, image::Rgb};
use mr_core::{Members, Ray};

/// The knob `layers` of a component seeing through surfaces ([`Panes`]): the most surfaces met
/// along one ray, the light let through the last of them lost; its technique and its reference
/// state it alike.
pub(crate) fn layers_knob() -> mr_core::KnobDecl {
    mr_core::KnobDecl {
        name: "layers",
        default: Some(8.0),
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

/// How far a query behind a surface along the camera's ray reaches, in units of its direction.
pub(crate) const BEHIND: f32 = 1000.0;

/// The share of light, per colour, a hit lets through (none on a miss), as a reader finds it.
pub trait Passes: Fn(&Hit<Full>) -> [f32; 3] {}

impl<S: Fn(&Hit<Full>) -> [f32; 3]> Passes for S {}

/// What a ray needs to go on through the surfaces letting light through: the query asked again
/// behind each, how much light a hit lets through ([`Passes`]), and the most surfaces met along one
/// ray ([`layers_knob`]).
pub struct Panes<'a, Q: ?Sized, S = fn(&Hit<Full>) -> [f32; 3]> {
    query: &'a Q,
    share: S,
    pub(crate) layers: u32,
}

impl<'a, Q: ?Sized, S: Passes> Panes<'a, Q, S> {
    #[inline]
    pub fn new(query: &'a Q, layers: u32, share: S) -> Self {
        Panes { query, share, layers }
    }

    /// The share of light, per colour, hit `h` lets through; none on a miss.
    #[inline]
    pub(crate) fn share(&self, h: &Hit<Full>) -> [f32; 3] {
        (self.share)(h)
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
        met.map_or(Hit::MISS, |b| b.to::<Full>().placed(&Cast::point(*ray)))
    }
}

/// Where on a cell's surface `h` lies: the side it names and the place on it.
#[inline]
pub(crate) fn on(h: &Hit<Full>) -> (usize, [f32; 2]) {
    (side(h.part::<Orientation>()), h.part::<Place>())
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

/// The surfaces met along a ray from `h`, met along `ray`, each with the ray it was met by: the
/// query of `panes` asked again from where the ray leaves each surface letting light through plus
/// 1/1024, up to `reach` of how far the ray has gone from `ray`'s origin, until a surface lets
/// nothing through, nothing is met (a miss, listed last), or `layers` were met.
pub fn met<J: Set, B: RayQuery<J> + ?Sized, S: Passes>(
    panes: &Panes<B, S>, h: Hit<Full>, ray: &Ray, reach: impl Fn(f32) -> f32,
) -> Vec<(Hit<Full>, Ray)> {
    let (mut met, mut gone) = (vec![(h, *ray)], 0.0);
    while met.len() < panes.layers as usize {
        let (h, ray) = met[met.len() - 1];
        if h.material == 0 || panes.share(&h) == [0.0; 3] {
            break;
        }
        let t = leaving(&h);
        gone += t;
        let on = from(&ray, t);
        met.push((panes.met(&on, reach(gone)), on));
    }
    met
}

/// The colour of the pixel whose camera ray is `ray` and first hit `h`, each surface shaded by
/// `shade`: without `panes` (transparency off), the first surface alone; with it, of the surfaces
/// [`met`] along the ray, from the last the colour so far is the surface's colour times the share
/// it does not let through plus the colour behind it times the share it lets through
/// ([`Panes::share`]), each step an f64 one; the light let through the last met is lost.
pub fn through<O: Members, J: Set, B: RayQuery<J> + ?Sized, S: Passes>(
    h: &Hit<O>, ray: &Ray, panes: Option<&Panes<B, S>>, shade: impl Fn(&Hit<Full>, &Ray) -> Rgb,
) -> Rgb {
    let h = h.kept_in(Full::NONE);
    let Some(panes) = panes else { return shade(&h, ray) };
    let mut out = [0.0f64; 3];
    for (h, ray) in met(panes, h, ray, |_| BEHIND).iter().rev() {
        let c = shade(h, ray);
        let s = panes.share(h);
        (0..3).for_each(|j| out[j] = c[j] as f64 * (1.0 - s[j] as f64) + out[j] * s[j] as f64);
    }
    Rgb(out.map(|x| x as f32))
}
