//! The reference of faces seen through a camera: each pixel's camera ray met with every face
//! of the set from its front, up to 1000 along it; the nearest kept; a miss where none is met.
//! Of faces met at equal t (the corner case `tie`, a nearest-wins scatter's): knob `tie` 0 the
//! first by the faces' shared order ([`faces::tie_key`]), 1 the first in the set as given, 2 the
//! last; free mode `any`, each by `rank` in the order of the set.
use crate::nodes::face_hits::known;

use std::sync::Arc;

use crate::edges::{
    camera_data,
    camera::{self, Camera},
    faces::{self, Face},
    field::{self, Field},
    ray_query::{self, Hit, Set},
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

/// How a tie is decided: 0 by the shared order, 1 the first given, 2 the last given, else free:
/// the answer of the rank. The tie knob, the rank, and the parts its hits hold.
pub struct Node(u8, usize, u32);

/// The modes of the knob `tie`.
const TIE: &[mr_core::Mode] = &[mr_core::Mode { value: 0.0, name: "ordered" }, mr_core::Mode { value: 1.0, name: "first" }, mr_core::Mode { value: 2.0, name: "last" }];

impl ray_query::Holding for Node {
    fn run<S: Set>(&mut self, io: &mut Io) {
        Node::run::<S>(self, io)
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.2;
        ray_query::run(self, held, io)
    }
}

/// The nearest face along pixel `px`'s ray, for scalar code built together (the camera
/// compiled in where the build gives it as its provider's own value) and its node's own `call`
/// alike.
#[inline]
pub fn hits<O: Set, C: Camera + ?Sized>(
    node: &Node,
    px: [u32; 2],
    screen: [u32; 2],
    cam: &C,
    set: &faces::Value,
) -> Hit<O> {
    let ray = cam.ray(px, screen);
    let mut best: Option<(f32, &Face)> = None;
    // The nearest so far, where a tie is free.
    let mut tied: Vec<Hit<O>> = vec![];
    let hit = |t: f32, f: &Face| Hit::new(t, f.cell, f.material).orientation(|| f.normal.map(f32::from)).placed(&ray);
    for f in set.iter() {
        let Some(t) = faces::meet(f, ray.origin, ray.dir).filter(|&t| t <= 1000.0) else { continue };
        if node.0 > 2 {
            ray_query::tied(&mut tied, hit(t, f));
            continue;
        }
        let wins = |bf: &Face| match node.0 {
            0 => faces::tie_key(f) < faces::tie_key(bf),
            1 => false,
            _ => true,
        };
        if best.is_none_or(|(bt, bf)| t < bt || (t == bt && wins(bf))) {
            best = Some((t, f));
        }
    }
    if node.0 > 2 {
        return ray_query::ranked(&tied, node.1).unwrap_or(Hit::MISS);
    }
    best.map_or(Hit::MISS, |(t, f)| hit(t, f))
}
ray_query::holdings!(hits<C: Camera>(node: &Node, px: [u32; 2], screen: [u32; 2], cam: &C,
    set: &faces::Value) -> Hit<O>);

impl Node {
    fn run<O: Set>(&self, io: &mut Io) {
        let cam: &camera::Value = io.input(0);
        let set: &faces::Value = io.input(1);
        let screen = io.extent;
        let out = Field::from_fn(io.extent, io.rows, |px| hits(self, px, screen, &**cam, set));
        io.put::<field::Value<Hit<O>>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![camera::port("camera"), faces::port("faces"), camera_data::port("view")],
        outputs: vec![field::parted::<ray_query::Hits>("hits").gives(ray_query::ORIENTATION).gives(ray_query::PLACE).gives(ray_query::DIRECTION)],
        knobs: vec![
            mr_core::KnobDecl { name: "tie", doc: "of faces met at equal t: 0 by the shared order, 1 the first given, 2 the last given, 3 any (the one of `rank`)", modes: TIE, ..Default::default() },
            ray_query::rank_knob(),
        ],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("hits", Domain::Grid(Extent { input: 2, shape: camera_data::pixels }))
        }],
        code: vec![("scalar", ray_query::holdings_code!("hits", "hits"))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        cases: mr_core::Cases {
            decides: vec![mr_core::Case { knob: "tie", any: ray_query::any(3.0), made: &[camera::BETWEEN, camera_data::ODD] }],
            rank: Some(ray_query::RANK),
            ..Default::default()
        },
        ..Component::new(
            "Reference: the nearest front face along each pixel's camera ray.",
            mr_core::node_maker(|k| Box::new(Node(k.get("tie") as u8, k.get("rank") as usize, ray_query::held_out(k, 0)))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::{camera_data::View, faces::Face};
    use mr_core::Ray;

    /// Three faces in one place (materials 1, 2, 3), met at t = 3: where a tie is free each is the
    /// answer of its rank in the order of the set, the last again past it.
    #[test]
    fn a_free_ties_answers_by_rank() {
        for (rank, material) in [1, 2, 3, 3].into_iter().enumerate() {
            let mut c = component();
            for k in &mut c.knobs {
                match k.name {
                    "tie" => k.default = 3.0,
                    "rank" => k.default = rank as f64,
                    _ => {}
                }
            }
            let set = [1, 2, 3].map(|material| Face { cell: [0, 0, 2], normal: [0, 0, -1], material }).to_vec();
            let ray = Ray { origin: [0.5, 0.5, -1.0], dir: [0.0, 0.0, 1.0] };
            let known = known::case("free", View { w: 1, h: 1, ..View::EMPTY }, vec![ray], set, vec![ray_query::axis_hit(3.0, [0, 0, 2], [0, 0, -1], material)]);
            mr_core::known::run(&c, &known).unwrap_or_else(|e| panic!("rank {rank}: {e}"));
        }
    }
}
