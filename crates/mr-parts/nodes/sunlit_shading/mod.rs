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
    ray_query::{self, Hit, Plain, RayQuery, Set},
    the_world::{self, lighting::{lights::{self, Light}, sky::{self, Lights}}, materials::{self, pictures::{self, Textures, Textured}}},
};
use crate::image::Rgb;
use mr_core::{Access, Domain, EdgeOf, Extent, FnDecl, Io, MetaField, NodeType, Out, Port, Ray, Read, Write};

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
            EdgeOf::of::<field::Value<ray_query::Hit>>(),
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
/// declaring `lights::WGSL`), `camera`, `query`, `pictures` (only with textures).
pub fn ports(hits: Port, sky: Port) -> Vec<Port> {
    vec![
        hits,
        camera_data::port("view"),
        the_world::port("materials").reads("materials.colours"),
        sky,
        lights::reading("lights"),
        camera::port("camera"),
        ray_query::port("query"),
        the_world::port("pictures").reads("materials.pictures").only_with(crate::featured::TEXTURES).optional(),
    ]
}

/// The hits a component of this type reads by default: their orientation, and their place
/// with textures.
pub fn hits() -> Port {
    field::parted::<ray_query::Hits>("hits").reads(ray_query::ORIENTATION).reads_with(ray_query::PLACE, pictures::TEXTURES)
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
            Read::Input { input: 7, how: Access::AtAny },
        ],
        writes: vec![Write::Output { port: 0, how: Out::One }],
        pure: true,
        apis,
        ..FnDecl::new("colour", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
    }
}

/// A light's share seen from `origin` by one shadow ray along `d`: 1 where it meets nothing
/// before the light ([`lights::reach`]), else 0.
#[inline]
pub fn shadow<I: Set, Q: RayQuery<I> + ?Sized>(query: &Q, origin: [f32; 3], light: &Light, d: [f32; 3]) -> f32 {
    if query.cast(&Ray { origin, dir: d }, lights::reach(light, origin)).is_none() { 1.0 } else { 0.0 }
}

/// What a node of this type reads for a pixel besides its hit.
pub struct Inputs<'a> {
    pub list: &'a [materials::Material],
    pub sky: Lights,
    pub lights: &'a [Light],
    pub query: &'a (dyn RayQuery<Plain> + Send + Sync),
    pub pics: Option<&'a Textures>,
}

/// Runs a node's rows with hits holding `S`, made with the features `F`: `shade(px, hit, ray,
/// inputs)` per pixel (the ray the camera's for the pixel), read from [`ports`], written to the
/// output `colour`.
pub fn run<S: Set, F: Set>(io: &mut Io, shade: impl Fn([u32; 2], &Hit<S>, &Ray, &Inputs) -> Rgb) {
    let hits: field::Value<Hit<S>> = io.input::<field::Value<Hit<S>>>(0).clone();
    let list: &materials::Value = io.input(2);
    let sky: Lights = *io.input::<Lights>(3);
    let lights: &lights::Value = io.input(4);
    let cam: &camera::Value = io.input(5);
    let query = ray_query::input::<Plain>(io, 6);
    let pics = mr_core::holds::<F, Textured>().then(|| &**io.input::<pictures::Value>(7));
    let inputs = Inputs { list, sky, lights, query: &*query, pics };
    let (extent, rows) = (io.extent, io.rows);
    let row = hits.rows(extent[0], rows);
    let w = extent[0] as usize;
    let at = |px: [u32; 2]| &row[(px[1] - rows[0]) as usize * w + px[0] as usize];
    let out = Field::from_fn(extent, rows, |px| shade(px, at(px), &cam.ray(px, extent), &inputs));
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
