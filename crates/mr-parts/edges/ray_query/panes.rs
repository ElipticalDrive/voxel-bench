//! A ray going on through the surfaces it meets that let light through: what it needs ([`Panes`]:
//! the query asked again behind each, what light one lets through, given by the reader), a
//! step behind a surface ([`leaving`], [`from`]), what it meets there ([`Panes::behind`]), and as
//! plainly as it is stated, for the references, the surfaces met listed ([`met`]) and composited
//! along the camera's ray ([`through`]).
//!
//! What a surface is, is decided here alone, for rays from the eye and towards a light alike
//! ([`Panes::behind`]): two touching cells whose materials both let light through have none
//! between them, so no face there dims, colours or counts. Of one material they are one body; of
//! two the ray crosses a border, told to whoever asks where the matter changes.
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

/// What light the things a ray meets let through, as a reader finds it.
pub trait Passes {
    /// The share of light, per colour, the surface `h` lets through (none on a miss).
    fn share(&self, h: &Hit<Full>) -> [f32; 3];
    /// Whether cells of `material` let light through, whatever a texture on a side of them says: a
    /// border between two has no side.
    fn clear(&self, material: u16) -> bool;
}

/// [`Passes`] as two functions say it.
pub struct Lets<S, C> {
    pub share: S,
    pub clear: C,
}

impl<S: Fn(&Hit<Full>) -> [f32; 3], C: Fn(u16) -> bool> Passes for Lets<S, C> {
    #[inline]
    fn share(&self, h: &Hit<Full>) -> [f32; 3] {
        (self.share)(h)
    }
    #[inline]
    fn clear(&self, material: u16) -> bool {
        (self.clear)(material)
    }
}

/// Where everything stops light: what a reader seeing through nothing names ([`Panes`] of none).
pub struct Opaque;

impl Passes for Opaque {
    fn share(&self, _: &Hit<Full>) -> [f32; 3] {
        [0.0; 3]
    }
    fn clear(&self, _: u16) -> bool {
        false
    }
}

/// What a ray needs to go on through the surfaces letting light through: the query asked again
/// behind each, what light a hit lets through ([`Passes`]), and the most surfaces met along one
/// ray ([`layers_knob`]).
pub struct Panes<'a, Q: ?Sized, S = Opaque> {
    query: &'a Q,
    passes: S,
    pub(crate) layers: u32,
}

/// The most cells a ray crosses from one surface to the next ([`Panes::behind`]), more than lie
/// along one in any world made: past them the next is taken for a surface, so a ray ends.
const TOUCHING: u32 = 4096;

/// How far a ray has come: a hit, the ray it was met by, and how far from the first ray's origin
/// that one starts, in units of its direction.
#[derive(Clone, Copy, Debug)]
pub struct Way {
    pub h: Hit<Full>,
    pub ray: Ray,
    pub gone: f32,
}

impl Way {
    /// At `h`, the first met, by `ray`.
    #[inline]
    pub fn first(h: Hit<Full>, ray: &Ray) -> Way {
        Way { h, ray: *ray, gone: 0.0 }
    }
}

impl<'a, Q: ?Sized, S: Passes> Panes<'a, Q, S> {
    #[inline]
    pub fn new(query: &'a Q, layers: u32, passes: S) -> Self {
        Panes { query, passes, layers }
    }

    /// The share of light, per colour, hit `h` lets through; none on a miss.
    #[inline]
    pub(crate) fn share(&self, h: &Hit<Full>) -> [f32; 3] {
        self.passes.share(h)
    }

    /// Whether no surface lies between `a` and `b`, met by a ray cast from where it left `a`: both
    /// have an inside, `b` begins where `a` ends (the ray starts within it), and both let light
    /// through.
    #[inline]
    fn joined(&self, a: &Hit<Full>, b: &Hit<Full>) -> bool {
        let inside = |h: &Hit<Full>| h.part::<Exit>() > h.t;
        b.material != 0 && b.t <= 0.0 && inside(a) && inside(b) && self.passes.clear(a.material) && self.passes.clear(b.material)
    }

