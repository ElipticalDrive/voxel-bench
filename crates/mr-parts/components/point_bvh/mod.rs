//! Points seen through a camera by a bounding volume hierarchy ([`tree`]) over the points'
//! cubes (Rubin and Whitted 1980; Kay and Kajiya 1986): built whenever the points change, walked
//! per pixel's ray with a stack, nodes the ray does not enter before the nearest hit so far
//! passed by. Each point a leaf holds is covered as the reference `pixel_points` covers it (the
//! closest approach of the ray to the centre within `[0, tmax]` and inside the cube, edges
//! included); the nearest `t` wins, of equal ones the point whose cell is least by (z, y, x).
//! Pruning is safe: a covered point's closest approach lies in its box, so its `t` is at least
//! the box's entry. Scalar only: the tree is the node's state, made by code on the host.
mod known;
use crate::box_tree as tree;

use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data,
    points::{self, Point},
    field::{self, Field},
    ray_query::{self, Hit, Set},
};
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Write};

pub struct Node {
    tmax: f32,
    /// The parts its hits hold.
    held: u32,
    /// The points the tree was built over.
    points: Option<points::Value>,
    tree: tree::Tree,
}

/// The tree over the points, built anew where they changed; for scalar code built together and
/// its node's own `call` alike.
#[inline]
pub fn build(node: &mut Node, set: &points::Value) {
    if node.points.as_ref().is_some_and(|f| **f == **set) {
        return;
    }
    let boxes: Vec<[[f32; 3]; 2]> = set
        .iter()
        .map(|p| {
            let h = p.size / 2.0;
            [p.centre.map(|c| c - h), p.centre.map(|c| c + h)]
        })
        .collect();
    node.tree = tree::build(&boxes);
    node.points = Some(set.clone());
}

/// Where the ray from `o` along `d` covers `p`, if it does: the distance of the closest
/// approach and the normal of the face the main axis of the ray runs against (as the reference).
fn cover(p: &Point, o: [f32; 3], d: [f32; 3], tmax: f32) -> Option<(f32, [i8; 3])> {
    let dd: f32 = d.iter().map(|v| v * v).sum();
    if dd == 0.0 {
        return None;
    }
    let t = (0..3).map(|a| (p.centre[a] - o[a]) * d[a]).sum::<f32>() / dd;
    if !(0.0..=tmax).contains(&t) {
        return None;
    }
    if (0..3).any(|a| (o[a] + t * d[a] - p.centre[a]).abs() > p.size / 2.0) {
        return None;
    }
    let a = (0..3).fold(0, |m, a| if d[a].abs() > d[m].abs() { a } else { m });
    let mut normal = [0i8; 3];
    normal[a] = if d[a] > 0.0 { -1 } else { 1 };
    Some((t, normal))
}

/// The nearest point along pixel `px`'s ray, for scalar code built together (the camera
/// compiled in where the build gives it as its provider's own value) and its node's own `call`
/// alike.
#[inline]
pub fn hits<O: Set, C: Camera + ?Sized>(
    node: &Node,
    px: [u32; 2],
    screen: [u32; 2],
    cam: &C,
    set: &points::Value,
) -> Hit<O> {
    let ray = cam.ray(px, screen);
    let order = |p: &Point| {
        let c = p.cell();
        [c[2], c[1], c[0]]
    };
    let mut best: Option<(f32, &Point, [i8; 3])> = None;
    node.tree.walk(ray.origin, ray.dir, node.tmax, |i| {
        let p = &set[i as usize];
        if let Some((t, n)) = cover(p, ray.origin, ray.dir, node.tmax)
            && best.is_none_or(|(bt, bp, _)| t < bt || (t == bt && order(p) < order(bp)))
        {
            best = Some((t, p, n));
        }
        best.map_or(f32::INFINITY, |b| b.0)
    });
    best.map_or(Hit::MISS, |(t, p, n)| Hit::new(t, p.cell(), p.material).orientation(|| n.map(f32::from)))
}
ray_query::holdings!(hits<C: Camera>(node: &Node, px: [u32; 2], screen: [u32; 2], cam: &C,
    set: &points::Value) -> Hit<O>);

impl ray_query::Holding for Node {
    fn run<S: Set>(&mut self, io: &mut Io) {
        Node::run::<S>(self, io)
    }
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            let set: points::Value = io.input::<points::Value>(1).clone();
            build(self, &set);
        } else {
            let held = self.held;
            ray_query::run(self, held, io)
        }
    }
}

