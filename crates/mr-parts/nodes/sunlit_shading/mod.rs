//! Shades a view's hits with materials, the sky's light and the world's lights, asking a ray
//! query what lies between a hit and each light. Its definition: the hit point is the camera's
//! ray for the pixel at the hit's `t`, moved off the face along the hit's orientation by a
//! small offset each component states; the ambient term is the material's colour times the
//! sky's light on the face's side; the direct term of each light is the material's colour times
//! the light's strength at the hit point times max(0, n . toward) times the share of rays from
//! the hit point towards the light (across its extent: a direction light's angular size, an
//! area light's edges, a point's none) meeting nothing before it, so angular size zero is the
//! hard shadow exactly; the terms are summed; a miss shows the sky. What the subtype `light`
//! says is added to that.
//!
//! Its components share their inputs ([`ports`]), their function's reads ([`function`]), the
//! run over a node's rows ([`run`]) and the hard shadow of one ray ([`shadow`]).
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data,
    field::{self, Field},
    ray_query::{self, Exit, Full, Held, Hit, Plain, RayQuery, Set, laid},
    the_world::{self, lighting::{lights::{self, Light}, sky::{self, Lights}}, materials::{self, Seen, pictures::Textures}},
};
use crate::image::Rgb;
use mr_core::{Access, Domain, ElementPart, Members, EdgeOf, Extent, FnDecl, Io, MetaField, NodeType, Out, Port, Ray, Read, TypePart, Write};

/// The subtype: how the terms are put together.
const LIGHT: MetaField = MetaField {
    name: "light",
    doc: "How the terms are put together; the values are those its references state, each saying what it adds.",
    subtype: true,
    ..MetaField::NONE
};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Shades a view's hits with materials, the sky's light and the world's lights, asking a ray query for shadows: ambient (the material times the side's light) plus, per light, direct (the material times its strength times max(0, n . toward) times the share of rays towards it across its extent meeting nothing); the sky on a miss.",
        inputs: vec![
            EdgeOf::of::<materials::Value>(),
            EdgeOf::of::<ray_query::laid::Value>(),
            EdgeOf::of::<camera_data::View>(),
            EdgeOf::of::<sky::Lights>(),
            EdgeOf::of::<lights::Value>(),
            EdgeOf::of::<camera::Value>(),
            EdgeOf::of::<ray_query::Value>(),
        ],
        outputs: vec![EdgeOf::of::<field::Value<Rgb>>()],
        form: &[MetaField::IS_COMPARED, LIGHT],
        ..Default::default()
    }
}

/// The inputs of a component of this type, in this order: `hits` (holding `hits`' parts),
/// `view`, `materials` (their colours), `sky` (the sky's light, as `sky`), `lights` (the list,
/// declaring `lights::WGSL`), `camera`, `query`, then the pictures' (`materials::seen_ports`, the
/// hits reading what that read takes, `ray_query::seeing`).
pub(crate) fn ports(hits: Port, sky: Port) -> Vec<Port> {
    ports_reading(hits, sky, lights::reading("lights"))
}

/// [`ports`], the lights read by `lights` (a port of [`lights::reading`] or [`lights::across`]).
pub(crate) fn ports_reading(hits: Port, sky: Port, lights: Port) -> Vec<Port> {
    vec![
        hits,
        camera_data::port("view"),
        the_world::port("materials").reads("materials.colours"),
        sky,
        lights,
        camera::port("camera"),
        ray_query::port("query"),
    ]
    .into_iter()
    .chain(materials::seen_ports())
    .enumerate()
    .map(|(i, p)| if i == 0 { ray_query::seeing(p) } else { p })
    .collect()
}

/// The input of the first of the pictures' ports (`materials::seen_ports`).
pub(crate) const PICTURES: usize = 7;

/// The hits a component of this type reads by default: their orientation (and what the read of
/// pictures takes, added by [`ports`]).
pub fn hits() -> Port {
    field::parted::<ray_query::Hits>("hits").reads(ray_query::ORIENTATION)
}

