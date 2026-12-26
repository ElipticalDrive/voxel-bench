//! Sees a view's shaded colours through the world's media: per pixel, the colour some surface
//! technique gave, changed along the camera's ray from the eye to what it met by the media on the
//! way. What a medium does to the light over a stretch of the ray it takes from another node
//! (`edges::medium_stretch`), so any medium goes with any surface technique; what it says itself is
//! which stretches the ray crosses (`ray_query::bodies`), found by asking the query again behind
//! every cell whose material lets light through, up to one that does not, the end of the media or a
//! number of cells. Where the view does not ask for transparency the first cell met ends it, and so
//! where it asks for media between surfaces: then the shading, whose hits its query is to meet too,
//! sees those behind the first surface itself. That a cell lets light through its material's number
//! says, whatever a texture holds back on a side. Its output is a colour in the form, as every
//! shading's.
//!
//! Its components share their inputs ([`ports`]), their element function ([`function`]), how a ray
//! is followed ([`Follows`], [`cells_knob`]).
use std::sync::Arc;

use crate::edges::{
    camera, camera_data,
    field::{self, Field},
    medium_stretch,
    ray_query::{self, Asked, Finds, Full, Hit, RayQuery, bodies, panes::from},
    the_world::{self, materials::transmission::{self, Transmission}},
};
use crate::featured::{MEDIA, MEDIA_BETWEEN_SURFACES, TRANSPARENCY};
use crate::image::Rgb;
use mr_core::{Access, Domain, ElementPart, Extent, FnDecl, Io, Members, MetaField, Out, Port, Ray, Read, TypePart, Write};

mr_core::node_type! {
    Medium: "Sees a view's shaded colours through the world's media: the colour changed along the camera's ray up to what the query meets, by what another node says a medium does over each stretch of it.";
    takes {
        colour: field::Value<Rgb>,
        view: camera_data::View,
        camera: camera::Value,
        query: ray_query::Value,
    }
    may_take { stretch: medium_stretch::Value, transmission: transmission::Value }
    gives { colour: field::Value<Rgb> }
    of { colour: [view] }
    cases { camera::EDGE }
    form: &[MetaField::IS_COMPARED],
}

/// The inputs of [`ports`] called.
const VIEW: usize = 1;
const CAMERA: usize = 2;
const QUERY: usize = 3;
const STRETCH: usize = 4;
const TRANSMISSION: usize = 5;

/// The inputs of a component of this type, in this order: the shaded colours, the view, the camera,
/// the query, and what the media do over a stretch and the light the materials let through, both
/// read only with the feature `media`: a view asking it is refused where nobody gives them. Whether
/// the view goes on through surfaces, and with media between them, it reads as the view says it:
/// what the colour given shows of either is its shading's to support.
pub(crate) fn ports() -> Vec<Port> {
    vec![
        field::port::<Rgb>("colour"),
        camera_data::port("view").reads(TRANSPARENCY.name).reads(MEDIA_BETWEEN_SURFACES.name),
        camera::port("camera"),
        ray_query::port("query").reads(ray_query::EXIT),
        medium_stretch::port("stretch").only_with(MEDIA).optional(),
        the_world::port("transmission").reads("materials.transmission").only_with(MEDIA).optional(),
    ]
}

/// The output of a component of this type: what the colour given supports, it does too.
pub(crate) fn colour() -> Port {
    field::port::<Rgb>("colour").carries("colour")
}

/// The element function `through` of a component of this type, per pixel of the view, in `apis`.
pub(crate) fn function(apis: Vec<&'static str>) -> FnDecl {
    let called = [CAMERA, QUERY, STRETCH].map(|input| (input, Access::Calls));
    let reads = [(0, Access::AtOwn)].into_iter().chain(called).chain([(TRANSMISSION, Access::AtAny)]);
    FnDecl {
        reads: reads.map(|(input, how)| Read::Input { input, how }).collect(),
        writes: vec![Write::Output { port: 0, how: Out::One }],
        apis,
        ..FnDecl::new("through", Domain::Grid(Extent { input: 1, shape: &camera_data::PIXELS }))
    }
}

