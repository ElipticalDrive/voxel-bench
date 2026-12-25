//! A mesh's ray query whose hits hold their place in the world's texture map (the hits' part
//! `mapped`): of a hit on a triangle the texture its corners name ([`triangles::Coordinates`]) and
//! their coordinates weighted by the hit's weights; any other hit as it is. Placed between a query
//! over triangles and what reads it, so a reader of a texture knows neither the mesh nor what was
//! hit, and any technique meeting triangles goes with it. Without the feature `mesh_textures` the
//! query as it is.
//!
//! Its components share their ports ([`ports`], [`query`]), their function ([`function`]) and how a
//! hit names its triangle ([`named`]).
use crate::edges::{camera_data, ray_query, triangles};
use crate::featured::MESH_TEXTURES;
use mr_core::{Access, Domain, FnDecl, Io, Knobs, MetaField, Out, Port, Read, Write};

mr_core::node_type! {
    MappedQuery: "A mesh's ray query whose hits hold their place in the texture map: of a hit on triangle (id - 1) mod n of the mesh of n, the texture its corners name and their coordinates weighted by the hit's weights; any other hit as it is.";
    takes { inner: ray_query::Value, view: camera_data::View }
    may_take { triangles: triangles::Value }
    same { [inner, triangles] }
    gives { query: ray_query::Value }
    form: &[MetaField::IS_COMPARED],
}

/// The inputs of a component of this type, in this order: the query, the triangles it is over
/// (only with textures on meshes) and the view, read for its request of the feature alone.
pub(crate) fn ports() -> Vec<Port> {
    vec![
        ray_query::over_triangles("inner").reads_with(ray_query::WEIGHTS, MESH_TEXTURES),
        triangles::port("triangles").reads_with(triangles::COORDINATES, MESH_TEXTURES).only_with(MESH_TEXTURES).optional(),
        camera_data::port("view"),
    ]
}

/// The output: the query, its hits holding their place in the texture map too.
pub(crate) fn query() -> Port {
    ray_query::port("query").carries("inner").gives(ray_query::MAPPED)
}

/// The function giving the output, in `apis`.
pub(crate) fn function(apis: Vec<&'static str>) -> FnDecl {
    FnDecl {
        reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::AtAny }],
        writes: vec![Write::Output { port: 0, how: Out::Callable }],
        apis,
        ..FnDecl::new("cast", Domain::Open)
    }
}

/// Whether a node made as `k` says is given what the mesh's corners hold: where it is made with
/// textures on meshes. Asked as the node is made, so code built together is given it.
pub(crate) fn holds_corners(k: &Knobs) -> bool {
    k.input_holds(1, triangles::COORDINATES)
}

/// The mesh on the inputs [`ports`] of a node made with textures on meshes where `textured`.
pub(crate) fn mesh(io: &Io, textured: bool) -> Option<triangles::Value> {
    if textured { io.input_if::<triangles::Value>(1).cloned() } else { None }
}

/// The triangle of `mesh` a hit of the id `id` is on ([`ray_query::Weights`]: over copies of a
/// mesh the triangles are listed copy by copy); none where it is on no triangle.
#[inline]
pub fn named(mesh: &triangles::Value, id: u32) -> Option<usize> {
    (id != 0 && !mesh.is_empty()).then(|| (id - 1) as usize % mesh.len())
}
