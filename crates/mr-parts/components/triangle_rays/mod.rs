//! The reference of triangles seen through a camera: each pixel's camera ray met with every
//! triangle in turn, in `f64`, up to `view_reach` along it (the plane met where the ray's distance to
//! it along the plane's normal runs out, the point kept if the ray passes on the inner side of
//! all three edges, decided exactly, [`triangles::sides`]); the nearest kept; a miss where none
//! is met. Seen from both sides; a hit names the cell just behind its point along the ray and
//! the triangle's orientation turned towards the ray. Slow by design and simple enough to trust.
//! Corner cases (the edge type's, as its ray query's reference states them, the edge type's
//! `overlap` named `tie` as a nearest-wins scatter's): `edge`, whether a point on an edge or
//! corner is the triangle's (`closed`, the default, or `open`; free `any`); `tie`, which of
//! equally near triangles is hit (the `first` listed, the default, or the `last`; free `any`:
//! each of them); `plane`, a ray in a triangle's plane meets it nowhere (`miss`). Of the answers a free case allows it gives the one of knob `rank`.
mod known;

use crate::edges::{
    camera::{self, Camera},
    camera_data,
    field,
    ray_query::{self, Hit, Members, laid},
    triangles::{self, reference::{self, Rules}},
};
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

/// How far its rays go, how corner cases are decided, and the parts its hits hold.
pub struct Node {
    tmax: f32,
    rules: Rules,
    held: u32,
}

/// The nearest triangle along pixel `px`'s ray, for scalar code built together (the camera
/// compiled in where the build gives it as its provider's own value) and its node's own `call`
/// alike.
#[inline]
pub fn hits<I: Members, O: Members, C: Camera + ?Sized>(node: &Node, px: [u32; 2], screen: [u32; 2], set: &triangles::Value, cam: &C, (_, gives): (I, O)) -> Hit<O> {
    let ray = cam.ray(px, screen);
    let (o, d) = (ray.origin.map(f64::from), ray.dir.map(f64::from));
    let hit = |t, n, facing, i, tri: &triangles::Triangle| {
        let hit = Hit::of(gives, t as f32, ray_query::cell_behind64(o, d, t, reference::into(n, facing)), tri.material);
        let hit = hit.orientation(|| triangles::orientation(n, facing)).placed(&ray);
        hit.with::<ray_query::Weights>(|| reference::weights_of(tri, i, o, d, t).into())
    };
    reference::nearest(set.iter().copied(), &ray, f64::from(node.tmax), &node.rules, hit, ray_query::allow_all).unwrap_or(Hit::miss(gives))
}
ray_query::holdings!(hits<C: Camera>(node: &Node, px: [u32; 2], screen: [u32; 2],
    set: &triangles::Value, cam: &C) -> Hit<O>; sets);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let set = triangles::input(io, 0);
        let cam = io.input::<camera::Value>(1).clone();
        laid::run(io, self.held, |px, screen, held| {
            hits(self, px, screen, &set, &*cam, (held, held))
        });
    }
}

pub type Is<'s> = crate::nodes::triangles_hits::TrianglesHits<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![triangles::port("triangles"), camera::port("camera"), camera_data::port("view")],
        outputs: vec![ray_query::casting(field::parted::<ray_query::Hits>("hits").gives(ray_query::ORIENTATION)).gives(ray_query::WEIGHTS)],
        knobs: vec![
            mr_core::KnobDecl {
                name: "edge",
                default: Some(0.0),
                doc: "a point on an edge or corner: 0 closed (the triangle's), 1 open (not), 2 any",
                modes: &[mr_core::Mode { value: 0.0, name: "closed" }, mr_core::Mode { value: 1.0, name: "open" }],
                ..Default::default()
            },
            mr_core::KnobDecl {
                name: "tie",
                default: Some(0.0),
                doc: "of equally near triangles: 0 the first listed, 1 the last, 2 any",
                modes: &[mr_core::Mode { value: 0.0, name: "first" }, mr_core::Mode { value: 1.0, name: "last" }],
                ..Default::default()
            },
            mr_core::KnobDecl { name: "plane", default: Some(0.0), doc: "a ray in a triangle's plane: 0 misses it", modes: &[mr_core::Mode { value: 0.0, name: "miss" }], ..Default::default() },
            ray_query::rank_knob(),
        ],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::Input { input: 1, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["scalar"],
            ..FnDecl::new("hits", Domain::Grid(Extent { input: 2, shape: &camera_data::PIXELS }))
        }],
        code: vec![("scalar", ray_query::holdings_code!("hits", "hits"))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        cases: mr_core::Cases {
            decides: vec![
                // No values are made for `edge`: no camera of the library is known to send its rays
                // through triangles' edges (touching triangles and a camera between cells do not).
                mr_core::Case { knob: "edge", any: ray_query::any(2.0), ..Default::default() },
                mr_core::Case { knob: "tie", any: ray_query::any(2.0), ..Default::default() },
                mr_core::Case { knob: "plane", ..Default::default() },
            ],
            rank: Some(ray_query::RANK),
            ..Default::default()
        },
        ..Component::new(
            "Reference: the nearest triangle along each pixel's camera ray, each tried exactly in f64.",
            mr_core::node_maker(|k| Box::new(Node { tmax: camera_data::far(k), rules: Rules::of(k, "tie", ray_query::RANK.knob), held: ray_query::held_out(k, 0) })),
        )
    }
}
