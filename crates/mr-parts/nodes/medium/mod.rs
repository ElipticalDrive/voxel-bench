//! Sees a view's shaded colours through the world's media: per pixel, the colour some surface
//! technique gave, changed along the camera's ray from the eye to what it met (the query asked
//! again for how far that is, the far distance on a miss) by the media the world's lighting
//! part describes, each lit by the world's lights and sky. How much of each light is seen from a
//! point of the ray it takes from another node (`edges::light_share`), as `nodes::lit_shading` does,
//! so any technique finding shares goes with it. Its output is a colour in the form, as every
//! shading's. So the media combine with any surface technique, written once in a
//! technique of this type; what the subtype `medium` says is how the light is taken away and
//! scattered in.
//!
//! Its components share their inputs ([`ports`]), their element function ([`function_towards_sky`]),
//! how far a pixel's ray reaches ([`length`]), the span of it a medium's box holds ([`span`], and in
//! f64 [`span_exact`]), what a reference may render of a medium ([`renders`]) and their scalar
//! run ([`run`]). Those that march the lights' shafts take the lights' shares beside
//! ([`ports_lit`], [`function`], [`run_lit`]) and share what is asked of them ([`share`]) and the
//! march ([`seen`], [`through`], [`steps`]), told the share of a light seen from a point.
use std::sync::Arc;

use crate::edges::{
    camera, camera_data, field::{self, Field},
    light_share::{self, COLOUR, Shares},
    ray_query::{self, Plain, RayQuery, Set},
    the_world::lighting::{lights::{self, Light}, media, sky::{self, sun}},
};
use crate::featured::COLOURED_SHADOWS;
use crate::image::Rgb;
use mr_core::{Access, Domain, ElementPart, Members, Extent, FnDecl, Io, MetaField, Out, Port, Ray, Read, TypePart, Write};

/// The subtype: how the light is taken away and scattered in.
const MEDIUM: MetaField = MetaField {
    name: "medium",
    doc: "How the light is taken away and scattered in; the values are those its references state, each its own.",
    subtype: true,
    ..MetaField::NONE
};

mr_core::node_type! {
    Medium: "Sees a view's shaded colours through the world's media, lit by its lights and sky, the share of each light seen from a point taken from another node: the colour changed along the camera's ray up to what the query meets.";
    takes {
        colour: field::Value<Rgb>,
        view: camera_data::View,
        sky: sky::Lights,
        lights: lights::Value,
        media: media::Value,
        camera: camera::Value,
        query: ray_query::Value,
    }
    may_take { share: light_share::Value }
    gives { colour: field::Value<Rgb> }
    of { colour: [view] }
    form: &[MetaField::IS_COMPARED, MEDIUM],
}

/// The inputs of a component of this type scattering no light of the world's lights, in this order: `colour` (the shaded colours),
/// `view`, `sky` (the sky's light, as `sky`), `lights` (the list, declaring `lights::WGSL`),
/// `camera`, `query`, `media` (the list, only with media: last, as a feature's argument comes
/// after the others).
pub(crate) fn ports(sky: Port) -> Vec<Port> {
    vec![
        field::port::<Rgb>("colour"),
        camera_data::port("view"),
        sky,
        lights::reading("lights"),
        camera::port("camera"),
        ray_query::port("query"),
        // Last: it exists only with the feature, whose argument comes after the others.
        media::reading("media").only_with(media::MEDIA),
    ]
}

/// The input of the media among [`ports`]; among [`ports_lit`] it stands after [`SHARE`].
const MEDIA: usize = 6;
/// The input of the lights' shares among [`ports_lit`].
pub(crate) const SHARE: usize = MEDIA;

/// The inputs of a component scattering the lights' light: [`ports`], and before the media the
/// shares of the lights (per colour with coloured shadows). As the media are, they are read only with
/// the feature `media`: a view asking it is refused where nobody gives them, so no light is taken
/// for seen whole for want of a share.
pub(crate) fn ports_lit(sky: Port) -> Vec<Port> {
    let mut inputs = ports(sky);
    inputs.insert(SHARE, light_share::port("share").reads_with(COLOUR, COLOURED_SHADOWS).only_with(media::MEDIA).optional());
    inputs
}

/// [`media::MEDIA`] as a member of the set of features a node is made with (`crate::featured`).
pub struct Mediated;

impl ElementPart for Mediated {
    const PART: TypePart = crate::featured::part(media::MEDIA);
    type Value = ();
    const NONE: () = ();
}

/// The element function named `name`, per pixel of the view, reading its colour and `reads`.
fn per_pixel(name: &'static str, apis: Vec<&'static str>, reads: &[(usize, Access)]) -> FnDecl {
    let reads = [(0, Access::AtOwn)].iter().chain(reads);
    FnDecl {
        reads: reads.map(|&(input, how)| Read::Input { input, how }).collect(),
        writes: vec![Write::Output { port: 0, how: Out::One }],
        apis,
        ..FnDecl::new(name, Domain::Grid(Extent { input: 1, shape: &camera_data::PIXELS }))
    }
}

