//! Shades a view's hits with materials, the sky's light and the world's lights, taking from another
//! node how much of each light is seen from a point (`edges::light_share`), and where they are asked
//! for how open the sky is there (`edges::sky_openness`) and the light arriving from other surfaces
//! (`edges::arriving_light`), so any technique finding one goes with any finding the others. Its definition: the hit point is the camera's ray for the pixel at
//! the hit's `t`, moved off the face along the hit's orientation (`sky::direct::point`); the ambient
//! term is the material's colour times the sky's light on the face's side; the direct term of each
//! light is the material's colour times the light's strength at the hit point times max(0, n .
//! toward) times the share of it seen from there, one number, or with coloured shadows one per
//! colour; a light whose strength at the hit point is fainter than the view's `faintest_light`
//! counts nothing (`lights::reaching`); the terms are summed; a miss shows the sky. All of it is read
//! with the feature lighting alone: without it a surface shows its material's colour as it is, a miss
//! black, as the shaders of `shading` show them, and nothing is asked of another node for its light. With occlusion the
//! ambient term is dimmed by how open the sky is at the hit point; with bounces the material's colour
//! times the light arriving there is added. As the first approximates the second, with both only the
//! bounces are done. With
//! transparency the camera's ray goes on through the surfaces letting light through, a query asked
//! again behind each, every surface met shaded so and weighted by the light let through before it
//! and held back by it. With media between surfaces too, the light from behind the first surface is
//! taken away and scattered in by the media it crosses on the way there, as another node says they
//! do (`edges::medium_stretch`); those before the first surface are not the shading's.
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
    medium_stretch::{self, Between, Gathered, Stretches, exact},
    ray_query::{self, Asked, Full, Held, Hit, RayQuery, Set, laid, bodies::{self, Walk, cells, stretches}, panes::{Lets, Met, Panes, Passes, Way, on}},
    sky_openness::{self, Openness},
    the_world::{self, lighting::{lights::{self, Light}, sky::{self, Lighted, Lights}}, materials::{self, Seen, levels, pictures, transmission::{self, Transparent}}},
};
use crate::featured::{BOUNCES, COLOURED_SHADOWS, LIGHTING, MEDIA, MEDIA_BETWEEN_SURFACES, MESH_TEXTURES, OCCLUSION, TRANSPARENCY};
use crate::image::Rgb;
use mr_core::{Access, Domain, Extent, FnDecl, Io, Members, MetaField, Out, Port, Ray, Read, Write};

mr_core::node_type! {
    LitShading: "Shades a view's hits with materials, the sky's light and the world's lights, the share of each light seen from a point taken from another node: ambient (the material times the side's light) plus, per light, direct (the material times its strength times max(0, n . toward) times its share), and where asked for the ambient dimmed by how open the sky is there and the light arriving from other surfaces, and through surfaces the media between them, each taken from another node; the sky on a miss; without lighting the material's colour as it is, black on a miss.";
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
        stretch: medium_stretch::Value,
        query: ray_query::Value,
        pictures: pictures::Value,
        levels: levels::Value,
        transmission: transmission::Value,
    }
    same { [hits, query] }
    gives { colour: field::Value<Rgb> }
    of { colour: [view] }
    cases { camera::EDGE }
    form: &[MetaField::IS_COMPARED],
}

