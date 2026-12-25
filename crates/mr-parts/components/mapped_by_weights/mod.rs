//! A mesh's query whose hits hold their place in the texture map, found from the weights the hit
//! holds: the corners' coordinates weighted by them ([`triangles::mapped`]) and how far they go at
//! most per unit of the world along the triangle ([`triangles::stretch`]), in `f32`, only where a
//! reader reads the place. The same in WGSL. Without the feature `mesh_textures` the query as it
//! is.
use crate::edges::{
    ray_query::{self, Finds, Hit, Mapped, Members, Weighed, Weights},
    triangles::{self, Coordinates, meet::sub},
};
use crate::nodes::mapped_query;
use crate::spot::InPicture;
use mr_core::{Component, DynNode, Io, Ray};

/// The query of `inner`, over `mesh` (none without the feature).
pub struct Mapping<Q> {
    inner: Q,
    mesh: Option<triangles::Value>,
}

/// The place in the texture map of a hit on `mesh` weighing its corners so.
#[inline]
fn placed(mesh: &triangles::Value, Weighed(w, id): Weighed) -> InPicture {
    let Some(k) = mapped_query::named(mesh, id) else { return InPicture::NONE };
    let held = mesh.part::<Coordinates>(k);
    if held.picture == 0 {
        return InPicture::PLAIN;
    }
    let [a, b, c] = mesh[k].corners;
    InPicture { picture: held.picture + 1, at: triangles::mapped(held.at, w), stretch: triangles::stretch(sub(b, a), sub(c, a), held.at) }
}

impl<Q: Finds> Finds for Mapping<Q> {
    #[inline]
    fn find<S: Members>(&self, ray: &Ray, tmax: f32, none: S) -> Option<Hit<S>> {
        match &self.mesh {
            Some(mesh) if none.holds::<Mapped>() => {
                let h = self.inner.find(ray, tmax, ray_query::with_weights(none))?;
                Some(h.kept_in(none).with::<Mapped>(|| placed(mesh, h.part::<Weights>())))
            }
            _ => self.inner.find(ray, tmax, none),
        }
    }
}

/// The same in WGSL.
const WGSL: &str = "
$with mesh_textures
// How far u and v each go at most per unit of the world along the triangle of edges e1 and e2,
// going up by d1 and d2 along them (triangles::stretch).
fn $self.stretch(e1: vec3<f32>, e2: vec3<f32>, d1: vec2<f32>, d2: vec2<f32>) -> vec2<f32> {
    let area = length(cross(e1, e2));
    if (area == 0.0) { return vec2<f32>(0.0); }
    return vec2<f32>(length(d1.x * e2 - d2.x * e1), length(d1.y * e2 - d2.y * e1)) / area;
}
$end
fn $self.query.cast(ray: Ray, tmax: f32) -> $type.query {
    let h = $inner.cast(ray, tmax);
    var out = $as.query.inner(h);
$with mesh_textures
$holds query.mapped
    if (h.id != 0u && $count.triangles != 0u) {
        let tri = $any.triangles((h.id - 1u) % $count.triangles);
        out.tex = tri.tex + 1u;
        if (tri.tex != 0u) {
            let a = vec2<f32>(tri.au, tri.av);
            let d1 = vec2<f32>(tri.bu, tri.bv) - a;
            let d2 = vec2<f32>(tri.cu, tri.cv) - a;
            let at = a + h.w1 * d1 + h.w2 * d2;
            let corner = vec3<f32>(tri.ax, tri.ay, tri.az);
            let s = $self.stretch(vec3<f32>(tri.bx, tri.by, tri.bz) - corner, vec3<f32>(tri.cx, tri.cy, tri.cz) - corner, d1, d2);
            out.tu = at.x;
            out.tv = at.y;
            out.su = s.x;
            out.sv = s.y;
        }
    }
$end
$end
    return out;
}
";

/// The node: the features it is made with, and whether it is given what the mesh's corners hold.
pub struct Node {
    features: mr_core::Chosen<holds::Features>,
    textured: bool,
}

/// Its query, for scalar code built together (`inner` compiled in where the build gives it as its
/// provider's own value) and its node's own `call` alike.
#[inline]
pub fn cast<Q: Finds, F: Members>(_: &Node, inner: Q, triangles: Option<&triangles::Value>, f: F) -> Mapping<Q> {
    Mapping { inner, mesh: if f.holds::<ray_query::MeshTextured>() { triangles.cloned() } else { None } }
}
crate::featured::featured!(cast<Q: Finds>(node: &Node, inner: Q, triangles: Option<&triangles::Value>) -> Mapping<Q>;
    [mesh_textures: ray_query::MeshTextured]; open);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let mesh = mapped_query::mesh(io, self.textured);
        let query = cast(self, ray_query::input(io, 0), mesh.as_ref(), self.features);
        ray_query::put(io, 0, query);
    }
}

pub type Is<'s> = crate::nodes::mapped_query::MappedQuery<'s>;

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: mapped_query::ports(),
        outputs: vec![mapped_query::query()],
        functions: vec![mapped_query::function(vec!["scalar", "wgsl"])],
        code: vec![("wgsl", WGSL), ("scalar", crate::featured::featured_code!("cast"; [mesh_textures]))],
        meta: &[("is", "technique")],
        // On the CPU the place's sum in f32 alone. On a GPU the query it asks rounds there too: the
        // distance by 2931 steps seen on NVIDIA, the place following its weights by 730.
        loss: mr_core::Loss::Rounding(&[("cpu", 10), ("gpu", 2931)]),
        ..Component::new(
            "A mesh's query, each hit's place in the texture map the coordinates its triangle's corners hold weighted by the hit's weights.",
            mr_core::node_maker(|k| Box::new(Node { features: mr_core::made_with::<holds::Features>(k), textured: mapped_query::holds_corners(k) })),
        )
    })
}
