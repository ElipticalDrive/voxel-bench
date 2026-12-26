//! The reference of primary rays: each pixel's camera ray asked of the query, up to the
//! view's `view_reach` along it; a miss where nothing is met. Its hits give the place on the face
//! themselves, as primary rays' do. A ray meeting an edge of cells exactly (the corner case
//! [`EDGE`]) falls on the side it is cast, or is answered on any.
mod known;

use crate::edges::{
    camera_data,
    camera::{self, Camera, EDGE},
    field,
    ray_query::{self, Finds, Hit, Members, beside, laid},
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

pub struct Node {
    tmax: f32,
    /// Whether a ray meeting an edge exactly is answered on any side of it, else as it is cast.
    any_side: bool,
    rank: usize,
    /// The parts its hits hold.
    held: u32,
}

/// The query's answer along pixel `px`'s ray, for scalar code built together (camera and query
/// compiled in where the build gives them as their providers' own values) and its node's own
/// `call` alike.
#[inline]
pub fn hits<I: Members, O: Members, C: Camera + ?Sized, Q: Finds + ?Sized>(
    node: &Node,
    px: [u32; 2],
    extent: [u32; 2],
    cam: &C,
    query: &Q,
    (asks, gives): (I, O),
) -> Hit<O> {
    let ray = cam.ray(px, extent);
    let free = if node.any_side { cam.exact(px, extent) } else { None };
    beside::on_each_side(query, node.tmax, free, node.rank, |q| ray_query::cast_placed(q, &ray, node.tmax, (asks, gives)))
}
ray_query::holdings!(hits<C: Camera, Q: Finds>(
    node: &Node, px: [u32; 2], extent: [u32; 2], cam: &C, query: &Q) -> Hit<O>; sets);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let cam = io.input::<camera::Value>(0).clone();
        let query = ray_query::input(io, 1);
        laid::run(io, self.held, |px, screen, held| {
            hits(self, px, screen, &*cam, &query, (held, held))
        });
    }
}

/// The reference, as the component of its node type declares it.
pub fn reference() -> Component {
    Component {
        inputs: vec![camera::port("camera"), ray_query::port("query"), camera_data::port("view")],
        outputs: vec![ray_query::casting(field::parted::<ray_query::Hits>("hits").carries("query"))],
        knobs: vec![EDGE.knob(), ray_query::rank_knob()],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["scalar"],
            ..FnDecl::new("hits", Domain::Grid(Extent { input: 2, shape: &camera_data::PIXELS }))
        }],
        code: vec![("scalar", ray_query::holdings_code!("hits", "hits", "query"))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        cases: mr_core::Cases { covers: vec![mr_core::Covers::of(EDGE)], rank: Some(ray_query::RANK), ..Default::default() },
        ..Component::new(
            "Reference: the query's answer along each pixel's camera ray.",
            mr_core::node_maker(|k| Box::new(Node { tmax: camera_data::far(k), any_side: k.get("edge") > 0.0, rank: k.get("rank") as usize, held: ray_query::held_out(k, 0) })),
        )
    }
}

pub type Is<'s> = crate::nodes::query_hits::QueryHits<'s>;

/// The generator the type lists: the reference itself, so that its known answers vouch for what
/// it feeds.
pub fn component() -> Component {
    Component { meta: &[("is", "generator")], cases: mr_core::Cases::default(), ..reference() }
}
