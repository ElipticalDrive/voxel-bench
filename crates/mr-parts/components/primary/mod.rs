//! Primary rays: for every pixel, asks a ray query along the camera's ray. Its hits give the
//! place on the face themselves (`ray_query::place`, from the hit's orientation), so every
//! query giving the orientation gives it through them.
use crate::edges::{
    camera_data,
    camera::{self, Camera},
    field,
    ray_query::{self, Finds, Hit, Members, laid},
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Read, Write};

/// The function per pixel.
#[inline]
fn hit<C: Camera + ?Sized, I: Members, O: Members, Q: Finds + ?Sized>(
    cam: &C,
    query: &Q,
    px: [u32; 2],
    screen: [u32; 2],
    tmax: f32,
    sets: (I, O),
) -> Hit<O> {
    ray_query::cast_placed(query, &cam.ray(px, screen), tmax, sets)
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
pub fn hits<I: Members, O: Members, C: Camera + ?Sized, Q: Finds + ?Sized>(
    node: &Node,
    px: [u32; 2],
    extent: [u32; 2],
    cam: &C,
    query: &Q,
    sets: (I, O),
) -> Hit<O> {
    hit(cam, query, px, extent, node.tmax, sets)
}
ray_query::holdings!(hits<C: Camera, Q: Finds>(node: &Node, px: [u32; 2], extent: [u32; 2], cam: &C,
    query: &Q) -> Hit<O>; sets);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let cam = io.input::<camera::Value>(0).clone();
        let query = ray_query::input(io, 1);
        laid::run(io, self.held, |px, screen, held| {
            hit(&*cam, &query, px, screen, self.tmax, (held, held))
        });
    }
}

pub type Is<'s> = crate::nodes::query_hits::QueryHits<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![camera::port("camera"), ray_query::port("query"), camera_data::port("view")],
        outputs: vec![ray_query::casting(field::parted::<ray_query::Hits>("hits").carries("query"))],
        knobs: vec![KnobDecl { name: "tmax", default: Some(1000.0), doc: "how far rays go", ..Default::default() }],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("hits", Domain::Grid(Extent { input: 2, shape: &camera_data::PIXELS }))
        }],
        code: vec![
            ("wgsl", WGSL),
            ("scalar", ray_query::holdings_code!("hits", "hits", "query")),
        ],
        meta: &[("is", "technique")],
        // More than casters meeting cells alone (`ray_query::CAST_ON_DEVICE`): over triangles the
        // query's distance rounds further, and the hit's place with it.
        loss: mr_core::Loss::Rounding(&[("gpu", 832)]),
        ..Component::new(
            "The first hit along the camera's ray through each pixel.",
            mr_core::node_maker(|k| Box::new(Node { tmax: k.get("tmax") as f32, held: ray_query::held_out(k, 0) })),
        )
    }
}
