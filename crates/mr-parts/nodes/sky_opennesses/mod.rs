//! How open the sky is at any point of a surface: the share of the sky's light on the surface's
//! side the surfaces near do not hide. Its definition: of rays leaving the point into the side the
//! surface looks to, a short way, the share meeting nothing; of a surface with no orientation, 1.
//!
//! Its components share their inputs ([`ports`]), their function's reads ([`function`]) and the run
//! ([`run`]).
use crate::edges::{camera_data, ray_query, sky_openness::{self, Openness}};
use mr_core::{Access, Domain, FnDecl, Io, MetaField, Out, Port, Read, Write};

mr_core::node_type! {
    SkyOpennesses: "How open the sky is at any point of a surface: of rays leaving it into the side the surface looks to, a short way, the share meeting nothing.";
    takes {
        view: camera_data::View,
        query: ray_query::Value,
    }
    gives { openness: sky_openness::Value }
    form: &[MetaField::IS_COMPARED],
}

/// The inputs of a component of this type, in this order.
pub(crate) fn ports() -> Vec<Port> {
    vec![camera_data::port("view"), ray_query::port("query")]
}

/// The input of the query of [`ports`].
const QUERY: usize = 1;

/// The open function `openness` of a component taking [`ports`], in `apis`: what it reads.
pub(crate) fn function(apis: Vec<&'static str>) -> FnDecl {
    FnDecl {
        reads: vec![Read::Input { input: QUERY, how: Access::Calls }],
        writes: vec![Write::Output { port: 0, how: Out::Callable }],
        apis,
        ..FnDecl::new("openness", Domain::Open)
    }
}

/// The run of a node: what `openness` (its element function) makes of the query of [`ports`],
/// handed over on output `port` as its dynamic form.
pub fn run<S: Openness + Send + Sync + 'static>(io: &mut Io, port: usize, openness: impl Fn(ray_query::Asked) -> S) {
    let query = ray_query::input(io, QUERY);
    sky_openness::put(io, port, openness(query));
}
