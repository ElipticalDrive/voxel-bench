//! Shades a view's hits with materials, the sky's light and the world's lights, taking from another
//! node how much of each light is seen from a point (`edges::light_share`), and where they are asked
//! for how open the sky is there (`edges::sky_openness`) and the light arriving from other surfaces
//! (`edges::arriving_light`), so any technique finding one goes with any finding the others. Its definition: the hit point is the camera's ray for the pixel at
//! the hit's `t`, moved off the face along the hit's orientation (`sky::sun::point`); the ambient
//! term is the material's colour times the sky's light on the face's side; the direct term of each
//! light is the material's colour times the light's strength at the hit point times max(0, n .
//! toward) times the share of it seen from there, one number, or with coloured shadows one per
//! colour; a light whose strength at the hit point is fainter than the view's `faintest_light`
//! counts nothing (`lights::reaching`); the terms are summed; a miss shows the sky. With occlusion the
//! ambient term is dimmed by how open the sky is at the hit point; with bounces the material's colour
//! times the light arriving there is added. As the first approximates the second, with both only the
//! bounces are done. With
//! transparency the camera's ray goes on through the surfaces letting light through, a query asked
//! again behind each, every surface met shaded so and weighted by the light let through before it
//! and held back by it.
//!
//! Its components share their inputs ([`ports`]), their function's reads ([`function`]), the run
//! ([`run`]), what they ask of other nodes at a hit ([`Asks`]) and the way through the surfaces
//! ([`through`], through what [`panes`] says; the references' way, `ray_query::panes::through`).
use std::sync::Arc;

use crate::edges::{
    arriving_light::{self, Arriving},
    camera::{self, Camera},
    camera_data,
    field::{self, Field},
    light_share::{self, COLOUR, Coloured},
    ray_query::{self, Asked, Full, Held, Hit, RayQuery, Set, laid, panes::{BEHIND, Panes, Passes, from, leaving, on}},
    sky_openness::{self, Openness},
    the_world::{self, lighting::{lights::{self, Light}, sky::{self, Lights}}, materials::{self, Seen, levels, pictures, transmission::{self, Transparent}}},
};
use crate::featured::{BOUNCES, COLOURED_SHADOWS, MESH_TEXTURES, OCCLUSION, TRANSPARENCY};
use crate::image::Rgb;
use mr_core::{Access, Domain, Extent, FnDecl, Io, Members, MetaField, Out, Port, Ray, Read, Write};

mr_core::node_type! {
    LitShading: "Shades a view's hits with materials, the sky's light and the world's lights, the share of each light seen from a point taken from another node: ambient (the material times the side's light) plus, per light, direct (the material times its strength times max(0, n . toward) times its share), and where asked for the ambient dimmed by how open the sky is there and the light arriving from other surfaces, each taken from another node; the sky on a miss.";
    takes {
        hits: laid::Value,
        view: camera_data::View,
        materials: materials::Value,
        sky: sky::Lights,
        lights: lights::Value,
        camera: camera::Value,
        share: light_share::Value,
    }
    may_take {
        openness: sky_openness::Value,
        arriving: arriving_light::Value,
        query: ray_query::Value,
        pictures: pictures::Value,
        levels: levels::Value,
        transmission: transmission::Value,
    }
    same { [hits, query] }
    gives { colour: field::Value<Rgb> }
    of { colour: [view] }
    form: &[MetaField::IS_COMPARED],
}

/// The inputs of a component of this type, in this order: the hits (their orientation, what the
/// read of pictures takes, `ray_query::seeing`, and with transparency where the ray leaves what it
/// hit), the view, the materials' colours, the sky's light (it lights always), the lights, the
/// camera, the shares (per colour with coloured shadows), how open the sky is (only with
/// occlusion), the light arriving from other surfaces (only with bounces), the query (only with transparency, its hits holding their
/// orientation, where the ray leaves them and with textures on meshes their place in the texture map), the pictures' (`materials::seen_ports`) and the
/// light let through.
pub(crate) fn ports() -> Vec<Port> {
    let hits = field::parted::<ray_query::Hits>("hits").reads(ray_query::ORIENTATION).reads_with(ray_query::EXIT, TRANSPARENCY);
    let query = ray_query::port("query").reads_with(ray_query::ORIENTATION, TRANSPARENCY).reads_with(ray_query::EXIT, TRANSPARENCY)
        .reads_with(ray_query::MAPPED, MESH_TEXTURES);
    let mine = [
        ray_query::seeing(hits),
        camera_data::port("view"),
        the_world::port("materials").reads("materials.colours"),
        sky::lit::always("sky"),
        lights::reading("lights"),
        camera::port("camera"),
        light_share::port("share").reads_with(COLOUR, COLOURED_SHADOWS),
        sky_openness::port("openness").only_with(OCCLUSION).optional(),
        arriving_light::port("arriving").only_with(BOUNCES).optional(),
        query.only_with(TRANSPARENCY).optional(),
    ];
    mine.into_iter().chain(materials::seen_ports()).chain([transmission::reading("transmission")]).collect()
}

/// The output of a component of this type: what its shares support (a light's extent, say), its
/// colour does too.
pub(crate) fn colour() -> Port {
    field::port::<Rgb>("colour").carries("share")
}

/// The inputs of [`ports`] called, and the first of the pictures'.
const CAMERA: usize = 5;
const SHARE: usize = 6;
const OPENNESS: usize = 7;
const ARRIVING: usize = 8;
const QUERY: usize = 9;
const PICTURES: usize = 10;
const TRANSMISSION: usize = PICTURES + 2;

