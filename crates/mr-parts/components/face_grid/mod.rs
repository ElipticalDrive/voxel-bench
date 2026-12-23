//! Faces seen through a camera by a uniform grid ([`grid`]; Fujimoto et al. 1986, Amanatides and
//! Woo 1987): the faces' squares (flat boxes) binned into cells whenever the faces change, each
//! pixel's ray walking the cells in order and stopping at the first cell holding a hit inside
//! it. Each face a cell holds is met exactly as the faces' reference meets it
//! ([`faces::meet`]: from its front, edges included), up to `tmax`; the nearest wins, of
//! equally near ones the first by the faces' shared order ([`faces::tie_key`]). Nothing hit:
//! `Hit::MISS`. Scalar only, as the tiled faces: the grid is the node's state, made by code on
//! the host.
use crate::nodes::face_hits::known;
use crate::grid;

use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data,
    faces::{self, Face},
    field,
    ray_query::{self, Held, Hit, Members, laid},
};
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Write};

pub struct Node {
    tmax: f32,
    /// The parts its hits hold.
    held: u32,
    /// The faces the grid was built over.
    faces: Option<faces::Value>,
    density: f32,
    grid: grid::Grid,
}

/// The grid over the faces, built anew where they changed; for scalar code built together and
/// its node's own `call` alike.
#[inline]
pub fn build(node: &mut Node, set: &faces::Value) {
    if node.faces.as_ref().is_some_and(|f| **f == **set) {
        return;
    }
    let boxes: Vec<[[f32; 3]; 2]> = set
        .iter()
        .map(|f| {
            let a = f.axis();
            let (mut lo, mut hi) = (f.cell.map(|c| c as f32), f.cell.map(|c| c as f32 + 1.0));
            let plane = f.cell[a] as f32 + (f.normal[a] > 0) as i32 as f32;
            (lo[a], hi[a]) = (plane, plane);
            [lo, hi]
        })
        .collect();
    node.grid = grid::build(&boxes, node.density);
    node.faces = Some(set.clone());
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
    let mut best: Option<(f32, &Face)> = None;
    node.grid.walk(ray.origin, ray.dir, node.tmax, |i, leave| {
        let f = &set[i as usize];
        if let Some(t) = faces::meet(f, ray.origin, ray.dir).filter(|&t| t <= node.tmax)
            && best.is_none_or(|(bt, bf)| t < bt || (t == bt && faces::tie_key(f) < faces::tie_key(bf)))
        {
            best = Some((t, f));
        }
        best.map_or(f32::INFINITY, |b| if b.0 <= leave { b.0 } else { f32::INFINITY })
    });
    best.map_or(Hit::miss(gives), |(t, f)| Hit::of(gives, t, f.cell, f.material).orientation(|| f.normal.map(f32::from)).placed(&ray))
}
ray_query::holdings!(hits<C: Camera>(node: &Node, px: [u32; 2], screen: [u32; 2], cam: &C,
    set: &faces::Value) -> Hit<O>; sets);

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            let set: faces::Value = io.input::<faces::Value>(1).clone();
            build(self, &set);
        } else {
            Node::run(self, io)
        }
    }
}