/// The function `colour` over the view's pixels, reading [`ports`], in `apis`.
pub fn function(apis: Vec<&'static str>) -> FnDecl {
    FnDecl {
        reads: vec![
            Read::Input { input: 0, how: Access::AtOwn },
            Read::Input { input: 2, how: Access::AtAny },
            Read::Input { input: 3, how: Access::AtAny },
            Read::Input { input: 4, how: Access::AtAny },
            Read::Input { input: 5, how: Access::Calls },
            Read::Input { input: 6, how: Access::Calls },
        ]
        .into_iter()
        .chain(materials::seen_reads(PICTURES))
        .collect(),
        writes: vec![Write::Output { port: 0, how: Out::One }],
        apis,
        ..FnDecl::new("colour", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
    }
}

/// A light's share seen from `origin` by one shadow ray along `d`: 1 where it meets nothing
/// before the light ([`lights::reach`]), else 0.
#[inline]
pub(crate) fn shadow<I: Set, Q: RayQuery<I> + ?Sized>(query: &Q, origin: [f32; 3], light: &Light, d: [f32; 3]) -> f32 {
    if query.cast(&Ray { origin, dir: d }, lights::reach(light, origin)).is_none() { 1.0 } else { 0.0 }
}

/// The colour of hit `h`, met along `ray`, by a query of hits holding `I` (none of its parts
/// read): a miss shows the sky; each light seen wholly where one ray towards it meets nothing
/// (`sky::sun::shade`); the surface's colour as `seen` reads it.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn shadowed<S: Members, I: Set, Q: RayQuery<I> + ?Sized>(
    h: &Hit<S>, ray: &Ray, list: &[materials::Material], l: &Lights, ls: &[Light], query: &Q, seen: Seen,
) -> Rgb {
    if h.material == 0 {
        return Rgb(l.sky);
    }
    let n = h.part::<ray_query::Orientation>();
    sky::sun::shade(seen.surface(h, list), n, h.t, ray, l, ls, |o, li, d| shadow(query, o, li, d))
}

/// The knob `layers` of a component seeing through surfaces ([`through`]): the most surfaces
/// met along one ray, the light let through the last of them lost; its technique and its
/// reference state it alike.
pub(crate) fn layers_knob() -> mr_core::KnobDecl {
    mr_core::KnobDecl {
        name: "layers",
        default: 8.0,
        doc: "the most surfaces met along one ray, 1 or more (whole); the light let through the last of them is lost",
        range: Some((1.0, 64.0)),
        kind: mr_core::Numbers::Whole,
        spacing: mr_core::Spacing::Logarithmic,
        ..Default::default()
    }
}

/// The knob `layers` of `k` ([`layers_knob`]), at least 1.
pub fn layers(k: &mr_core::Knobs) -> u32 {
    (k.get("layers") as u32).max(1)
}

/// How far the references move the hit point off the face, along its orientation.
pub(crate) const OFFSET: f32 = 1.0 / 1024.0;

/// The colour of hit `h`, met along `ray`, by a query of hits holding `I` (none of its parts
/// read), as plainly as it is stated: a miss shows the sky; the surface's colour (as `seen` reads
/// it) times the side's light, plus [`added`]'s direct terms from the hit point (the ray at
/// `t` moved [`OFFSET`] along the orientation, each step an f32 one). For the references.
#[allow(clippy::too_many_arguments)]
pub(crate) fn shadowed_plainly<S: Members, I: Set, Q: RayQuery<I> + ?Sized>(
    h: &Hit<S>, ray: &Ray, list: &[materials::Material], l: &Lights, ls: &[Light], query: &Q, seen: Seen,
) -> Rgb {
    if h.material == 0 {
        return Rgb(l.sky);
    }
    let n = h.part::<ray_query::Orientation>();
    let c = seen.surface(h, list);
    let side = l.side(n);
    let origin = [0, 1, 2].map(|k| ray.origin[k] + ray.dir[k] * h.t + n[k] * OFFSET);
    added([0, 1, 2].map(|k| c[k] * side), c, n, origin, ls, query)
}

