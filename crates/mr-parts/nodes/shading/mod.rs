//! Shades a view's hits with materials and lights. Its components share their first inputs
//! ([`ports`]), their function's reads ([`function`]), the run over a node's rows ([`run`]), the
//! surface's colour of a hit ([`surface`], seen with levels [`surface_seen`]) and the WGSL around their colour ([`wgsl!`]).
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
    the_world::{self, lighting::sky::{self, Lights}, materials::{self, levels::{self, Levels}, pictures::{self, Textures, Textured}}},
    ray_query::{self, Direction, Footprint, Hit, Orientation, Place, Set},
};
use crate::image::Rgb;
use mr_core::{
    Access, Members, EdgeOf, Extent, Domain, FnDecl, Io, MetaField, NodeType, Out, Port, Read, Vec3, Write,
};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Shades a view's hits with materials and lights.",
        inputs: vec![EdgeOf::of::<materials::Value>(), EdgeOf::of::<field::Value<ray_query::Hit>>(), EdgeOf::of::<camera_data::View>(), EdgeOf::of::<sky::Lights>()],
        outputs: vec![EdgeOf::of::<field::Value<Rgb>>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}

/// The inputs a component of this type reads first, in this order: `hits` (orientation where
/// lit or textured, the place where textured), `view`, `materials` (their colours), `lights`
/// (as the component reads them, only with lighting), `pictures` (only with textures). A
/// component with further inputs adds them after these.
pub(crate) fn ports(lights: Port) -> Vec<Port> {
    vec![
        field::parted::<ray_query::Hits>("hits")
            .reads_with(ray_query::ORIENTATION, sky::LIGHTING)
            .reads_with(ray_query::ORIENTATION, pictures::TEXTURES)
            .reads_with(ray_query::PLACE, pictures::TEXTURES),
        camera_data::port("view"),
        the_world::port("materials").reads("materials.colours"),
        lights.only_with(sky::LIGHTING),
        the_world::port("pictures").reads("materials.pictures").only_with(crate::featured::TEXTURES).optional(),
    ]
}

/// The function `colour` over the view's pixels, reading [`ports`], in `apis`.
pub fn function(apis: Vec<&'static str>) -> FnDecl {
    FnDecl {
        reads: vec![
            Read::Input { input: 0, how: Access::AtOwn },
            Read::Input { input: 2, how: Access::AtAny },
            Read::Input { input: 3, how: Access::AtAny },
            Read::Input { input: 4, how: Access::AtAny },
        ],
        writes: vec![Write::Output { port: 0, how: Out::One }],
        pure: true,
        apis,
        ..FnDecl::new("colour", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
    }
}

/// The colour of the surface hit: the texel at the place on the side hit where its material has
/// a picture there, else the material's colour.
#[inline]
pub(crate) fn surface<S: Set>(h: &Hit<S>, list: &[materials::Material], pics: Option<&Textures>) -> Vec3 {
    let at = || (ray_query::side(h.part::<Orientation>()), h.part::<Place>());
    pictures::surface(list, pics, h.material, at)
}

/// The colour of the surface hit seen with `mips`, the levels of `pics`: the texel of the level
/// the ray's footprint at the hit chooses (the hit's part [`Footprint`], zero width where not
/// held: level 0), the footprint in `f64` by its definition ([`levels::footprint64`]), level 0
/// the nearest texel; without textures or levels [`surface`].
#[inline]
pub(crate) fn surface_seen<S: Set>(
    h: &Hit<S>, list: &[materials::Material], pics: Option<&Textures>, mips: Option<&Levels>,
) -> Vec3 {
    match (pics, mips) {
        (Some(p), Some(l)) => {
            let n = h.part::<Orientation>();
            let d = h.part::<Direction>().map(f64::from);
            let cone = h.part::<Footprint>();
            let foot = |size| levels::footprint64(size, f64::from(h.t), d, n.map(f64::from), cone);
            l.texel(p, h.material, ray_query::side(n), h.part::<Place>(), foot).unwrap_or_else(|| materials::colour(list, h.material))
        }
        _ => surface(h, list, pics),
    }
}

/// Runs a node's rows with hits holding `S`, made with the features `features`: `shade(px, hit,
/// list, features, pictures)` per pixel, read from [`ports`], written to the output `colour`.
pub fn run<S: Set, F: Members>(
    io: &mut Io, features: F, shade: impl Fn([u32; 2], &Hit<S>, &[materials::Material], &F, Option<&Textures>) -> Rgb,
) {
    let hits: field::Value<Hit<S>> = io.input::<field::Value<Hit<S>>>(0).clone();
    let list: &materials::Value = io.input(2);
    let f = features.with::<sky::Lit>(|| *io.input::<Lights>(3));
    let pics = f.holds::<Textured>().then(|| &**io.input::<pictures::Value>(4));
    let (extent, rows) = (io.extent, io.rows);
    let row = hits.rows(extent[0], rows);
    let w = extent[0] as usize;
    let at = |px: [u32; 2]| &row[(px[1] - rows[0]) as usize * w + px[0] as usize];
    let out = Field::from_fn(extent, rows, |px| shade(px, at(px), list, &f, pics));
    io.put::<field::Value<Rgb>>(0, Arc::new(out));
}

/// The WGSL of a component of this type, for `concat!`: the texel code with textures, then
/// `sky::lit::colour_wgsl!(miss, then)`.
macro_rules! wgsl {
    ($miss:literal, $then:literal) => {
        concat!(
            "\n$with textures\n",
            $crate::edges::the_world::materials::pictures::texel_wgsl!(),
            "$end\n",
            $crate::edges::the_world::lighting::sky::lit::colour_wgsl!($miss, $then)
        )
    };
}
pub(crate) use wgsl;