impl Node {
    fn run(&self, io: &mut Io) {
        let held = Held::new(self.held);
        let cam: &camera::Value = io.input(0);
        let set: &faces::Value = io.input(1);
        let screen = io.extent;
        let out = laid::HitField::from_fn(held, io.extent, io.rows, |px| {
            hits(self, px, screen, &**cam, set, (held, held))
        });
        io.put::<laid::Value>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![camera::port("camera"), faces::port("faces"), camera_data::port("view")],
        outputs: vec![ray_query::casting(field::parted::<ray_query::Hits>("hits").gives(ray_query::ORIENTATION))],
        knobs: vec![
            KnobDecl { name: "tmax", default: 1000.0, doc: "how far rays go", ..Default::default() },
            KnobDecl { name: "density", default: 2.0, doc: "about how many grid cells per face (at most 64 along an axis)", ..Default::default() },
        ],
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
        code: vec![("scalar", ray_query::holdings_code!("hits", ["build"], "hits"))],
        meta: &[("is", "technique")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "The nearest front face hit through each pixel, through a uniform grid.",
            mr_core::node_maker(|k| {
                let held = ray_query::held_out(k, 0);
                Box::new(Node { tmax: k.get("tmax") as f32, held, faces: None, density: k.get("density") as f32, grid: grid::Grid::default() })
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use mr_seeded::next;
    use super::*;
    use crate::edges::ray_query::{Plain, Set};
    use camera::Pinhole;
    use camera_data::View;
    use mr_core::math;

    /// Through the grid each pixel holds the brute-force nearest by the shared order, over
    /// random faces and cameras (ties among coplanar faces' edges included).
    #[test]
    fn the_grid_answers_as_every_face_tried() {
        let mut s = 7u64;
        let mut met = 0;
        for round in 0..300 {
            let mut r = |m: u32| (next(&mut s) % m) as i32;
            let set: Vec<Face> = (0..r(200) + 1)
                .map(|_| {
                    let mut normal = [0i8; 3];
                    normal[r(3) as usize] = if r(2) == 0 { 1 } else { -1 };
                    Face { cell: [r(7) - 3, r(7) - 3, r(7) - 3], normal, material: 1 + r(5) as u16 }
                })
                .collect();
            // A face appears at most once.
            let mut set = set;
            set.sort_by_key(faces::tie_key);
            set.dedup_by_key(|f| faces::tie_key(f));
            let set: faces::Value = Arc::new(set);
            let eye = [r(21) as f32 * 0.5 - 5.0, r(21) as f32 * 0.5 - 5.0, r(21) as f32 * 0.5 - 5.0];
            let forward = math::normalize(math::sub([0.5, 0.25, 0.0], eye));
            let right = math::normalize(math::cross(forward, [0.0, 1.0, 0.0]));
            let up = math::cross(right, forward);
            let cam = Pinhole { eye, forward, right, up, half: 0.6, shift: 0.0 };
            let view = View { w: 37, h: 23, ..View::EMPTY };
            let mut node = Node { tmax: 1000.0, held: 0, faces: None, density: [0.5, 2.0, 8.0][round % 3], grid: grid::Grid::default() };
            build(&mut node, &set);
            for y in 0..view.h {
                for x in 0..view.w {
                    let got: Hit = hits(&node, [x, y], [view.w, view.h], &cam, &set, (Plain::NONE, Plain::NONE));
                    let ray = cam.ray([x, y], [view.w, view.h]);
                    let want = set
                        .iter()
                        .filter_map(|f| faces::meet(f, ray.origin, ray.dir).filter(|&t| t <= 1000.0).map(|t| (t, f)))
                        .min_by(|a, b| a.0.total_cmp(&b.0).then(faces::tie_key(a.1).cmp(&faces::tie_key(b.1))));
                    match want {
                        None => assert_eq!(got.material, 0, "round {round} px {x},{y}"),
                        Some((t, f)) => {
                            met += 1;
                            assert_eq!((got.t, got.cell, got.material), (t, f.cell, f.material), "round {round} px {x},{y}")
                        }
                    }
                }
            }
        }
        assert!(met > 20000, "only {met} pixels met");
    }

    /// One face of cell [0,0,0] facing +z, a ray from (0.5,0.5,3) along -z: t = 2.
    #[test]
    fn one_face_is_met_at_two() {
        let set: faces::Value = Arc::new(vec![Face { cell: [0, 0, 0], normal: [0, 0, 1], material: 1 }]);
        let mut node = Node { tmax: 1000.0, held: 0, faces: None, density: 2.0, grid: grid::Grid::default() };
        build(&mut node, &set);
        let cam = camera::Rays(vec![mr_core::Ray { origin: [0.5, 0.5, 3.0], dir: [0.0, 0.0, -1.0] }]);
        let got: Hit = hits(&node, [0, 0], [1, 1], &cam, &set, (Plain::NONE, Plain::NONE));
        assert_eq!((got.t, got.cell, got.material), (2.0, [0, 0, 0], 1));
    }
}
