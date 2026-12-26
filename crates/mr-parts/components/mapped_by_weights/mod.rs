//! A mesh's query whose hits hold their place in the texture map, found from the weights the hit
//! holds: the corners' coordinates weighted by them ([`triangles::mapped`]) and how far they go at
//! most per unit of the world along the triangle ([`triangles::stretch`]) as the instance of its
//! copy, where one does, turns and scales its edges, in `f32`, only where a reader reads the place.
//! The same in WGSL. Without the feature `mesh_textures` the query as it
//! is.
use crate::edges::{
    instances::{self, Instance},
    ray_query::{self, Finds, Hit, Mapped, Members, Weighed, Weights},
    triangles::{self, meet::sub},
};
use crate::nodes::mapped_query::{self, Mesh};
use crate::spot::InPicture;
use mr_core::{Component, DynNode, Io, Ray};

/// The query of `inner`, over `mesh` (none without the feature).
pub struct Mapping<Q> {
    inner: Q,
    mesh: Option<Mesh>,
}

/// The place in the texture map of a hit on `mesh` weighing its corners so.
#[inline]
fn placed(mesh: &Mesh, Weighed(w, id): Weighed) -> InPicture {
    let edges = |t: &triangles::Triangle| [sub(t.corners[1], t.corners[0]), sub(t.corners[2], t.corners[0])];
    let turned = |i: &Instance, e: [f32; 3]| i.m.map(|[x, y, z, _]| x * e[0] + y * e[1] + z * e[2]);
    let Some((held, [e1, e2])) = mesh.hit(id, edges, turned) else { return InPicture::NONE };
    if held.picture == 0 {
        return InPicture::PLAIN;
    }
    InPicture { picture: held.picture + 1, at: triangles::mapped(held.at, w), stretch: triangles::stretch(e1, e2, held.at) }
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
// a - b of two products, 0 where they round to the same number: a device may fuse one of them into
// the difference, which then is what rounding took of it, and edges on one line had an area.
fn $self.apart(a: f32, b: f32) -> f32 { return select(a - b, 0.0, bitcast<u32>(a) == bitcast<u32>(b)); }
// How far u and v each go at most per unit of the world along the triangle of edges e1 and e2,
// going up by d1 and d2 along them (triangles::stretch).
fn $self.stretch(e1: vec3<f32>, e2: vec3<f32>, d1: vec2<f32>, d2: vec2<f32>) -> vec2<f32> {
    let x = $self.apart(e1.y * e2.z, e1.z * e2.y);
    let y = $self.apart(e1.z * e2.x, e1.x * e2.z);
    let z = $self.apart(e1.x * e2.y, e1.y * e2.x);
    let area = length(vec3<f32>(x, y, z));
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
            var e1 = vec3<f32>(tri.bx, tri.by, tri.bz) - corner;
            var e2 = vec3<f32>(tri.cx, tri.cy, tri.cz) - corner;
            let copy = (h.id - 1u) / $count.triangles;
            if (copy < $count.instances) {
                let i = $any.instances(copy);
                let x = vec3<f32>(i.m00, i.m10, i.m20);
                let y = vec3<f32>(i.m01, i.m11, i.m21);
                let z = vec3<f32>(i.m02, i.m12, i.m22);
                e1 = e1.x * x + e1.y * y + e1.z * z;
                e2 = e2.x * x + e2.y * y + e2.z * z;
            }
            let s = $self.stretch(e1, e2, d1, d2);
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
pub fn cast<Q: Finds, F: Members>(
    _: &Node, inner: Q, triangles: Option<&triangles::Value>, instances: Option<&instances::Value>, f: F,
) -> Mapping<Q> {
    let triangles = if f.holds::<ray_query::MeshTextured>() { triangles } else { None };
    Mapping { inner, mesh: triangles.map(|t| Mesh::of(t, instances)) }
}
crate::featured::featured!(cast<Q: Finds>(node: &Node, inner: Q, triangles: Option<&triangles::Value>,
    instances: Option<&instances::Value>) -> Mapping<Q>;
    [mesh_textures: ray_query::MeshTextured]; open);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let (triangles, instances) = mapped_query::mesh(io, self.textured);
        let query = cast(self, ray_query::input(io, 0), triangles, instances, self.features);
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
            "A mesh's query, each hit's place in the texture map the coordinates its triangle's corners hold weighted by the hit's weights, going as far per unit of the world as the triangle does where its copy is placed.",
            mr_core::node_maker(|k| Box::new(Node { features: mr_core::made_with::<holds::Features>(k), textured: mapped_query::holds_corners(k) })),
        )
    })
}
