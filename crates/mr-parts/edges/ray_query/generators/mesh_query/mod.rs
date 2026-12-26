//! The reference query over triangles: each triangle in turn, in `f64`, its plane met where the
//! ray's distance to it along the plane's normal runs out, the point kept if the ray passes on
//! the inner side of all three edges (decided exactly, [`triangles::sides`]); the nearest
//! kept. Slow by design and simple enough to trust.
//! It covers its type's corner cases ([`triangles_query::EDGE`], [`reference::OVERLAP`],
//! [`reference::PLANE`], [`triangles_query::START`]) by knobs of their names; of the answers a free
//! case allows it gives the one of knob `rank`.
//! As the reference it may be given instances: it then tries each triangle of each copy, placed as
//! it is reached ([`instances::each`]). The generator takes none.
mod known;
#[cfg(test)]
mod mixed;

use crate::edges::{
    instances,
    ray_query::{self, Finds, Hit, Members},
    triangles::{self, Triangle, reference::{self, Rules}},
};
use crate::nodes::triangles_query;
use mr_core::{Access, Case, Component, Covers, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Write};

pub struct Mesh {
    triangles: triangles::Value,
    /// Its copies' placings; none: the mesh once, in place.
    instances: Option<instances::Value>,
    rules: Rules,
}

impl Finds for Mesh {
    fn find<O: Members>(&self, ray: &Ray, tmax: f32, none: O) -> Option<Hit<O>> {
        let (o, d) = (ray.origin.map(f64::from), ray.dir.map(f64::from));
        let hit = |t, n, facing, i, tri: &Triangle| {
            let hit = Hit::of(none, t as f32, ray_query::cell_behind64(o, d, t, reference::into(n, facing)), tri.material);
            hit.orientation(|| triangles::orientation(n, facing))
                .with::<ray_query::Weights>(|| reference::weights_of(tri, i, o, d, t).into())
                .with::<ray_query::Exit>(|| t as f32)
        };
        let copies = self.instances.as_ref().map(|i| &i[..]);
        let set = instances::each(&self.triangles, copies, |i, t| t.moved(|p| instances::placed(i, p)));
        reference::nearest(set, ray, f64::from(tmax), &self.rules, hit, ray_query::allow_all)
    }
}

/// Its query, for scalar code built together and its node's own `call` alike.
#[inline]
pub fn query(node: &Node, triangles: &triangles::Value) -> Mesh {
    of_copies::query(node, triangles, None)
}

/// The query of the one given instances.
pub mod of_copies {
    use super::{Mesh, Node, instances, triangles};

    /// As [`super::query`], over the mesh's copies where `instances` places some.
    #[inline]
    pub fn query(node: &Node, triangles: &triangles::Value, instances: Option<&instances::Value>) -> Mesh {
        if let Some(why) = instances.and_then(|i| instances::unnamed(i.len(), triangles.len(), 1 << 32)) {
            mr_core::refuse(why);
        }
        Mesh { triangles: triangles.clone(), instances: instances.cloned(), rules: node.rules }
    }
}

pub struct Node {
    /// How corner cases are decided.
    rules: Rules,
    /// Whether it may be given instances.
    placing: bool,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let tris = &triangles::input(io, 0);
        let copies = if self.placing { io.input_if::<instances::Value>(1).cloned() } else { None };
        ray_query::put(io, 0, of_copies::query(self, tris, copies.as_ref()));
    }
}

/// The reference, as the component of its node type declares it: taking instances too.
pub fn reference() -> Component {
    Component {
        inputs: vec![triangles::port("triangles"), instances::port("instances").optional()],
        code: vec![("scalar", concat!(module_path!(), "::of_copies::{query}"))],
        known: mr_core::known_maker(known::of_copies),
        ..declared(true)
    }
}

/// The cases it covers.
const CASES: [Case; 4] = [triangles_query::EDGE, reference::OVERLAP, reference::PLANE, triangles_query::START];

/// The query over a mesh in place; `placing`: reading instances on its second input.
fn declared(placing: bool) -> Component {
    Component {
        inputs: vec![triangles::port("triangles")],
        outputs: vec![ray_query::port("query").gives(ray_query::ORIENTATION).gives(ray_query::WEIGHTS).gives(ray_query::EXIT)],
        knobs: CASES.iter().map(Case::knob).chain([ray_query::rank_knob()]).collect(),
        functions: vec![FnDecl {
            reads: (0..=usize::from(placing)).map(|input| Read::Input { input, how: Access::AtAny }).collect(),
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            apis: vec!["scalar"],
            ..FnDecl::new("query", Domain::Open)
        }],
        code: vec![("scalar", concat!(module_path!(), "::{query}"))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        cases: mr_core::Cases {
            covers: CASES.map(Covers::of).to_vec(),
            rank: Some(ray_query::RANK),
            ..Default::default()
        },
        ..Component::new(
            "Reference: the nearest triangle along the ray, each tried exactly in f64.",
            mr_core::node_maker(move |k| Box::new(Node { rules: Rules::of(k, "overlap", ray_query::RANK.knob).starting(k.get("start")), placing })),
        )
    }
}

pub type Is<'s> = triangles_query::TrianglesQuery<'s>;

/// The generator the type lists: the reference itself (of a mesh in place), so that its known
/// answers vouch for what it feeds.
pub fn component() -> Component {
    Component { meta: &[("is", "generator")], ..declared(false) }
}
