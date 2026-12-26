//! A mesh's ray query whose hits hold their place in the world's texture map (the hits' part
//! `mapped`): of a hit on a triangle the texture its corners name ([`triangles::Coordinates`]) and
//! their coordinates weighted by the hit's weights, and how far they go per unit of the world where
//! the mesh's copy hit is placed; any other hit as it is. Placed between a query
//! over triangles and what reads it, so a reader of a texture knows neither the mesh nor what was
//! hit, and any technique meeting triangles goes with it. Without the feature `mesh_textures` the
//! query as it is.
//!
//! Its components share their ports ([`ports`], [`query`]), their function ([`function`]) and how a
//! hit names its triangle and its copy ([`Mesh::hit`]).
use crate::edges::{camera_data, instances, ray_query, triangles};
use crate::featured::MESH_TEXTURES;
use instances::Instance;
use triangles::{Coordinates, Cornered, Triangle};
use mr_core::{Access, Domain, FnDecl, Io, Knobs, MetaField, Out, Port, Read, Write};

mr_core::node_type! {
    MappedQuery: "A mesh's ray query whose hits hold their place in the texture map: of a hit on triangle (id - 1) mod n of the mesh of n, the texture its corners name and their coordinates weighted by the hit's weights; any other hit as it is.";
    takes { inner: ray_query::Value, view: camera_data::View }
    may_take { triangles: triangles::Value, instances: instances::Value }
    same { [inner, triangles] }
    gives { query: ray_query::Value }
    of { query: [inner] }
    form: &[MetaField::IS_COMPARED],
}

/// The inputs of a component of this type, in this order: the query, the triangles it is over
/// and the instances placing its copies (both only with textures on meshes) and the view, read for
/// its request of the feature alone.
pub(crate) fn ports() -> Vec<Port> {
    vec![
        ray_query::port("inner").reads_with(ray_query::WEIGHTS, MESH_TEXTURES),
        triangles::port("triangles").reads_with(triangles::COORDINATES, MESH_TEXTURES).only_with(MESH_TEXTURES).optional(),
        instances::port("instances").only_with(MESH_TEXTURES).optional(),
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
        reads: [Access::Calls, Access::AtAny, Access::AtAny].into_iter().enumerate().map(|(input, how)| Read::Input { input, how }).collect(),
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

/// The mesh hits are on: its triangles and where instances place its copies, if they do.
pub struct Mesh {
    triangles: triangles::Value,
    copies: Option<instances::Value>,
}

/// The triangles and the instances on the inputs [`ports`] of a node made with textures on meshes
/// where `textured`.
pub(crate) fn mesh<'a>(io: &'a Io, textured: bool) -> (Option<&'a triangles::Value>, Option<&'a instances::Value>) {
    if textured { (io.input_if(1), io.input_if(2)) } else { (None, None) }
}

impl Mesh {
    #[inline]
    pub(crate) fn of(triangles: &triangles::Value, copies: Option<&instances::Value>) -> Mesh {
        Mesh { triangles: triangles.clone(), copies: copies.cloned() }
    }

    /// What the corners of the triangle a hit of the id `id` is on hold, and its two edges from the
    /// first corner as the instance of its copy turns and scales them, by `turned` (in place where
    /// none places it); none where it is on no triangle. Over copies of a mesh of n triangles the
    /// triangles are listed copy by copy ([`ray_query::Weights`]): the id less one is n times the
    /// copy plus the triangle.
    #[inline]
    pub(crate) fn hit<N: Copy>(&self, id: u32, edges: impl Fn(&Triangle) -> [[N; 3]; 2], turned: impl Fn(&Instance, [N; 3]) -> [N; 3]) -> Option<(Cornered, [[N; 3]; 2])> {
        let k = (id as usize).checked_sub(1)?;
        let n = self.triangles.len();
        let own = k.checked_rem(n)?;
        let held = self.triangles.part::<Coordinates>(own);
        let edges = edges(&self.triangles[own]);
        let by = self.copies.as_ref().and_then(|c| c.get(k / n));
        Some((held, by.map_or(edges, |i| edges.map(|e| turned(i, e)))))
    }
}
