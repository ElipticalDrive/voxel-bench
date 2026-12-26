//! The reference of faces seen through a camera: each pixel's camera ray met with every face
//! of the set from its front, up to `view_reach` along it; the nearest kept; a miss where none is met.
//! It covers its type's corner cases ([`face_hits::TIE`], [`EDGE`]) by knobs of their
//! names; left free, those met at equal t by `rank` in the order of the set, and at an edge first
//! the side the ray falls on as it is cast.
mod known;

use crate::edges::{
    camera_data,
    camera::{self, Camera, EDGE},
    faces::{self, Face},
    field,
    ray_query::{self, Equal, Hit, Members, laid},
};
use crate::nodes::face_hits;
use crate::{sides::Turned, through::Through};
use mr_core::{Extent, Access, Component, Covers, Domain, DynNode, FnDecl, Io, Out, Read, Write};

pub struct Node {
    tmax: f32,
    /// How a tie is decided.
    tie: Equal,
    /// Whether a ray meeting an edge exactly is answered on any side of it, else as it is cast.
    any_side: bool,
    rank: usize,
    /// The parts its hits hold.
    held: u32,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let cam = io.input::<camera::Value>(0).clone();
        let set = io.input::<faces::Value>(1).clone();
        laid::run(io, self.held, |px, screen, held| hits(self, px, screen, &*cam, &set, (held, held)));
    }
}

/// Whether a ray that is `through` without rounding passes `f` a cell or more beside it: it meets
/// it neither rounded nor on an edge, which is known of most faces at once.
#[inline]
fn passes(f: &Face, through: &Through) -> bool {
    let a = f.axis();
    let plane = f.cell[a] + i32::from(f.normal[a] > 0);
    [(a + 1) % 3, (a + 2) % 3].into_iter().any(|b| (through.about((a, plane), b) - f64::from(f.cell[b]) - 0.5).abs() > 1.5)
}

/// The nearest face along pixel `px`'s ray, for scalar code built together (the camera
/// compiled in where the build gives it as its provider's own value) and its node's own `call`
/// alike.
#[inline]
pub fn hits<I: Members, O: Members, C: Camera + ?Sized>(
    node: &Node,
    px: [u32; 2],
    screen: [u32; 2],
    cam: &C,
    set: &faces::Value,
    (_, gives): (I, O),
) -> Hit<O> {
    let ray = cam.ray(px, screen);
    let answers = |near: Vec<(f32, Face)>| {
        let near = node.tie.nearest(near.into_iter(), faces::tie_key).into_iter();
        ray_query::or_miss(near.map(|(t, f)| Hit::of(gives, t, f.cell, f.material).orientation(|| f.normal.map(f32::from)).placed(&ray)).collect())
    };
    let cast = |f: &Face| Some((faces::meet(f, ray.origin, ray.dir).filter(|&t| t <= node.tmax)?, *f));
    let through = cam.exact(px, screen).filter(|_| node.any_side);
    let all = match &through {
        None => ray_query::allowed(answers(set.iter().filter_map(cast).collect()), std::iter::empty()),
        Some(through) => {
            let about: Vec<Face> = set.iter().filter(|f| !passes(f, through)).copied().collect();
            let own = answers(about.iter().filter_map(cast).collect());
            let edge = through.meets_an_edge(node.tmax);
            ray_query::allowed(own, Turned::each(through).filter(|_| edge).map(|side| {
                let met = about.iter().filter_map(|f| {
                    let e = side.crosses(f.cell, [1; 3], f.axis())?;
                    (e.normal == f.normal).then_some((*f, e.plane))
                });
                answers(side.nearest(met, &ray, node.tmax))
            }))
        }
    };
    ray_query::ranked(&all, node.rank).flatten().unwrap_or(Hit::miss(gives))
}
ray_query::holdings!(hits<C: Camera>(node: &Node, px: [u32; 2], screen: [u32; 2], cam: &C,
    set: &faces::Value) -> Hit<O>; sets);

pub type Is<'s> = face_hits::FaceHits<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![camera::port("camera"), faces::port("faces"), camera_data::port("view")],
        outputs: vec![ray_query::casting(field::parted::<ray_query::Hits>("hits").gives(ray_query::ORIENTATION))],
        knobs: vec![
            face_hits::TIE.knob(),
            EDGE.knob(),
            ray_query::rank_knob(),
        ],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["scalar"],
            ..FnDecl::new("hits", Domain::Grid(Extent { input: 2, shape: &camera_data::PIXELS }))
        }],
        code: vec![("scalar", ray_query::holdings_code!("hits", "hits"))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        cases: mr_core::Cases {
            covers: vec![Covers::of(face_hits::TIE), Covers::of(EDGE)],
            rank: Some(ray_query::RANK),
            ..Default::default()
        },
        ..Component::new(
            "Reference: the nearest front face along each pixel's camera ray.",
            mr_core::node_maker(|k| {
                let (tie, any_side) = (Equal::of(&face_hits::TIE, k.get("tie")), k.get("edge") > 0.0);
                Box::new(Node { tmax: camera_data::far(k), tie, any_side, rank: k.get("rank") as usize, held: ray_query::held_out(k, 0) })
            }),
        )
    }
}
