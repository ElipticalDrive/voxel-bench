//! Primary rays: for every pixel, asks a ray query along the camera's ray. Its hits give the
//! place on the face themselves (`ray_query::place`, from the hit's orientation), so every
//! query giving the orientation gives it through them.
use std::sync::Arc;

use crate::edges::{
    camera_data,
    camera::{self, Camera},
    field::{self, Field},
    ray_query::{self, Hit, Set, RayQuery},
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Read, Write};

/// The function per pixel.
#[inline]
fn hit<C: Camera + ?Sized, I: Set, O: Set, Q: RayQuery<I> + ?Sized>(cam: &C, query: &Q, px: [u32; 2], screen: [u32; 2], tmax: f32) -> Hit<O> {
    ray_query::cast_placed(query, &cam.ray(px, screen), tmax)
}

const WGSL: &str = concat!("
fn $self.hits(px: vec2<u32>, screen: vec2<u32>) -> $type.hits {
    let ray = $camera.ray(px, screen);
    let h = $query.cast(ray, f32($knob.tmax));
    var out = $as.hits.query(h);
", ray_query::placed_wgsl!(), "
    return out;
}
");

pub struct Node {
    tmax: f32,
    /// The parts its hits hold.
    held: u32,
}

/// `hits` per pixel, for scalar code built together (one function per holding of its query
/// and its hits, so the build names the types: [`holds`]); generic over the camera and the
/// query, so either is compiled in where the build gives it as its provider's own value.
#[inline]
pub fn hits<I: Set, O: Set, C: Camera + ?Sized, Q: RayQuery<I> + ?Sized>(
    node: &Node,
    px: [u32; 2],
    extent: [u32; 2],
    cam: &C,
    query: &Q,
) -> Hit<O> {
    hit(cam, query, px, extent, node.tmax)
}
ray_query::holdings!(hits<C: Camera, Q: RayQuery<I>>(node: &Node, px: [u32; 2], extent: [u32; 2], cam: &C,
    query: &Q) -> Hit<O>);

impl Node {
    fn run<O: Set>(&self, io: &mut Io) {
        let cam: &camera::Value = io.input(0);
        let query = ray_query::input::<O>(io, 1);
        let out = Field::from_fn(io.extent, io.rows, |px| hit::<_, O, O, _>(&**cam, &*query, px, io.extent, self.tmax));
        io.put::<field::Value<Hit<O>>>(0, Arc::new(out));
    }
}

impl ray_query::Holding for Node {
    fn run<S: Set>(&mut self, io: &mut Io) {
        Node::run::<S>(self, io)
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.held;
        ray_query::run(self, held, io)
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![camera::port("camera"), ray_query::port("query"), camera_data::port("view")],
        outputs: vec![field::parted::<ray_query::Hits>("hits").carries("query").gives(ray_query::PLACE).gives(ray_query::DIRECTION)],
        knobs: vec![KnobDecl { name: "tmax", default: 1000.0, doc: "how far rays go", ..Default::default() }],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("hits", Domain::Grid(Extent { input: 2, shape: camera_data::pixels }))
        }],
        code: vec![
            ("wgsl", WGSL),
            ("scalar", ray_query::holdings_code!("hits", "hits", "query")),
        ],
        meta: &[("is", "technique")],
        ..Component::new(
            "The first hit along the camera's ray through each pixel.",
            mr_core::node_maker(|k| Box::new(Node { tmax: k.get("tmax") as f32, held: ray_query::held_out(k, 0) })),
        )
    }
}