/// The inputs of a component of this type, in this order: the hits (their orientation where lit,
/// textured or let through, what the read of pictures takes, `ray_query::seeing`, and with
/// transparency where the ray leaves what it hit), the view, the materials' colours, and only with
/// lighting the sky's light and the lights; the camera; only with lighting the shares (per colour
/// with coloured shadows), how open the sky is (with occlusion too) and the light arriving from
/// other surfaces (with bounces too); what the media do over a stretch (only with media between
/// surfaces; whether there are media the view says), the query (only with transparency, its hits holding their
/// orientation, where the ray leaves them and with textures on meshes their place in the texture map), the pictures' (`materials::seen_ports`) and the
/// light let through.
pub(crate) fn ports() -> Vec<Port> {
    let hits = [LIGHTING, pictures::TEXTURES, TRANSPARENCY].into_iter()
        .fold(field::parted::<ray_query::Hits>("hits"), |hits, with| hits.reads_with(ray_query::ORIENTATION, with))
        .reads_with(ray_query::EXIT, TRANSPARENCY);
    let query = ray_query::port("query").reads_with(ray_query::ORIENTATION, TRANSPARENCY).reads_with(ray_query::EXIT, TRANSPARENCY)
        .reads_with(ray_query::MAPPED, MESH_TEXTURES);
    let mine = [
        ray_query::seeing(hits),
        camera_data::port("view").reads(MEDIA.name),
        the_world::port("materials").reads("materials.colours"),
        sky::lit::port("sky").only_with(LIGHTING),
        lights::reading("lights").only_with(LIGHTING),
        camera::port("camera"),
        light_share::port("share").reads_with(COLOUR, COLOURED_SHADOWS).only_with(LIGHTING),
        sky_openness::port("openness").only_with(LIGHTING).only_with(OCCLUSION).optional(),
        arriving_light::port("arriving").only_with(LIGHTING).only_with(BOUNCES).optional(),
        medium_stretch::port("stretch").only_with(MEDIA_BETWEEN_SURFACES).optional(),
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
const STRETCH: usize = 9;
const QUERY: usize = 10;
const PICTURES: usize = 11;
const TRANSMISSION: usize = PICTURES + 2;

/// The function `colour` over the view's pixels, reading [`ports`], in `apis`.
pub(crate) fn function(apis: Vec<&'static str>) -> FnDecl {
    let at_any = [2, 3, 4].map(|input| (input, Access::AtAny));
    let called = [CAMERA, SHARE, OPENNESS, ARRIVING, STRETCH, QUERY].map(|input| (input, Access::Calls));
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
    list.map(|list| {
        let share = move |h: &Hit<Full>| transmission::share(list, pics, h.material, || on(h));
        Panes::new(query, layers, Lets { share, clear: |material| transmission::number(list, material) > 0.0 })
    })
}

/// How far a node of this type made with `k` and the features `f` follows the camera's ray behind
/// what lets light through (`camera_data::far`): only with transparency; without it it asks no
/// query, and 0.
pub fn far(k: &mr_core::Knobs, f: impl Members) -> f32 {
    if f.holds::<Transparent>() { camera_data::far(k) } else { 0.0 }
}

/// How far the media between surfaces are gathered by a node of this type made with `k` and the
/// features `f` (`bodies::far`): only where they hold them and its view asks for media.
pub fn media(k: &mr_core::Knobs, f: impl Members) -> Option<f32> {
    (f.holds::<Between>() && k.input_holds(1, MEDIA.name)).then(|| bodies::far(k))
}

/// The media behind the first surface a pixel's ray meets, for a shading going on through surfaces:
/// who says what they do, asked along `ray`, pixel `px`'s.
pub struct Behind<'a, M: ?Sized> {
    pub stretch: &'a M,
    pub ray: &'a Ray,
    pub px: [u32; 2],
    /// How far along it they are gathered.
    pub far: f32,
}

impl<M: Stretches + ?Sized> Behind<'_, M> {
    /// The light `gathered` up to a cell the ray came from (`walk`), farther by the media before the
    /// next it met, `way`.
    #[inline]
    pub fn on(&self, walk: &mut Walk, way: &Way, gathered: &mut Gathered) {
        walk.meets(way.gone, &way.h, |from, length, which| gathered.through(&self.stretch.seen(self.ray, from, length, which, self.px)));
    }

    /// The light `c` leaving surface `i` (from 1 on) of those `met` along the ray as it arrives at
    /// the one before it, for the references: through the stretches between them ([`stretches`]),
    /// the farthest first, each asked for its bounds rounded to f32 once, in f64.
    pub fn arrives(&self, met: &[Met], i: usize, c: [f64; 3]) -> [f64; 3] {
        let cells = cells(met.iter().flat_map(|m| m.crossed.iter().chain([&m.way])).map(|way| &way.h), self.far);
        let at = |i: usize| met[..=i].iter().map(|m| m.crossed.len() + 1).sum::<usize>() - 1;
        let between = stretches(&cells[at(i - 1)..at(i)], cells[at(i)].from);
        between.iter().rev().fold(c, |c, s| exact(self.stretch, self.ray, [s.from, s.to], s.which, self.px, c))
    }
}

/// The media behind the first surface along `ray`, pixel `px`'s, as `stretch` says they do: only
/// where it is given and the view asks for them, as far as `media` says ([`media()`]).
#[inline]
pub fn between<'a, M: Stretches + ?Sized>(stretch: Option<&'a M>, media: Option<f32>, ray: &'a Ray, px: [u32; 2]) -> Option<Behind<'a, M>> {
    stretch.zip(media).map(|(stretch, far)| Behind { stretch, ray, px, far })
}

/// What a surface is lit by, given only with lighting: the sky's light, the world's lights and what
/// is asked of other nodes at a hit: the shares of the lights, each colour's where `coloured`, and
/// where they are given how open the sky is and the light arriving from other surfaces.
pub struct Asks<'a, L: ?Sized, O: ?Sized, A: ?Sized> {
    pub sky: &'a Lights,
    pub lights: &'a [Light],
    pub share: &'a L,
    pub coloured: bool,
    pub openness: Option<&'a O>,
    pub arriving: Option<&'a A>,
}

