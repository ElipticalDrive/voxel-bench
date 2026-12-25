//! Shades a view's hits with materials, the sky's light and the world's lights, asking a ray
//! query what lies between a hit and each light. Its definition: the hit point is the camera's
//! ray for the pixel at the hit's `t`, moved off the face along the hit's orientation by a
//! small offset each component states; the ambient term is the material's colour times the
//! sky's light on the face's side; the direct term of each light is the material's colour times
//! the light's strength at the hit point times max(0, n . toward) times the share of rays from
//! the hit point towards the light (across its extent: a direction light's angular size, an
//! area light's edges, a point's none) meeting nothing before it, so angular size zero is the
//! hard shadow exactly; a light whose strength at the hit point is fainter than the view's
//! `faintest_light` counts nothing (`lights::reaching`); the terms are summed; a miss shows the
//! sky. What else a component does is a feature a view asks for (`crate::featured`: extent, transparency,
//! bounces, occlusion), each a term or a loop that may be left out; one reference holds them all.
//!
//! Its components share their inputs ([`ports`]), their function's reads ([`function`]), the
//! run ([`run`]) and the hard shadow of one ray ([`shadow`]).
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data,
    field::{self, Field},
    ray_query::{self, Full, Held, Hit, Plain, RayQuery, Set, laid, panes::{Panes, Passes, on}},
    the_world::{self, lighting::{lights::{self, Light}, sky::{self, Lights}}, materials::{self, Seen, pictures::Textures, transmission::{self, Transparent}}},
};
use crate::image::Rgb;
use mr_core::{Access, Domain, ElementPart, Members, Extent, FnDecl, Io, MetaField, Out, Port, Ray, Read, TypePart, Write};

mr_core::node_type! {
    SunlitShading: "Shades a view's hits with materials, the sky's light and the world's lights, asking a ray query for shadows: ambient (the material times the side's light) plus, per light, direct (the material times its strength times max(0, n . toward) times the share of rays towards it across its extent meeting nothing); the sky on a miss.";
    takes {
        materials: materials::Value,
        hits: ray_query::laid::Value,
        view: camera_data::View,
        sky: sky::Lights,
        lights: lights::Value,
        camera: camera::Value,
        query: ray_query::Value,
    }
    may_take {
        pictures: materials::pictures::Value,
        levels: materials::levels::Value,
        transmission: transmission::Value,
    }
    gives { colour: field::Value<Rgb> }
    form: &[MetaField::IS_COMPARED],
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

/// What its rays go on through, at most `layers` surfaces each: `query` asked again behind each,
/// the light `list` lets through refined by the textures `pics`; none without `list` (transparency
/// off).
#[inline]
pub fn panes<'a, Q: ?Sized>(
    query: &'a Q, list: Option<&'a transmission::Value>, pics: Option<&'a Textures>, layers: u32,
) -> Option<Panes<'a, Q, impl Passes>> {
    let share = |list: &'a transmission::Value| move |h: &Hit<Full>| transmission::share(list, pics, h.material, || on(h));
    list.map(|list| Panes::new(query, layers, share(list)))
}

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
    pub fn panes(&self, layers: u32) -> Option<Panes<'a, Behind, impl Passes>> {
        self.behind.and_then(|(query, list)| panes(query, Some(list), self.seen.textures(), layers))
    }
}

/// Runs a node made with the features `f`: `shade(px, hit, ray, inputs)` per pixel (the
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
    let extent = io.extent;
    let w = extent[0] as usize;
    let at = |px: [u32; 2]| hits.get(px[1] as usize * w + px[0] as usize);
    let out = Field::from_fn(io, |px| Rgb(shade(px, &at(px), &cam.ray(px, extent), &inputs).0));
    io.put::<field::Value<Rgb>>(0, Arc::new(out));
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
