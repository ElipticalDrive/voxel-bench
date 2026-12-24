//! Shades a view's hits with materials, the sky's light and the world's lights, asking a ray
//! query what lies between a hit and each light. Its definition: the hit point is the camera's
//! ray for the pixel at the hit's `t`, moved off the face along the hit's orientation by a
//! small offset each component states; the ambient term is the material's colour times the
//! sky's light on the face's side; the direct term of each light is the material's colour times
//! the light's strength at the hit point times max(0, n . toward) times the share of rays from
//! the hit point towards the light (across its extent: a direction light's angular size, an
//! area light's edges, a point's none) meeting nothing before it, so angular size zero is the
//! hard shadow exactly; the terms are summed; a miss shows the sky. What
//! else a component does is a feature a view asks for (`crate::featured`: extent, transparency,
//! bounces, occlusion), each a term or a loop that may be left out; one reference holds them all.
//!
//! Its components share their inputs ([`ports`]), their function's reads ([`function`]), the
//! run over a node's rows ([`run`]) and the hard shadow of one ray ([`shadow`]); those taking
//! transparency the surfaces' light let through ([`Panes`]), which the camera's ray ([`through`])
//! and the rays towards a light ([`seen`]) go on through.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data,
    field::{self, Field},
    ray_query::{self, Exit, Full, Held, Hit, Plain, RayQuery, Set, laid},
    the_world::{self, lighting::{lights::{self, Light}, sky::{self, Lights}}, materials::{self, Seen, pictures::Textures, transmission::{self, Transmission}}},
};
use crate::image::Rgb;
use mr_core::{Access, Domain, ElementPart, Members, EdgeOf, Extent, FnDecl, Io, MetaField, NodeType, Out, Port, Ray, Read, TypePart, Write};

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
        form: &[MetaField::IS_COMPARED],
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

/// The input of the light let through ([`ports_through`]), after the pictures' ports.
const TRANSMISSION: usize = PICTURES + 2;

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
        ..FnDecl::new("colour", Domain::Grid(Extent { input: 1, shape: &camera_data::PIXELS }))
    }
}

/// [`function`] of a component seeing through surfaces, reading [`ports_through`].
pub(crate) fn function_through(apis: Vec<&'static str>) -> FnDecl {
    let mut f = function(apis);
    f.reads.push(Read::Input { input: TRANSMISSION, how: Access::AtAny });
    f
}

/// A light's share seen from `origin` by one shadow ray along `d`: 1 where it meets nothing
/// before the light ([`lights::reach`]), else 0.
#[inline]
pub(crate) fn shadow<I: Set, Q: RayQuery<I> + ?Sized>(query: &Q, origin: [f32; 3], light: &Light, d: [f32; 3]) -> f32 {
    if query.cast(&Ray { origin, dir: d }, lights::reach(light, origin)).is_none() { 1.0 } else { 0.0 }
}

/// The knob `layers` of a component seeing through surfaces ([`through`], [`seen`]): the most
/// surfaces met along one ray, the light let through the last of them lost; its technique and its
/// reference state it alike.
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

/// How far the references move the hit point off the face, along its orientation.
pub(crate) const OFFSET: f32 = 1.0 / 1024.0;

/// What a node of this type reads for a pixel besides its hit.
pub struct Inputs<'a> {
    pub list: &'a [materials::Material],
    pub sky: Lights,
    pub lights: &'a [Light],
    pub query: &'a (dyn RayQuery<Plain> + Send + Sync),
    /// The pictures as the node's features chose (`materials::Seen`).
    pub seen: Seen<'a>,
    /// Only with transparency: the query `query` read as one whose hits hold their orientation
    /// and where the ray leaves them, and the light the materials let through ([`Inputs::panes`]).
    behind: Option<(&'a Behind, &'a transmission::Value)>,
}

/// The query of [`Inputs::panes`].
pub type Behind = dyn RayQuery<ray_query::Exiting> + Send + Sync;

impl<'a> Inputs<'a> {
    /// What its rays go on through, at most `layers` surfaces each: only with transparency.
    pub fn panes(&self, layers: u32) -> Option<Panes<'a, Behind>> {
        self.behind.and_then(|(query, list)| Panes::of(query, Some(list), &self.seen, layers))
    }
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
    let behind = behind.as_ref().map(|q| (q as &Behind, io.input::<transmission::Value>(TRANSMISSION)));
    let inputs = Inputs { list, sky, lights, query: &query, seen, behind };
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

/// [`crate::featured::TRANSPARENCY`] as a member of the set of features a node is made with.
pub struct Transparent;

impl ElementPart for Transparent {
    const PART: TypePart = crate::featured::part(crate::featured::TRANSPARENCY);
    type Value = ();
    const NONE: () = ();
}

/// [`crate::featured::BOUNCES`] as a member of the set of features a node is made with.
pub struct Bounced;

impl ElementPart for Bounced {
    const PART: TypePart = crate::featured::part(crate::featured::BOUNCES);
    type Value = ();
    const NONE: () = ();
}

/// [`crate::featured::OCCLUSION`] as a member of the set of features a node is made with.
pub struct Occluded;

impl ElementPart for Occluded {
    const PART: TypePart = crate::featured::part(crate::featured::OCCLUSION);
    type Value = ();
    const NONE: () = ();
}

/// `sky` (the port of the sky's light) of a component doing `feature`, an effect with no input
/// of its own: declared by the read of the sky's light it works on.
pub(crate) fn effect(sky: Port, feature: mr_core::Feature) -> Port {
    sky.reads_with("lighting.sky", feature)
}