/// The element function of a component that sees the colour lit by the world's lights, over
/// [`ports_lit`].
pub fn function(name: &'static str, apis: Vec<&'static str>) -> FnDecl {
    per_pixel(name, apis, &[(3, Access::AtAny), (4, Access::Calls), (5, Access::Calls), (SHARE, Access::Calls), (SHARE + 1, Access::AtAny)])
}

/// The element function of a component that sees the colour towards the sky, over [`ports`].
pub fn function_towards_sky(name: &'static str, apis: Vec<&'static str>) -> FnDecl {
    per_pixel(name, apis, &[(2, Access::AtAny), (4, Access::Calls), (5, Access::Calls), (MEDIA, Access::AtAny)])
}

/// How far the camera's rays are asked of the query.
pub(crate) const TMAX: f32 = 1000.0;
/// How far the media reach along a ray meeting nothing.
pub(crate) const FAR: f32 = 128.0;

/// How far `ray` reaches: the t of what the query meets up to [`TMAX`], [`FAR`] on a miss.
pub fn length<I: Set, Q: RayQuery<I> + ?Sized>(query: &Q, ray: &Ray) -> f32 {
    query.cast(ray, TMAX).map_or(FAR, |h| h.t)
}

/// The span of `ray` from 0 to `length` the box of `m` holds, as (from, to) in t, where it holds
/// some: per axis the t where the ray crosses the box's two sides (an infinite side never
/// crossed, a ray along a side's plane taken as crossing it nowhere), the latest entry and the
/// earliest exit.
pub(crate) fn span(m: &media::Medium, ray: &Ray, length: f32) -> Option<(f32, f32)> {
    let (mut from, mut to) = (0.0f32, length);
    for k in 0..3 {
        let a = (m.lo[k] - ray.origin[k]) / ray.dir[k];
        let b = (m.hi[k] - ray.origin[k]) / ray.dir[k];
        from = from.max(a.min(b));
        to = to.min(a.max(b));
    }
    (from < to).then_some((from, to))
}

/// The span of `ray` from 0 to `length` the box of `m` holds, as [`span`] in f64.
pub fn span_exact(m: &media::Medium, ray: &Ray, length: f64) -> Option<(f64, f64)> {
    let (mut from, mut to) = (0.0f64, length);
    for k in 0..3 {
        let d = f64::from(ray.dir[k]);
        let a = (f64::from(m.lo[k]) - f64::from(ray.origin[k])) / d;
        let b = (f64::from(m.hi[k]) - f64::from(ray.origin[k])) / d;
        from = from.max(a.min(b));
        to = to.min(a.max(b));
    }
    (from < to).then_some((from, to))
}

/// Whether `m` holds nothing a reference of this type does not render: no emission, an even
/// phase and an index of refraction of 1 (the world describes more than a technique renders: a
/// reference refuses what it would otherwise ignore). Every shape of its extinction it renders
/// (`media::Medium::depth_exact`).
pub fn renders(m: &media::Medium) -> bool {
    let none = media::Medium::everywhere(0.0);
    (m.emission, m.anisotropy, m.ior) == (none.emission, none.anisotropy, none.ior)
}

/// The most parts of a ray a march takes.
pub const MOST: u32 = 32;

/// The parts of a ray the knob `steps` says, 1 to [`MOST`].
pub fn steps(k: &mr_core::Knobs) -> u32 {
    (k.get("steps") as u32).clamp(1, MOST)
}

/// The share of light `which` of the world's list seen from `p` for pixel `px`, per colour, as
/// `share` says it (`light_share::per_colour`: `coloured`, each colour's own). None is given only
/// where no medium is: then the whole light.
#[inline]
pub fn share<L: Shares + ?Sized>(share: Option<&L>, coloured: bool, px: [u32; 2], which: usize, p: [f32; 3]) -> [f32; 3] {
    share.map_or([1.0; 3], |s| light_share::per_colour(s, coloured, p, which, px))
}

/// Whether one ray from `p` towards `light` meets nothing before it, as its share of every colour:
/// for the unit tests of the marches.
#[cfg(test)]
pub(crate) fn sees<I: Set, Q: RayQuery<I> + ?Sized>(query: &Q, light: &Light, p: [f32; 3]) -> [f32; 3] {
    let met = query.cast(&Ray { origin: p, dir: lights::toward(light, p) }, lights::reach(light, p));
    if met.is_none() { [1.0; 3] } else { [0.0; 3] }
}