impl<'a, L: ?Sized, O: ?Sized, A: ?Sized> Asks<'a, L, O, A> {
    /// Of the inputs existing only with lighting; none where they are not given.
    #[inline]
    pub fn of(
        sky: Option<&'a Lights>, lights: Option<&'a lights::Value>, share: Option<&'a L>, coloured: bool, openness: Option<&'a O>,
        arriving: Option<&'a A>,
    ) -> Option<Self> {
        Some(Asks { sky: sky?, lights: lights?, share: share?, coloured, openness, arriving })
    }
}

/// [`Asks`] of the dynamic forms.
pub type Dynamic<'a> = Asks<'a, dyn light_share::Native, dyn Openness + Send + Sync, dyn Arriving + Send + Sync>;

/// What a node of this type reads for a pixel besides its hit.
pub struct Inputs<'a> {
    pub list: &'a [materials::Material],
    /// Only with lighting.
    pub asks: Option<Dynamic<'a>>,
    /// The pictures as the node's features chose (`materials::Seen`).
    pub seen: Seen<'a>,
    /// The camera, and the size of the frame its rays are cast for.
    pub camera: &'a camera::Value,
    pub extent: [u32; 2],
    /// Only with transparency: the query asked behind a surface and the light the materials let
    /// through ([`Inputs::panes`]).
    behind: Option<(&'a Asked, &'a transmission::Value)>,
    /// What the media do over a stretch: only with media between surfaces.
    stretch: Option<&'a (dyn Stretches + Send + Sync)>,
}

impl<'a> Inputs<'a> {
    /// The media behind the first surface along `ray`, pixel `px`'s: only with media between
    /// surfaces, and where the view asks for them, as far as `media` says ([`media()`]).
    pub fn media<'r>(&'r self, media: Option<f32>, ray: &'r Ray, px: [u32; 2]) -> Option<Behind<'r, dyn Stretches + Send + Sync + 'a>> {
        between(self.stretch, media, ray, px)
    }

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
    let (list, cam): (&materials::Value, &camera::Value) = (io.input(2), io.input(CAMERA));
    let query = f.holds::<Transparent>().then(|| ray_query::input(io, QUERY));
    let behind = query.as_ref().map(|q| (q, io.input::<transmission::Value>(TRANSMISSION)));
    let asks = f.holds::<Lighted>().then(|| Asks {
        sky: io.input(3),
        lights: io.input::<lights::Value>(4),
        share: light_share::open(io.input(SHARE)),
        coloured: f.holds::<Coloured>(),
        openness: io.input_if::<sky_openness::Value>(OPENNESS).map(sky_openness::open),
        arriving: io.input_if::<arriving_light::Value>(ARRIVING).map(arriving_light::open),
    });
    let stretch = io.input_if::<medium_stretch::Value>(STRETCH).filter(|_| f.holds::<Between>()).map(medium_stretch::open);
    let extent = io.extent;
    let inputs = Inputs { list, asks, seen: Seen::read(io, &f, PICTURES), camera: cam, extent, behind, stretch };
    let w = extent[0] as usize;
    let at = |px: [u32; 2]| hits.get(px[1] as usize * w + px[0] as usize);
    let out = Field::from_fn(io, |px| shade(px, &at(px), &cam.ray(px, extent), &inputs));
    io.put::<field::Value<Rgb>>(0, Arc::new(out));
}

/// Front to back along the camera's ray: the colour `shade(hit, ray)` gives each surface met
/// (a miss too), each weighted by the share of light let through by the surfaces before
/// it and by the share it does not let through itself ([`Panes::share`]), the next found behind each
/// letting light through ([`Panes::each`]) as far as `far` along the ray ([`far()`]), until a
/// surface lets nothing through, the sky, or `panes.layers` surfaces were met; the light let
/// through the last of those is lost. With `media` what lies behind the first surface is seen
/// through the media between it and the first. Each step an f32 one ([`Gathered`]). Without `panes`
/// (transparency off): `shade(h, ray)` alone.
pub fn through<O: Members, I: Set, Q: RayQuery<I> + ?Sized, S: Passes, M: Stretches + ?Sized>(
    h: &Hit<O>, ray: &Ray, far: f32, panes: Option<&Panes<Q, S>>, media: Option<&Behind<M>>, shade: impl Fn(&Hit<Full>, &Ray) -> Rgb,
) -> Rgb {
    let way = Way::first(h.kept_in(Full::NONE), ray);
    let Some(panes) = panes else { return shade(&way.h, ray) };
    let (mut walk, mut light) = (media.map(|m| (m, Walk::behind(&way.h, m.far))), Gathered::EYE);
    let mut first = true;
    panes.each(way, |gone| far - gone, |way, surface| {
        if let Some((media, walk)) = walk.as_mut().filter(|_| !std::mem::take(&mut first)) {
            media.on(walk, way, &mut light);
        }
        if surface {
            light.surface(*shade(&way.h, &way.ray), panes.share(&way.h));
        }
        light.left != [0.0; 3]
    });
    Rgb(light.out)
}
