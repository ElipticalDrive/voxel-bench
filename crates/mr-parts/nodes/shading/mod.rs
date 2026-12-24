//! Shades a view's hits with materials and lights. Its components share their first inputs
//! ([`ports`]), their function's reads ([`function`]), the run over a node's rows ([`run`]), the
//! WGSL around their colour ([`wgsl!`]) and, with the shaders of `sunlit_shading`, what they read
//! of pictures and how (`materials::Seen`).
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
    the_world::{self, lighting::sky::{self, Lights}, materials::{self, Seen, pictures}},
    ray_query::{self, Held, Hit, laid},
};
use crate::image::Rgb;
use mr_core::{
    Access, Members, EdgeOf, Extent, Domain, FnDecl, Io, MetaField, NodeType, Out, Port, Read, Write,
};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Shades a view's hits with materials and lights.",
        inputs: vec![EdgeOf::of::<materials::Value>(), EdgeOf::of::<ray_query::laid::Value>(), EdgeOf::of::<camera_data::View>(), EdgeOf::of::<sky::Lights>()],
        outputs: vec![EdgeOf::of::<field::Value<Rgb>>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}

/// The inputs a component of this type reads first, in this order: `hits` (orientation where
/// lit or textured, and what a read of pictures takes, `ray_query::seeing`), `view`, `materials`
/// (their colours), `lights` (as the component reads them, only with lighting), then the
/// pictures' (`materials::seen_ports`). A component with further inputs adds them after these.
pub(crate) fn ports(lights: Port) -> Vec<Port> {
    let hits = field::parted::<ray_query::Hits>("hits")
        .reads_with(ray_query::ORIENTATION, sky::LIGHTING)
        .reads_with(ray_query::ORIENTATION, pictures::TEXTURES);
    let mine = [ray_query::seeing(hits), camera_data::port("view"), the_world::port("materials").reads("materials.colours"), lights.only_with(sky::LIGHTING)];
    mine.into_iter().chain(materials::seen_ports()).collect()
}

/// The input of the first of the pictures' ports.
const PICTURES: usize = 4;

/// The function `colour` over the view's pixels, reading [`ports`], in `apis`.
pub fn function(apis: Vec<&'static str>) -> FnDecl {
    FnDecl {
        reads: vec![
            Read::Input { input: 0, how: Access::AtOwn },
            Read::Input { input: 2, how: Access::AtAny },
            Read::Input { input: 3, how: Access::AtAny },
        ]
        .into_iter()
        .chain(materials::seen_reads(PICTURES))
        .collect(),
        writes: vec![Write::Output { port: 0, how: Out::One }],
        pure: true,
        apis,
        ..FnDecl::new("colour", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
    }
}

/// Runs a node's rows, made with the features `features`: `shade(px, hit, list, features,
/// seen)` per pixel (the hit holding what its field holds, `seen` the pictures as the features
/// chose), read from [`ports`], written to the output `colour`.
pub fn run<F: Members>(
    io: &mut Io, features: F, shade: impl Fn([u32; 2], &Hit<Held>, &[materials::Material], &F, Seen) -> Rgb,
) {
    let hits: laid::Value = io.input::<laid::Value>(0).clone();
    let list: &materials::Value = io.input(2);
    let f = features.with::<sky::Lit>(|| *io.input::<Lights>(3));
    let seen = Seen::read(io, &f, PICTURES);
    let (extent, rows) = (io.extent, io.rows);
    let w = extent[0] as usize;
    let at = |px: [u32; 2]| hits.get(px[1] as usize * w + px[0] as usize);
    let out = Field::from_fn(extent, rows, |px| shade(px, &at(px), list, &f, seen));
    io.put::<field::Value<Rgb>>(0, Arc::new(out));
}

/// The WGSL of a component of this type, for `concat!`: the read of pictures
/// (`materials::seen_wgsl!`), then `sky::lit::colour_wgsl!(miss, then)`.
macro_rules! wgsl {
    ($miss:literal, $then:literal) => {
        concat!(
            $crate::edges::the_world::materials::seen_wgsl!("hits"),
            $crate::edges::the_world::lighting::sky::lit::colour_wgsl!($miss, $then)
        )
    };
}
pub(crate) use wgsl;