/// The colour `c` seen along `ray`, reaching `length`, through the medium `m` lit by `ls`: over
/// the span its box holds ([`span`]) c times what the medium keeps of it, plus per light counting
/// at the span's middle its strength there times the medium's scattering share times the sum, over
/// `steps` equal parts of the span, of the share of the light each takes away times the share of the
/// light seen from its middle: `shared(index, t, point)` per colour, the light's index in `ls`, the
/// middle's t along the ray and its place.
#[allow(clippy::too_many_arguments)]
pub fn through(c: Rgb, ray: &Ray, length: f32, m: &media::Medium, steps: u32, ls: &[Light], faintest: f32, shared: &impl Fn(usize, f32, [f32; 3]) -> [f32; 3]) -> Rgb {
    let Some((a, b)) = span(m, ray, length) else { return c };
    let span = b - a;
    let n = steps as f32;
    let fade = m.depth(ray, a, span);
    let kept = [0, 1, 2].map(|k| c[k] * (-fade[k]).exp());
    Rgb(lights::summed(kept, m.scattering, ls, sun::at(ray, a + span * 0.5), faintest, |light, _| {
        let mut parts = [crate::mean::Exact::default(); 3];
        for i in 0..steps {
            let t = a + span * ((i as f32 + 0.5) / n);
            let seen = shared(light, t, sun::at(ray, t));
            if seen != [0.0; 3] {
                let before = m.depth(ray, a, span * (i as f32 / n));
                let part = m.depth(ray, a + span * (i as f32 / n), span / n);
                (0..3).for_each(|k| parts[k].add((-before[k]).exp() * sky::seen_through::share(part[k]) * seen[k], 1));
            }
        }
        parts.map(|e| e.sum())
    }))
}

/// The colour `c` seen along `ray`, up to what `query` meets, through every medium of `ms` in
/// turn ([`through`]).
#[allow(clippy::too_many_arguments)]
pub fn seen<I: Set, Q: RayQuery<I> + ?Sized>(c: Rgb, ray: &Ray, ms: &[media::Medium], steps: u32, ls: &[Light], faintest: f32, query: &Q, shared: impl Fn(usize, f32, [f32; 3]) -> [f32; 3]) -> Rgb {
    let length = length(query, ray);
    ms.iter().fold(c, |c, m| through(c, ray, length, m, steps, ls, faintest, &shared))
}

/// What a node of this type reads for a pixel besides its colour and its ray.
pub struct Inputs<'a> {
    pub px: [u32; 2],
    /// The sky's light (the input `sky`; black where the function does not read it).
    pub sky: [f32; 3],
    pub lights: &'a [Light],
    pub media: &'a [media::Medium],
    pub query: &'a (dyn RayQuery<Plain> + Send + Sync),
    /// How much of each light is seen from a point (only of [`run_lit`]).
    pub share: Option<&'a (dyn light_share::Native + 'static)>,
}

/// Runs a node taking [`ports`], made with the features `f`: per pixel `see(colour, ray, inputs)` (the ray
/// the camera's for the pixel) where the set holds [`Mediated`], else the colour as it is.
pub fn run(io: &mut Io, f: impl Members, see: impl Fn(Rgb, &Ray, &Inputs) -> Rgb) {
    run_over(io, f, MEDIA, see);
}

/// [`run`] of a node taking [`ports_lit`].
pub fn run_lit(io: &mut Io, f: impl Members, see: impl Fn(Rgb, &Ray, &Inputs) -> Rgb) {
    run_over(io, f, SHARE + 1, see);
}

/// [`run`], the media at the input `media`, any input between them and the query the lights' shares.
fn run_over(io: &mut Io, f: impl Members, media: usize, see: impl Fn(Rgb, &Ray, &Inputs) -> Rgb) {
    let colours: field::Value<Rgb> = io.input::<field::Value<Rgb>>(0).clone();
    let extent = io.extent;
    let at = |px: [u32; 2]| colours.values[(px[1] * extent[0] + px[0]) as usize];
    let out = if f.holds::<Mediated>() {
        // Each read only by the components whose function reads it (fog the sky, light
        // shafts the lights): nothing where it is not.
        let sky = io.input_if::<sky::Lights>(2).map_or([0.0; 3], |l| l.sky);
        let ls: &[Light] = io.input_if::<lights::Value>(3).map_or(&[], |l| &l[..]);
        let ms: &media::Value = io.input(media);
        let share = if media > SHARE { io.input_if::<light_share::Value>(SHARE).map(light_share::open) } else { None };
        let cam: &camera::Value = io.input(4);
        let query = ray_query::input(io, 5);
        Field::from_fn(io, |px| see(at(px), &cam.ray(px, extent), &Inputs { px, sky, lights: ls, media: ms, query: &query, share }))
    } else {
        Field::from_fn(io, at)
    };
    io.put::<field::Value<Rgb>>(0, Arc::new(out));
}