/// What a node of this type reads for a pixel besides its hit.
pub struct Inputs<'a> {
    pub list: &'a [materials::Material],
    pub sky: Lights,
    pub lights: &'a [Light],
    pub query: &'a (dyn RayQuery<Plain> + Send + Sync),
    /// The pictures as the node's features chose (`materials::Seen`).
    pub seen: Seen<'a>,
    /// The query `query` read as one whose hits hold their orientation and where the ray leaves
    /// them, to ask again behind a surface letting light through: only with transparency.
    pub behind: Option<&'a (dyn RayQuery<ray_query::Exiting> + Send + Sync)>,
}

/// Runs a node's rows, made with the features `f`: `shade(px, hit, ray, inputs)` per pixel (the
/// hit holding what its field holds, the ray the camera's for the pixel), read from [`ports`],
/// written to the output `colour`.
pub fn run(io: &mut Io, f: impl Members, shade: impl Fn([u32; 2], &Hit<Held>, &Ray, &Inputs) -> Rgb) {
    let hits: laid::Value = io.input::<laid::Value>(0).clone();
    let list: &materials::Value = io.input(2);
    let sky: Lights = *io.input::<Lights>(3);
    let lights: &lights::Value = io.input(4);
    let cam: &camera::Value = io.input(5);
    let query = ray_query::input(io, 6);
    let seen = Seen::read(io, &f, PICTURES);
    let behind = f.holds::<Transparent>().then(|| ray_query::input(io, 6));
    let inputs = Inputs { list, sky, lights, query: &query, seen, behind: behind.as_ref().map(|q| q as _) };
    let (extent, rows) = (io.extent, io.rows);
    let w = extent[0] as usize;
    let at = |px: [u32; 2]| hits.get(px[1] as usize * w + px[0] as usize);
    let out = Field::from_fn(extent, rows, |px| Rgb(shade(px, &at(px), &cam.ray(px, extent), &inputs).0));
    io.put::<field::Value<Rgb>>(0, Arc::new(out));
}

/// The sum of the terms, each an f32 product, summed exactly and rounded once
/// ([`crate::mean::Exact`], as `sky::sun::lit`): `ambient` (per colour component), then per light of `list` in its order facing `n` (n . d above 0, d its
/// direction from `origin`) and seen by one shadow ray ([`shadow`]) the colour `c` times its
/// strength at `origin` times n . d. For the shaders and references stating the sum so.
#[inline]
pub fn added<I: Set, Q: RayQuery<I> + ?Sized>(ambient: [f32; 3], c: [f32; 3], n: [f32; 3], origin: [f32; 3], list: &[Light], query: &Q) -> Rgb {
    let mut sums = [crate::mean::Exact::default(); 3];
    (0..3).for_each(|k| sums[k].add(ambient[k], 1));
    for light in list {
        let d = lights::toward(light, origin);
        let facing = n[0] * d[0] + n[1] * d[1] + n[2] * d[2];
        if facing > 0.0 && shadow(query, origin, light, d) == 1.0 {
            let s = lights::strength(light, origin);
            (0..3).for_each(|k| sums[k].add(c[k] * s[k] * facing, 1));
        }
    }
    Rgb(sums.map(|e| e.sum()))
}

pub use crate::edges::the_world::materials::pictures::TRANSMISSION;

/// [`crate::featured::TRANSPARENCY`] as a member of the set of features a node is made with.
pub struct Transparent;

impl ElementPart for Transparent {
    const PART: TypePart = crate::featured::part(crate::featured::TRANSPARENCY);
    type Value = ();
    const NONE: () = ();
}

/// The hits a transparent component reads: as [`hits`], and with transparency where the ray
/// leaves what it hit.
fn hits_through() -> Port {
    hits().reads_with(ray_query::EXIT, crate::featured::TRANSPARENCY)
}

