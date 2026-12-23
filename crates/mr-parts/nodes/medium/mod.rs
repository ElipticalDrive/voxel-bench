//! Sees a view's shaded colours through the world's media: per pixel, the colour some surface
//! technique gave, changed along the camera's ray from the eye to what it met (the query asked
//! again for how far that is, the far distance on a miss) by the media the world's lighting
//! part describes, each lit by the world's lights and sky. Its output is a colour in the form,
//! as every shading's. So the media combine with any surface technique, written once in a
//! technique of this type; what the subtype `medium` says is how the light is taken away and
//! scattered in.
//!
//! Its components share their inputs ([`ports`]), their element function ([`function`]), how
//! far a pixel's ray reaches ([`length`]), the span of it a medium's box holds ([`span`], and in
//! f64 [`span_exact`]), what a reference may render of a medium ([`renders`]) and their scalar
//! run ([`run`]).
use std::sync::Arc;

use crate::edges::{
    camera, camera_data, field::{self, Field},
    ray_query::{self, Plain, RayQuery, Set},
    the_world::lighting::{lights::{self, Light}, media::{self, Medium}, sky},
};
use crate::image::Rgb;
use mr_core::{Access, Domain, EdgeOf, ElementPart, Members, Extent, FnDecl, Io, MetaField, NodeType, Out, Port, Ray, Read, TypePart, Write};

/// The subtype: how the light is taken away and scattered in.
const MEDIUM: MetaField = MetaField {
    name: "medium",
    doc: "How the light is taken away and scattered in; the values are those its references state, each its own.",
    subtype: true,
    ..MetaField::NONE
};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Sees a view's shaded colours through the world's media, lit by its lights and sky: the colour changed along the camera's ray up to what the query meets.",
        inputs: vec![
            EdgeOf::of::<field::Value<Rgb>>(),
            EdgeOf::of::<camera_data::View>(),
            EdgeOf::of::<sky::Lights>(),
            EdgeOf::of::<lights::Value>(),
            EdgeOf::shown::<media::Value>(media::CATEGORY),
            EdgeOf::of::<camera::Value>(),
            EdgeOf::of::<ray_query::Value>(),
        ],
        outputs: vec![EdgeOf::of::<field::Value<Rgb>>()],
        form: &[MetaField::IS_COMPARED, MEDIUM],
        ..Default::default()
    }
}

/// The inputs of a component of this type, in this order: `colour` (the shaded colours),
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

/// [`media::MEDIA`] as a member of the set of features a node is made with (`crate::featured`).
pub struct Mediated;

impl ElementPart for Mediated {
    const PART: TypePart = crate::featured::part(media::MEDIA);
    type Value = ();
    const NONE: () = ();
}

/// The element function of a component of this type, named `name`, per pixel of the view.
pub fn function(name: &'static str, apis: Vec<&'static str>) -> FnDecl {
    FnDecl {
        reads: vec![
            Read::Input { input: 0, how: Access::AtOwn },
            Read::Input { input: 3, how: Access::AtAny },
            Read::Input { input: 4, how: Access::Calls },
            Read::Input { input: 5, how: Access::Calls },
            Read::Input { input: 6, how: Access::AtAny },
        ],
        writes: vec![Write::Output { port: 0, how: Out::One }],
        pure: true,
        apis,
        ..FnDecl::new(name, Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
    }
}

/// The element function of a component that sees the colour towards the sky: [`function`]
/// reading the sky (input 2) where it reads the lights (input 3).
pub fn function_towards_sky(name: &'static str, apis: Vec<&'static str>) -> FnDecl {
    let mut f = function(name, apis);
    for r in &mut f.reads {
        if let Read::Input { input: 3, .. } = r {
            *r = Read::Input { input: 2, how: Access::AtAny };
        }
    }
    f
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
pub(crate) fn span(m: &Medium, ray: &Ray, length: f32) -> Option<(f32, f32)> {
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
pub fn span_exact(m: &Medium, ray: &Ray, length: f64) -> Option<(f64, f64)> {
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
/// (`Medium::depth_exact`).
pub fn renders(m: &Medium) -> bool {
    let none = Medium::everywhere(0.0);
    (m.emission, m.anisotropy, m.ior) == (none.emission, none.anisotropy, none.ior)
}

/// What a node of this type reads for a pixel besides its colour and its ray.
pub struct Inputs<'a> {
    /// The sky's light (the input `sky`; black where the function does not read it).
    pub sky: [f32; 3],
    pub lights: &'a [Light],
    pub media: &'a [Medium],
    pub query: &'a (dyn RayQuery<Plain> + Send + Sync),
}

/// Runs a node's rows made with the features `f`: per pixel `see(colour, ray, inputs)` (the ray
/// the camera's for the pixel) where the set holds [`Mediated`], else the colour as it is.
pub fn run(io: &mut Io, f: impl Members, see: impl Fn(Rgb, &Ray, &Inputs) -> Rgb) {
    let colours: field::Value<Rgb> = io.input::<field::Value<Rgb>>(0).clone();
    let (extent, rows) = (io.extent, io.rows);
    let row = colours.rows(extent[0], rows);
    let w = extent[0] as usize;
    let at = |px: [u32; 2]| row[(px[1] - rows[0]) as usize * w + px[0] as usize];
    let out = if f.holds::<Mediated>() {
        // Each read only by the components whose function reads it (fog the sky, light
        // shafts the lights): nothing where it is not.
        let sky = io.input_if::<sky::Lights>(2).map_or([0.0; 3], |l| l.sky);
        let ls: &[Light] = io.input_if::<lights::Value>(3).map_or(&[], |l| &l[..]);
        let ms: &media::Value = io.input(6);
        let cam: &camera::Value = io.input(4);
        let query = ray_query::input::<Plain>(io, 5);
        let inputs = Inputs { sky, lights: ls, media: ms, query: &*query };
        Field::from_fn(extent, rows, |px| see(at(px), &cam.ray(px, extent), &inputs))
    } else {
        Field::from_fn(extent, rows, at)
    };
    io.put::<field::Value<Rgb>>(0, Arc::new(out));
}
