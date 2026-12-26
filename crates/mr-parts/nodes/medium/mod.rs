//! Sees a view's shaded colours through the world's media: per pixel, the colour some surface
//! technique gave, changed along the camera's ray from the eye to what it met by the media on the
//! way. What a medium does to the light over a stretch of the ray it takes from another node
//! (`edges::medium_stretch`), so any medium goes with any surface technique; what it says itself is
//! which stretches the ray crosses, found by asking the query again. Its output is a colour in the
//! form, as every shading's.
//!
//! Its components share their inputs ([`ports`]), their element function ([`function`]), how far a
//! ray is asked ([`TMAX`]) and how far the media reach along one meeting nothing ([`FAR`]).
use std::sync::Arc;

use crate::edges::{
    camera, camera_data,
    field::{self, Field},
    medium_stretch,
    ray_query::{self, Asked},
};
use crate::featured::MEDIA;
use crate::image::Rgb;
use mr_core::{Access, Domain, ElementPart, Extent, FnDecl, Io, Members, MetaField, Out, Port, Ray, Read, TypePart, Write};

mr_core::node_type! {
    Medium: "Sees a view's shaded colours through the world's media: the colour changed along the camera's ray up to what the query meets, by what another node says a medium does over a stretch of it.";
    takes {
        colour: field::Value<Rgb>,
        view: camera_data::View,
        camera: camera::Value,
        query: ray_query::Value,
    }
    may_take { stretch: medium_stretch::Value }
    gives { colour: field::Value<Rgb> }
    of { colour: [view] }
    form: &[MetaField::IS_COMPARED],
}

/// The inputs of [`ports`] called.
const CAMERA: usize = 2;
const QUERY: usize = 3;
const STRETCH: usize = 4;

/// The inputs of a component of this type, in this order: the shaded colours, the view, the camera,
/// the query and what the media do over a stretch, read only with the feature `media`: a view asking
/// it is refused where nobody gives them.
pub(crate) fn ports() -> Vec<Port> {
    vec![
        field::port::<Rgb>("colour"),
        camera_data::port("view"),
        camera::port("camera"),
        ray_query::port("query"),
        medium_stretch::port("stretch").only_with(MEDIA).optional(),
    ]
}

/// The output of a component of this type: what the colour given supports, it does too.
pub(crate) fn colour() -> Port {
    field::port::<Rgb>("colour").carries("colour")
}

/// The element function `through` of a component of this type, per pixel of the view, in `apis`.
pub(crate) fn function(apis: Vec<&'static str>) -> FnDecl {
    let called = [CAMERA, QUERY, STRETCH].map(|input| (input, Access::Calls));
    let reads = [(0, Access::AtOwn)].into_iter().chain(called);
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

/// How far the camera's rays are asked of the query.
pub(crate) const TMAX: f32 = 1000.0;
/// How far the media reach along a ray meeting nothing.
pub(crate) const FAR: f32 = 128.0;

/// What a node of this type asks for a pixel besides its colour and its ray.
pub struct Inputs<'a> {
    pub query: &'a Asked,
    pub stretch: &'a (dyn medium_stretch::Stretches + Send + Sync),
}

/// Runs a node made with the features `f`: per pixel `see(px, colour, ray, inputs)` (the ray the
/// camera's for the pixel) where the set holds [`Mediated`], else the colour as it is.
pub fn run(io: &mut Io, f: impl Members, see: impl Fn([u32; 2], Rgb, &Ray, &Inputs) -> Rgb) {
    let colours: field::Value<Rgb> = io.input::<field::Value<Rgb>>(0).clone();
    let extent = io.extent;
    let at = |px: [u32; 2]| colours.values[(px[1] * extent[0] + px[0]) as usize];
    let out = match io.input_if::<medium_stretch::Value>(STRETCH).filter(|_| f.holds::<Mediated>()) {
        Some(stretch) => {
            let cam: &camera::Value = io.input(CAMERA);
            let query = ray_query::input(io, QUERY);
            let inputs = Inputs { query: &query, stretch: medium_stretch::open(stretch) };
            Field::from_fn(io, |px| see(px, at(px), &cam.ray(px, extent), &inputs))
        }
        None => Field::from_fn(io, at),
    };
    io.put::<field::Value<Rgb>>(0, Arc::new(out));
}