impl Node {
    fn run<O: Set>(&self, io: &mut Io) {
        let cam: &camera::Value = io.input(0);
        let set: &points::Value = io.input(1);
        let screen = io.extent;
        let out = Field::from_fn(io.extent, io.rows, |px| hits(self, px, screen, &**cam, set));
        io.put::<field::Value<Hit<O>>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![camera::port("camera"), points::port("points"), camera_data::port("view")],
        outputs: vec![field::parted::<ray_query::Hits>("hits").gives(ray_query::ORIENTATION)],
        knobs: vec![KnobDecl { name: "tmax", default: 1000.0, doc: "how far rays go", ..Default::default() }],
        functions: vec![
            FnDecl {
                reads: vec![Read::Input { input: 1, how: Access::AtAny }, Read::State],
                writes: vec![Write::State],
                pure: true,
                apis: vec!["scalar"],
                ..FnDecl::new("build", Domain::Once)
            },
            FnDecl {
                reads: vec![
                    Read::State,
                    Read::Input { input: 0, how: Access::Calls },
                    Read::Input { input: 1, how: Access::AtAny },
                ],
                writes: vec![Write::Output { port: 0, how: Out::One }],
                pure: true,
                apis: vec!["scalar"],
                ..FnDecl::new("hits", Domain::Grid(Extent { input: 2, shape: camera_data::pixels }))
            },
        ],
        code: vec![("scalar", ray_query::holdings_code!("hits, build", "hits"))],
        meta: &[("is", "technique")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "The nearest point whose cube the closest approach of the pixel's ray lies in, through a bounding volume hierarchy.",
            mr_core::node_maker(|k| {
                let held = ray_query::held_out(k, 0);
                Box::new(Node { tmax: k.get("tmax") as f32, held, points: None, tree: tree::Tree::default() })
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use camera::Pinhole;
    use camera_data::View;
    use mr_core::math;

    fn next(s: &mut u64) -> u32 {
        *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (*s >> 33) as u32
    }

    /// Through the tree each pixel holds what trying every point gives, over random points
    /// (sizes 1 and 2, cells shared) and cameras.
    #[test]
    fn the_tree_answers_as_every_point_tried() {
        let mut s = 7u64;
        let mut met = 0;
        for round in 0..300 {
            let mut r = |m: u32| (next(&mut s) % m) as i32;
            let set: Vec<Point> = (0..r(200) + 1)
                .map(|_| {
                    let c = [r(7) - 3, r(7) - 3, r(7) - 3];
                    let size = 1.0 + r(2) as f32;
                    Point { centre: c.map(|x| x as f32 + 0.5), size, material: 1 + r(5) as u16 }
                })
                .collect();
            // A cell appears at most once.
            let mut set = set;
            set.sort_by_key(|p| p.cell());
            set.dedup_by_key(|p| p.cell());
            let set: points::Value = Arc::new(set);
            let eye = [r(21) as f32 * 0.5 - 5.0, r(21) as f32 * 0.5 - 5.0, r(21) as f32 * 0.5 - 5.0];
            let forward = math::normalize(math::sub([0.5, 0.25, 0.0], eye));
            let right = math::normalize(math::cross(forward, [0.0, 1.0, 0.0]));
            let up = math::cross(right, forward);
            let cam = Pinhole { eye, forward, right, up, half: 0.6, shift: 0.0 };
            let view = View { w: 37, h: 23, ..View::EMPTY };
            let mut node = Node { tmax: 1000.0, held: 0, points: None, tree: tree::Tree::default() };
            build(&mut node, &set);
            let order = |p: &Point| {
                let c = p.cell();
                [c[2], c[1], c[0]]
            };
            for y in 0..view.h {
                for x in 0..view.w {
                    let got: Hit = hits(&node, [x, y], [view.w, view.h], &cam, &set);
                    let ray = cam.ray([x, y], [view.w, view.h]);
                    let mut want: Option<(f32, &Point, [i8; 3])> = None;
                    for p in set.iter() {
                        let Some((t, n)) = cover(p, ray.origin, ray.dir, 1000.0) else { continue };
                        if want.is_none_or(|(bt, bp, _)| t < bt || (t == bt && order(p) < order(bp))) {
                            want = Some((t, p, n));
                        }
                    }
                    match want {
                        None => assert_eq!(got.material, 0, "round {round} px {x},{y}"),
                        Some((t, p, _)) => {
                            met += 1;
                            assert_eq!((got.t, got.cell, got.material), (t, p.cell(), p.material), "round {round} px {x},{y}")
                        }
                    }
                }
            }
        }
        assert!(met > 20000, "only {met} pixels met");
    }
}