    /// The next surface behind that of `way`, which lets light through (a miss where nothing is
    /// met): the query asked again from where the ray leaves it plus 1/1024, up to `reach` of how
    /// far the ray has gone, and so on through every cell touching the one before with no surface
    /// between them ([`Panes::joined`]), each told to `crossed` on the way.
    #[inline]
    pub fn behind<I: Set>(&self, way: &Way, reach: impl Fn(f32) -> f32, mut crossed: impl FnMut(&Way)) -> Way
    where
        Q: RayQuery<I>,
    {
        let mut at = *way;
        for _ in 0..TOUCHING {
            let t = leaving(&at.h);
            let (ray, gone) = (from(&at.ray, t), at.gone + t);
            let next = Way { h: self.met(&ray, reach(gone)), ray, gone };
            if !self.joined(&at.h, &next.h) {
                return next;
            }
            crossed(&next);
            at = next;
        }
        at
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

/// A surface met along a ray, and the cells crossed on the way to it from the one before, with no
/// surface between them and it ([`Panes::behind`]).
pub struct Met {
    pub crossed: Vec<Way>,
    pub way: Way,
}

/// The surfaces met along a ray from `h`, met along `ray`, each with the ray it was met by: behind
/// each letting light through the next ([`Panes::behind`]), up to `reach` of how far the ray has
/// gone from `ray`'s origin, until a surface lets nothing through, nothing is met (a miss, listed
/// last), or `layers` were met.
pub fn met<J: Set, B: RayQuery<J> + ?Sized, S: Passes>(
    panes: &Panes<B, S>, h: Hit<Full>, ray: &Ray, reach: impl Fn(f32) -> f32,
) -> Vec<Met> {
    let mut met = vec![Met { crossed: vec![], way: Way::first(h, ray) }];
    while met.len() < panes.layers as usize {
        let last = &met[met.len() - 1].way;
        if last.h.material == 0 || panes.share(&last.h) == [0.0; 3] {
            break;
        }
        let mut crossed = vec![];
        let way = panes.behind(last, &reach, |c| crossed.push(*c));
        met.push(Met { crossed, way });
    }
    met
}

/// The colour of the pixel whose camera ray is `ray` and first hit `h`, each surface shaded by
/// `shade`: without `panes` (transparency off), the first surface alone; with it, of the surfaces
/// [`met`] along the ray, from the last the colour so far is the surface's colour times the share
/// it does not let through plus the colour behind it times the share it lets through
/// ([`Panes::share`]), each step an f64 one; the light let through the last met is lost. The colour
/// leaving surface i (from 1 on) arrives at the one before it as `arrives(met, i, colour)`.
pub fn through<O: Members, J: Set, B: RayQuery<J> + ?Sized, S: Passes>(
    h: &Hit<O>, ray: &Ray, panes: Option<&Panes<B, S>>, arrives: impl Fn(&[Met], usize, [f64; 3]) -> [f64; 3],
    shade: impl Fn(&Hit<Full>, &Ray) -> Rgb,
) -> Rgb {
    let h = h.kept_in(Full::NONE);
    let Some(panes) = panes else { return shade(&h, ray) };
    let met = met(panes, h, ray, |_| BEHIND);
    let mut out = [0.0f64; 3];
    for (i, Met { way, .. }) in met.iter().enumerate().rev() {
        let (c, s) = (shade(&way.h, &way.ray), panes.share(&way.h));
        out = [0, 1, 2].map(|j| c[j] as f64 * (1.0 - s[j] as f64) + out[j] * s[j] as f64);
        if i > 0 {
            out = arrives(&met, i, out);
        }
    }
    Rgb(out.map(|x| x as f32))
}
