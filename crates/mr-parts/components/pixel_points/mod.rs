//! The reference of points seen through a camera, the plainest splat: each pixel's camera ray
//! (origin `o`, direction `d`) is tested against every point in turn. A point covers the pixel
//! when the ray's point of closest approach to its centre, `o + t d` with `t = (centre - o) . d
//! / d . d`, has `0 <= t <=` the view's `view_reach` and lies within the cube of side `size` about
//! the centre (each coordinate within `size / 2` of it, edges included). The nearest `t` wins, of
//! equal ones by default the point whose cell is least by (z, y, x) (the corner case
//! [`points_hits::TIE`], covered by the knob of its name). The hit is that `t`, the point's cell and
//! material, and the orientation of the face of the cube the ray's largest direction component runs
//! against (the first axis of equal ones: x, y, z). Against `face_rays` it is lossy by design: a
//! point is a square facing along the ray, not the cube's silhouette, so a pixel through a cube's
//! corner or edge may be missed or covered by the point of a cell that is not the one entered; `t`
//! is the closest approach, up to a cell nearer than the entry; the face is that of the ray's main
//! axis, not the plane entered.
mod known;

use crate::nodes::points_hits;

use crate::edges::{
    camera::{self, Camera},
    camera_data,
    field,
    points::{self, Point},
    ray_query::{self, Equal, Hit, Members, laid},
};
use mr_core::{Access, Component, Covers, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

pub struct Node {
    tmax: f32,
    /// How a tie is decided.
    tie: Equal,
    rank: usize,
    /// The parts its hits hold.
    held: u32,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let cam = io.input::<camera::Value>(0).clone();
        let set = io.input::<points::Value>(1).clone();
        laid::run(io, self.held, |px, screen, held| hits(self, px, screen, &*cam, &set, (held, held)));
    }
}

/// The nearest point along pixel `px`'s ray, for scalar code built together (the camera compiled
/// in where the build gives it as its provider's own value) and its node's own `call` alike.
#[inline]
pub fn hits<I: Members, O: Members, C: Camera + ?Sized>(node: &Node, px: [u32; 2], screen: [u32; 2], cam: &C, set: &points::Value, (_, gives): (I, O)) -> Hit<O> {
    let ray = cam.ray(px, screen);
    let order = |p: &Point| {
        let c = p.cell();
        [c[2], c[1], c[0]]
    };
    let met = set.iter().filter_map(|p| points::cover(p, ray.origin, ray.dir, node.tmax).map(|(t, n)| (t, (p, n))));
    let near = node.tie.nearest(met, |(p, _)| order(p)).into_iter();
    let near = near.map(|(t, (p, n))| Hit::of(gives, t, p.cell(), p.material).orientation(|| n.map(f32::from)).placed(&ray));
    let all = ray_query::allowed(ray_query::or_miss(near.collect()), std::iter::empty());
    ray_query::ranked(&all, node.rank).flatten().unwrap_or(Hit::miss(gives))
}
ray_query::holdings!(hits<C: Camera>(node: &Node, px: [u32; 2], screen: [u32; 2], cam: &C,
    set: &points::Value) -> Hit<O>; sets);

pub type Is<'s> = points_hits::PointsHits<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![camera::port("camera"), points::port("points"), camera_data::port("view")],
        outputs: vec![ray_query::casting(field::parted::<ray_query::Hits>("hits").gives(ray_query::ORIENTATION))],
        knobs: vec![points_hits::TIE.knob(), ray_query::rank_knob()],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["scalar"],
            ..FnDecl::new("hits", Domain::Grid(Extent { input: 2, shape: &camera_data::PIXELS }))
        }],
        code: vec![("scalar", ray_query::holdings_code!("hits", "hits"))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        cases: mr_core::Cases { covers: vec![Covers::of(points_hits::TIE)], rank: Some(ray_query::RANK), ..Default::default() },
        loss: mr_core::Loss::Design,
        ..Component::new(
            "Reference: the nearest point whose cube the closest approach of the pixel's camera ray lies in.",
            mr_core::node_maker(|k| {
                let tie = Equal::of(&points_hits::TIE, k.get("tie"));
                Box::new(Node { tmax: camera_data::far(k), tie, rank: k.get("rank") as usize, held: ray_query::held_out(k, 0) })
            }),
        )
    }
}
