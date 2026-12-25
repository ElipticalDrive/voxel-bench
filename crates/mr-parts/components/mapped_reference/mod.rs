//! The reference of a mesh's query whose hits hold their place in the texture map, in `f64` from the
//! `f32` numbers the hit and the mesh hold: of a hit of weights w1, w2 on a triangle whose corners
//! have the coordinates a, b, c in its picture, `(1 - w1 - w2) a + w1 b + w2 c`, and how far they go
//! at most per unit of the world along it ([`triangles::reference::stretch`]). A triangle naming no
//! picture: a place showing none; a hit on no triangle states none.
mod known;

use crate::edges::{
    ray_query::{self, Finds, Hit, Mapped, Members, Weighed, Weights},
    triangles::{self, Coordinates, reference},
};
use crate::nodes::mapped_query;
use crate::spot::InPicture;
use mr_core::{Component, DynNode, Io, Ray};

/// The query of `inner`, over `mesh` (none without the feature).
struct Exact<Q> {
    inner: Q,
    mesh: Option<triangles::Value>,
}

/// The place in the texture map of a hit on `mesh` weighing its corners so.
fn placed(mesh: &triangles::Value, Weighed([w1, w2], id): Weighed) -> InPicture {
    let Some(k) = mapped_query::named(mesh, id) else { return InPicture::NONE };
    let held = mesh.part::<Coordinates>(k);
    if held.picture == 0 {
        return InPicture::PLAIN;
    }
    let at = held.at.map(|c| c.map(f64::from));
    let (w1, w2) = (f64::from(w1), f64::from(w2));
    let [a, b, c] = mesh[k].corners.map(|p| p.map(f64::from));
    InPicture {
        picture: held.picture + 1,
        at: [0, 1].map(|i| ((1.0 - w1 - w2) * at[0][i] + w1 * at[1][i] + w2 * at[2][i]) as f32),
        stretch: reference::stretch(reference::sub(b, a), reference::sub(c, a), at).map(|s| s as f32),
    }
}

impl<Q: Finds> Finds for Exact<Q> {
    fn find<S: Members>(&self, ray: &Ray, tmax: f32, none: S) -> Option<Hit<S>> {
        let Some(mesh) = self.mesh.as_ref().filter(|_| none.holds::<Mapped>()) else { return self.inner.find(ray, tmax, none) };
        let h = self.inner.find(ray, tmax, ray_query::with_weights(none))?;
        Some(h.kept_in(none).with::<Mapped>(|| placed(mesh, h.part::<Weights>())))
    }
}

/// Whether it is made with textures on meshes.
struct Node(bool);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let mesh = mapped_query::mesh(io, self.0);
        let inner = ray_query::input(io, 0);
        ray_query::put(io, 0, Exact { inner, mesh });
    }
}

pub type Is<'s> = crate::nodes::mapped_query::MappedQuery<'s>;

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: mapped_query::ports(),
        outputs: vec![mapped_query::query()],
        functions: vec![mapped_query::function(vec!["scalar"])],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: a mesh's query, each hit's place in the texture map weighed in f64 from what its triangle's corners hold.",
            mr_core::node_maker(|k| Box::new(Node(mapped_query::holds_corners(k)))),
        )
    })
}