/// [`MEDIA`] as a member of the set of features a node is made with (`crate::featured`).
pub struct Mediated;

impl ElementPart for Mediated {
    const PART: TypePart = crate::featured::part(MEDIA);
    type Value = ();
    const NONE: () = ();
}

/// The knob `cells` of a component of this type ([`Follows`]); its technique and its reference state
/// it alike.
pub(crate) fn cells_knob() -> mr_core::KnobDecl {
    mr_core::KnobDecl {
        name: "cells",
        default: Some(64.0),
        doc: "the most cells met along one ray, 1 or more (whole); behind the last of them no medium is seen",
        range: Some((1.0, 1024.0)),
        step: 1.0,
        spacing: mr_core::Spacing::Logarithmic,
        ..Default::default()
    }
}

/// How a node follows a ray through the cells letting light through: up to `cells` of them, as
/// `far` as media are gathered (`bodies::far`), and only where it goes `on` behind the first, the
/// view asking for transparency and not for media between surfaces.
#[derive(Clone, Copy)]
pub struct Follows {
    pub cells: u32,
    pub far: f32,
    on: bool,
}

impl Follows {
    /// As a node of this type made with `k` does.
    pub fn of(k: &mr_core::Knobs) -> Follows {
        let asks = |f: mr_core::Feature| k.input_holds(VIEW, f.name);
        Follows { cells: (k.get("cells") as u32).max(1), far: bodies::far(k), on: asks(TRANSPARENCY) && !asks(MEDIA_BETWEEN_SURFACES) }
    }

    /// What `ray` meets of `query` from `gone` along it on; a miss where that is nothing before the
    /// media end.
    #[inline]
    pub fn met<Q: Finds + ?Sized>(&self, query: &Q, ray: &Ray, gone: f32) -> Hit<Full> {
        let ahead = self.far - gone;
        let met = if ahead < 0.0 { None } else { RayQuery::<Full>::cast(query, &from(ray, gone), ahead) };
        met.unwrap_or(Hit::MISS)
    }

    /// Whether the ray goes on behind a cell of `material` (0: none, nothing met), of which `list`
    /// says how much light it lets through.
    #[inline]
    pub fn goes_on(&self, list: &[Transmission], material: u16) -> bool {
        self.on && transmission::number(list, material) > 0.0
    }
}

/// What a node of this type asks for a pixel besides its colour and its ray.
pub struct Inputs<'a> {
    pub query: &'a Asked,
    pub stretch: &'a (dyn medium_stretch::Stretches + Send + Sync),
    pub list: &'a [Transmission],
    /// The camera, and the size of the frame its rays are cast for.
    pub camera: &'a camera::Value,
    pub extent: [u32; 2],
}

/// Runs a node made with the features `f`: per pixel `see(px, colour, ray, inputs)` (the ray the
/// camera's for the pixel) where the set holds [`Mediated`], else the colour as it is.
pub fn run(io: &mut Io, f: impl Members, see: impl Fn([u32; 2], Rgb, &Ray, &Inputs) -> Rgb) {
    let colours: field::Value<Rgb> = io.input::<field::Value<Rgb>>(0).clone();
    let extent = io.extent;
    let at = |px: [u32; 2]| colours.values[(px[1] * extent[0] + px[0]) as usize];
    let given = io.input_if::<medium_stretch::Value>(STRETCH).zip(io.input_if::<transmission::Value>(TRANSMISSION));
    let out = match given.filter(|_| f.holds::<Mediated>()) {
        Some((stretch, list)) => {
            let cam: &camera::Value = io.input(CAMERA);
            let query = ray_query::input(io, QUERY);
            let inputs = Inputs { query: &query, stretch: medium_stretch::open(stretch), list, camera: cam, extent };
            Field::from_fn(io, |px| see(px, at(px), &cam.ray(px, extent), &inputs))
        }
        None => Field::from_fn(io, at),
    };
    io.put::<field::Value<Rgb>>(0, Arc::new(out));
}
