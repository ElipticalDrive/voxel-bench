//! Primary rays: for every pixel, asks a ray query along the camera's ray.
use std::sync::Arc;

use crate::edges::{
    camera_data,
    camera::{self, Camera},
    field::{self, Field},
    ray_query::{self, Hit, Orient, Orientation, RayQuery},
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Read, Write};

/// The function per pixel.
#[inline]
fn hit<C: Camera + ?Sized, I: Orient, O: Orient, Q: RayQuery<I> + ?Sized>(cam: &C, query: &Q, px: [u32; 2], screen: [u32; 2], tmax: f32) -> Hit<O> {
    query.cast(&cam.ray(px, screen), tmax).map_or(Hit::MISS, Hit::to)
}

const WGSL: &str = "
fn $self.hits(px: vec2<u32>, screen: vec2<u32>) -> $type.hits {
    let h = $query.cast($camera.ray(px, screen), f32($knob.tmax));
$holds hits.orientation
    return h;
$else
    return Hit(h.t, h.cx, h.cy, h.cz, h.material);
$end
}
";

pub struct Node {
    tmax: f32,
    /// Whether its hits hold the orientation.
    oriented: bool,
}

/// `hits` per pixel, for scalar code built together (one function per holding of its query
/// and its hits, so the build names the types: [`oriented::hits`], [`narrowed::hits`]); generic
/// over the camera and the query, so either is compiled in where the build gives it as its
/// provider's own value.
#[inline]
pub fn hits<C: Camera + ?Sized, Q: RayQuery + ?Sized>(
    node: &Node,
    px: [u32; 2],
    extent: [u32; 2],
    cam: &C,
    query: &Q,
) -> Hit {
    hit(cam, query, px, extent, node.tmax)
}

/// Its query and its hits holding the orientation.
pub mod oriented {
    use super::*;

    #[inline]
    pub fn hits<C: Camera + ?Sized, Q: RayQuery<Orientation> + ?Sized>(
        node: &Node,
        px: [u32; 2],
        extent: [u32; 2],
        cam: &C,
        query: &Q,
    ) -> Hit<Orientation> {
        hit(cam, query, px, extent, node.tmax)
    }
}

/// Its query holding the orientation (another reader asks it), its hits not.
pub mod narrowed {
    use super::*;

    #[inline]
    pub fn hits<C: Camera + ?Sized, Q: RayQuery<Orientation> + ?Sized>(
        node: &Node,
        px: [u32; 2],
        extent: [u32; 2],
        cam: &C,
        query: &Q,
    ) -> Hit {
        hit::<_, Orientation, (), _>(cam, query, px, extent, node.tmax)
    }
}

impl Node {
    fn run<O: Orient>(&self, io: &mut Io) {
        let cam: &camera::Value = io.input(0);
        let query = ray_query::input::<O>(io, 1);
        let out = Field::from_fn(io.extent, io.rows, |px| hit::<_, O, O, _>(&**cam, &*query, px, io.extent, self.tmax));
        io.put::<field::Value<Hit<O>>>(0, Arc::new(out));
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        if self.oriented { self.run::<Orientation>(io) } else { self.run::<()>(io) }
    }
}

pub fn component() -> Component {
    Component {
        doc: "The first hit along the camera's ray through each pixel.",
        inputs: vec![camera::port("camera"), ray_query::port("query"), camera_data::port("view")],
        outputs: vec![field::parted::<ray_query::Hits>("hits").carries("query")],
        knobs: vec![KnobDecl { name: "tmax", default: 1000.0, doc: "how far rays go", modes: &[] }],
        functions: vec![FnDecl {
            name: "hits",
            domain: Domain::Grid(Extent { input: 2, shape: camera_data::pixels }),
            reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
        }],
        new: mr_core::node_maker(|k| Box::new(Node { tmax: k.get("tmax") as f32, oriented: k.output_holds(0, ray_query::ORIENTATION) })),
        code: vec![
            ("wgsl", WGSL),
            (
                "scalar",
                concat!("$holds hits.orientation\n", module_path!(), "::oriented::{hits}\n$else\n$holds query.orientation\n", module_path!(), "::narrowed::{hits}\n$else\n", module_path!(), "::{hits}\n$end\n$end"),
            ),
        ],
        meta: &[("is", "technique")],
        known: mr_core::known_maker(mr_core::known::none),
        cases: Default::default(),
    }
}