/// The functions of a component drawing anew each frame: `advance`, once a frame, writing its
/// state, and `colour` ([`function`] or [`function_through`]), in the same APIs, reading it.
pub(crate) fn drawing(mut colour: FnDecl) -> Vec<FnDecl> {
    let apis = colour.apis.clone();
    colour.reads.insert(0, Read::State);
    vec![FnDecl { reads: vec![Read::State], writes: vec![Write::State], apis, ..FnDecl::new("advance", Domain::Once) }, colour]
}

/// The hits a transparent component reads: as [`hits`], and with transparency where the ray
/// leaves what it hit.
fn hits_through() -> Port {
    hits().reads_with(ray_query::EXIT, crate::featured::TRANSPARENCY)
}

/// The inputs of a component seeing through surfaces: [`ports_reading`] (the lights read by
/// `lights`) with [`hits_through`], its query read as one whose hits hold their orientation
/// and where the ray leaves them with transparency, to ask again behind a surface letting light
/// through (a walk not giving the exit has it given by the type, [`ray_query::exit_of`]), and
/// after them the light let through (`transmission`, only with transparency).
pub(crate) fn ports_through(sky: Port, lights: Port) -> Vec<Port> {
    let mut inputs = ports_reading(hits_through(), sky, lights);
    inputs[6] = ray_query::port("query")
        .reads_with(ray_query::ORIENTATION, crate::featured::TRANSPARENCY)
        .reads_with(ray_query::EXIT, crate::featured::TRANSPARENCY);
    debug_assert_eq!(inputs.len(), TRANSMISSION);
    inputs.push(transmission::reading("transmission"));
    inputs
}

/// How far a query behind a surface reaches, in units of the ray's direction.
pub(crate) const BEHIND: f32 = 1000.0;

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
    /// the pictures of a node.
    #[inline]
    pub fn of(query: &'a Q, list: Option<&'a transmission::Value>, seen: &Seen<'a>, layers: u32) -> Option<Self> {
        list.map(|list| Panes { query, list, pics: seen.textures(), layers })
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

    /// The share of light, per colour, going along `ray` from its origin up to `reach`: 1 where
    /// it meets nothing, else the product of the shares the surfaces met let through, 0 once one
    /// lets nothing through or `layers` surfaces were met. Each step an f32 one.
    #[inline]
    fn passing<I: Set>(&self, ray: &Ray, reach: f32) -> [f32; 3]
    where
        Q: RayQuery<I>,
    {
        let (mut ray, mut gone, mut left) = (*ray, 0.0, [1.0f32; 3]);
        for _ in 0..self.layers {
            let h = self.met(&ray, reach - gone);
            if h.material == 0 {
                return left;
            }
            let s = self.share(&h);
            (0..3).for_each(|k| left[k] *= s[k]);
            if left == [0.0; 3] {
                break;
            }
            let t = leaving(&h);
            (ray, gone) = (from(&ray, t), gone + t);
        }
        [0.0; 3]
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

/// The share of `light`, per colour, seen from `origin`: the mean over `rays` rays, ray `i`
/// along `dir(i)` up to the light ([`lights::reach`]), of what goes along each: without `panes`
/// (transparency off) all or nothing, every surface stopping it; with them the light the
/// surfaces met let through (the product of their shares, summed exactly over the rays). The one
/// statement of it for a technique casting rays towards the lights.
#[inline]
pub fn seen<I: Set, Q: RayQuery<I> + ?Sized, J: Set, B: RayQuery<J> + ?Sized>(
    query: &Q, panes: Option<&Panes<B>>, origin: [f32; 3], light: &Light, rays: u32, dir: impl Fn(u32) -> [f32; 3],
) -> [f32; 3] {
    let reach = lights::reach(light, origin);
    let ray = |i| Ray { origin, dir: dir(i) };
    let Some(panes) = panes else {
        let free = (0..rays).filter(|&i| query.cast(&ray(i), reach).is_none()).count();
        return [free as f32 / rays as f32; 3];
    };
    let mut sums = [crate::mean::Exact::default(); 3];
    for i in 0..rays {
        let share = panes.passing(&ray(i), reach);
        (0..3).for_each(|k| sums[k].add(share[k], 1));
    }
    sums.map(|s| s.mean())
}

/// Front to back along the camera's ray: the colour `shade(hit, ray)` gives each surface met
/// (the sky on a miss), each weighted by the share of light let through by the surfaces before
/// it and by the share it does not let through itself ([`Panes::share`]), the query of `panes`
/// asked again from just past each surface letting light through ([`leaving`]), until a surface
/// lets nothing through, the sky, or `panes.layers` surfaces were met; the light let through the
/// last of those is lost. Each step an f32 one. Without `panes` (transparency off):
/// `shade(h, ray)` alone.
pub fn through<S: Members, I: Set, Q: RayQuery<I> + ?Sized>(
    h: &Hit<S>, ray: &Ray, panes: Option<&Panes<Q>>, shade: impl Fn(&Hit<Full>, &Ray) -> Rgb,
) -> Rgb {
    let (mut h, mut ray) = (h.kept_in(Full::NONE), *ray);
    let Some(panes) = panes else { return shade(&h, &ray) };
    let (mut out, mut left) = ([0.0f32; 3], [1.0f32; 3]);
    for _ in 0..panes.layers {
        let c = shade(&h, &ray);
        let s = panes.share(&h);
        (0..3).for_each(|k| {
            out[k] += left[k] * (1.0 - s[k]) * c[k];
            left[k] *= s[k];
        });
        if h.material == 0 || left == [0.0; 3] {
            break;
        }
        ray = from(&ray, leaving(&h));
        h = panes.met(&ray, BEHIND);
    }
    Rgb(out)
}