/// The function `colour` over the view's pixels, reading [`ports`], in `apis`.
pub(crate) fn function(apis: Vec<&'static str>) -> FnDecl {
    let at_any = [2, 3, 4].map(|input| (input, Access::AtAny));
    let called = [CAMERA, SHARE, OPENNESS, ARRIVING, QUERY].map(|input| (input, Access::Calls));
    let own = [(0, Access::AtOwn)].into_iter().chain(at_any).chain(called).map(|(input, how)| Read::Input { input, how });
    FnDecl {
        reads: own.chain(materials::seen_reads(PICTURES)).chain([Read::Input { input: TRANSMISSION, how: Access::AtAny }]).collect(),
        writes: vec![Write::Output { port: 0, how: Out::One }],
        apis,
        ..FnDecl::new("colour", Domain::Grid(Extent { input: 1, shape: &camera_data::PIXELS }))
    }
}

/// What the camera's rays go on through, at most `layers` surfaces each: `query` asked again behind
/// each, the light `list` lets through refined by the textures `pics`; none without `list`
/// (transparency off).
#[inline]
pub fn panes<'a, Q: ?Sized>(
    query: &'a Q, list: Option<&'a transmission::Value>, pics: Option<pictures::Shown<'a>>, layers: u32,
) -> Option<Panes<'a, Q, impl Passes>> {
    let share = |list: &'a transmission::Value| move |h: &Hit<Full>| transmission::share(list, pics, h.material, || on(h));
    list.map(|list| Panes::new(query, layers, share(list)))
}

/// What a shading asks of other nodes at a hit: the shares of the lights, each colour's where
/// `coloured`, and where they are given how open the sky is and the light arriving from other
/// surfaces.
pub struct Asks<'a, L: ?Sized, O: ?Sized, A: ?Sized> {
    pub share: &'a L,
    pub coloured: bool,
    pub openness: Option<&'a O>,
    pub arriving: Option<&'a A>,
}

/// [`Asks`] of the dynamic forms.
pub type Dynamic<'a> = Asks<'a, dyn light_share::Native, dyn Openness + Send + Sync, dyn Arriving + Send + Sync>;

/// What a node of this type reads for a pixel besides its hit.
pub struct Inputs<'a> {
    pub list: &'a [materials::Material],
    pub sky: Lights,
    pub lights: &'a [Light],
    pub asks: Dynamic<'a>,
    /// The pictures as the node's features chose (`materials::Seen`).
    pub seen: Seen<'a>,
    /// Only with transparency: the query asked behind a surface and the light the materials let
    /// through ([`Inputs::panes`]).
    behind: Option<(&'a Asked, &'a transmission::Value)>,
}

impl<'a> Inputs<'a> {
    /// What its camera's rays go on through, at most `layers` surfaces each: only with transparency.
    pub fn panes(&self, layers: u32) -> Option<Panes<'a, Asked, impl Passes>> {
        self.behind.and_then(|(query, list)| panes(query, Some(list), self.seen.textures(), layers))
    }
}

/// Runs a node made with the features `f`: `shade(px, hit, ray, inputs)` per pixel (the hit holding
/// what its field holds, the ray the camera's for the pixel), read from [`ports`], written to the
/// output `colour`.
pub fn run(io: &mut Io, f: impl Members, shade: impl Fn([u32; 2], &Hit<Held>, &Ray, &Inputs) -> Rgb) {
    let hits: laid::Value = io.input::<laid::Value>(0).clone();
    let (list, sky, lights): (&materials::Value, Lights, &lights::Value) = (io.input(2), *io.input::<Lights>(3), io.input(4));
    let (cam, share): (&camera::Value, &light_share::Value) = (io.input(CAMERA), io.input(SHARE));
    let query = f.holds::<Transparent>().then(|| ray_query::input(io, QUERY));
    let behind = query.as_ref().map(|q| (q, io.input::<transmission::Value>(TRANSMISSION)));
    let asks = Asks {
        share: light_share::open(share),
        coloured: f.holds::<Coloured>(),
        openness: io.input_if::<sky_openness::Value>(OPENNESS).map(sky_openness::open),
        arriving: io.input_if::<arriving_light::Value>(ARRIVING).map(arriving_light::open),
    };
    let inputs = Inputs { list, sky, lights, asks, seen: Seen::read(io, &f, PICTURES), behind };
    let extent = io.extent;
    let w = extent[0] as usize;
    let at = |px: [u32; 2]| hits.get(px[1] as usize * w + px[0] as usize);
    let out = Field::from_fn(io, |px| shade(px, &at(px), &cam.ray(px, extent), &inputs));
    io.put::<field::Value<Rgb>>(0, Arc::new(out));
}

/// Front to back along the camera's ray: the colour `shade(hit, ray)` gives each surface met
/// (the sky on a miss), each weighted by the share of light let through by the surfaces before
/// it and by the share it does not let through itself ([`Panes::share`]), the query of `panes`
/// asked again from just past each surface letting light through ([`leaving`]), until a surface
/// lets nothing through, the sky, or `panes.layers` surfaces were met; the light let through the
/// last of those is lost. Each step an f32 one. Without `panes` (transparency off):
/// `shade(h, ray)` alone.
pub fn through<O: Members, I: Set, Q: RayQuery<I> + ?Sized, S: Passes>(
    h: &Hit<O>, ray: &Ray, panes: Option<&Panes<Q, S>>, shade: impl Fn(&Hit<Full>, &Ray) -> Rgb,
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