/// The inputs of a transparent component: [`ports`] with [`hits_through`], its query read as
/// one whose hits hold their orientation and where the ray leaves them with transparency, to
/// ask again behind a surface letting light through (so a walk giving no exit cannot feed it
/// there); shadow rays read none of its parts.
pub(crate) fn ports_through(sky: Port) -> Vec<Port> {
    let mut inputs = ports(hits_through(), sky);
    inputs[6] = ray_query::port("query")
        .reads_with(ray_query::ORIENTATION, crate::featured::TRANSPARENCY)
        .reads_with(ray_query::EXIT, crate::featured::TRANSPARENCY);
    inputs
}

/// How far a query behind a surface reaches, in units of the ray's direction.
pub(crate) const BEHIND: f32 = 1000.0;

/// The share of light `material` (not 0) lets through on `side` at `place`: the texel of
/// [`TRANSMISSION`], each component kept within 0 to 1; none (all 0) without textures or where
/// the world maps no such texture there.
#[inline]
pub fn transmission(pics: Option<&Textures>, material: u16, side: usize, place: [f32; 2]) -> [f32; 3] {
    pics.and_then(|p| p.datum(TRANSMISSION, material, side, place)).map_or([0.0; 3], |c| c.map(|x| x.clamp(0.0, 1.0)))
}

/// The share hit `h` (met along `ray`) lets through ([`transmission`] at its side and place);
/// none on a miss.
#[inline]
pub fn share(h: &Hit<Full>, pics: Option<&Textures>) -> [f32; 3] {
    if h.material == 0 {
        return [0.0; 3];
    }
    let n = h.part::<ray_query::Orientation>();
    transmission(pics, h.material, ray_query::side(n), h.part::<ray_query::Place>())
}

/// The ray past hit `h` of `ray`: from where `ray` leaves what it hit plus `offset`, in the same
/// direction.
#[inline]
pub(crate) fn past(h: &Hit<Full>, ray: &Ray, offset: f32) -> Ray {
    let t = h.part::<Exit>() + offset;
    Ray { origin: [0, 1, 2].map(|k| ray.origin[k] + ray.dir[k] * t), dir: ray.dir }
}

/// The hit of `query` along `ray` up to [`BEHIND`], holding every part: those it gives, and the
/// place its caster gives ([`Hit::placed`]); a miss where it meets nothing.
#[inline]
pub(crate) fn behind_hit<I: Set, Q: RayQuery<I> + ?Sized>(query: &Q, ray: &Ray) -> Hit<Full> {
    query.cast(ray, BEHIND).map_or(Hit::MISS, |b| b.to::<Full>().placed(&camera::Cast::point(*ray)))
}

/// Front to back along the camera's ray: the colour `shade(hit, ray)` gives each surface met
/// (the sky on a miss), each weighted by the share of light let through by the surfaces before
/// it and by the share it does not let through itself ([`share`]), the query `behind` repeated
/// from just past each surface letting light through (`offset` past where the ray leaves it),
/// until a surface lets nothing through, the sky, or `layers` surfaces were met; the light let
/// through the last of those is lost. Each step an f32 one. Without `behind` (transparency
/// off): `shade(h, ray)` alone.
#[allow(clippy::too_many_arguments)]
pub fn through<S: Members, I: Set, Q: RayQuery<I> + ?Sized>(
    h: &Hit<S>, ray: &Ray, behind: Option<&Q>, pics: Option<&Textures>, offset: f32, layers: u32,
    shade: impl Fn(&Hit<Full>, &Ray) -> Rgb,
) -> Rgb {
    let (mut h, mut ray) = (h.kept_in(Full::NONE), *ray);
    let Some(query) = behind else { return shade(&h, &ray) };
    let (mut out, mut left) = ([0.0f32; 3], [1.0f32; 3]);
    for _ in 0..layers {
        let c = shade(&h, &ray);
        let s = share(&h, pics);
        (0..3).for_each(|k| {
            out[k] += left[k] * (1.0 - s[k]) * c[k];
            left[k] *= s[k];
        });
        if h.material == 0 || left == [0.0; 3] {
            break;
        }
        ray = past(&h, &ray, offset);
        h = behind_hit(query, &ray);
    }
    Rgb(out)
}
