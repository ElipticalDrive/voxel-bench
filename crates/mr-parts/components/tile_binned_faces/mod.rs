//! Faces seen through a camera by screen tiles: once a frame the faces are binned into tiles of
//! `size` pixels by the pixels the camera bounds each to (`bin`, its state); each pixel then
//! meets only the faces of its own tile, the nearest wins, of equally near ones the first by
//! the faces' shared order. Back faces are skipped. Nothing hit: `Hit::MISS`. Scalar only: the
//! bins are lists of a length known only after the faces are counted, and WGSL here has no
//! storage that grows in a pass of its own to make them in.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data::{self, View},
    faces::{self, Face},
    field::{self, Field},
    ray_query::{self, Hit, Set},
};
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Write};

pub struct Node {
    tmax: f32,
    size: u32,
    /// The parts its hits hold.
    held: u32,
    /// Tiles across.
    across: u32,
    /// Per tile (row by row), the indices of the faces bounded into it (`bin`).
    bins: Vec<Vec<u32>>,
}

/// The face's four corners.
fn corners(face: &Face) -> [[f32; 3]; 4] {
    let a = face.axis();
    let (b, c) = ((a + 1) % 3, (a + 2) % 3);
    let base = face.cell.map(|v| v as f32);
    let plane = base[a] + (face.normal[a] > 0) as i32 as f32;
    [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]].map(|[u, v]| {
        let mut p = base;
        p[a] = plane;
        p[b] += u;
        p[c] += v;
        p
    })
}

/// The faces binned into the tiles of the screen `view` gives the size of, from the faces and
/// the camera alone; for scalar code built together (camera and faces compiled in where the
/// build gives them as their providers' own values) and its node's own `call` alike.
#[inline]
pub fn bin<C: Camera + ?Sized>(node: &mut Node, cam: &C, set: &faces::Value, view: &View) {
    let screen = [view.w, view.h];
    let size = node.size.max(1);
    node.across = screen[0].div_ceil(size);
    let down = screen[1].div_ceil(size);
    node.bins.clear();
    node.bins.resize((node.across * down) as usize, vec![]);
    for (i, face) in set.iter().enumerate() {
        let [x0, y0, x1, y1] = cam.bounds(&corners(face), screen);
        if x0 >= x1 || y0 >= y1 {
            continue;
        }
        for ty in y0 / size..=(y1 - 1) / size {
            for tx in x0 / size..=(x1 - 1) / size {
                node.bins[(ty * node.across + tx) as usize].push(i as u32);
            }
        }
    }
}

/// The nearest face of pixel `px`'s tile along its ray, for scalar code built together (the
/// camera compiled in where the build gives it as its provider's own value) and its node's own
/// `call` alike.
#[inline]
pub fn hits<O: Set, C: Camera + ?Sized>(
    node: &Node,
    px: [u32; 2],
    screen: [u32; 2],
    cam: &C,
    set: &faces::Value,
) -> Hit<O> {
    let size = node.size.max(1);
    let ray = cam.ray(px, screen);
    let mut best: Option<(f32, &Face)> = None;
    for &i in &node.bins[((px[1] / size) * node.across + px[0] / size) as usize] {
        let f = &set[i as usize];
        let Some(t) = faces::meet(f, ray.origin, ray.dir).filter(|&t| t <= node.tmax) else { continue };
        if best.is_none_or(|(bt, bf)| t < bt || (t == bt && faces::tie_key(f) < faces::tie_key(bf))) {
            best = Some((t, f));
        }
    }
    best.map_or(Hit::MISS, |(t, f)| {
        Hit::new(t, f.cell, f.material).orientation(|| f.normal.map(f32::from))
    })
}
ray_query::holdings!(hits<C: Camera>(node: &Node, px: [u32; 2], screen: [u32; 2], cam: &C,
    set: &faces::Value) -> Hit<O>);

impl ray_query::Holding for Node {
    fn run<S: Set>(&mut self, io: &mut Io) {
        Node::run::<S>(self, io)
    }
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            let cam: camera::Value = io.input::<camera::Value>(0).clone();
            let set: faces::Value = io.input::<faces::Value>(1).clone();
            let view = *io.input::<View>(2);
            bin(self, &*cam, &set, &view);
        } else {
            let held = self.held;
            ray_query::run(self, held, io)
        }
    }
}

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
        outputs: vec![field::parted::<ray_query::Hits>("hits").gives(ray_query::ORIENTATION)],
        knobs: vec![
            KnobDecl { name: "tmax", default: 1000.0, doc: "how far rays go", ..Default::default() },
            KnobDecl { name: "size", default: 16.0, doc: "the tiles' side in pixels", ..Default::default() },
        ],
        functions: vec![FnDecl {
            reads: vec![
                Read::Input { input: 0, how: Access::Calls },
                Read::Input { input: 1, how: Access::AtAny },
                Read::Input { input: 2, how: Access::AtAny },
            ],
            writes: vec![Write::State],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("bin", Domain::Once)
        }, FnDecl {
            reads: vec![
                Read::State,
                Read::Input { input: 0, how: Access::Calls },
                Read::Input { input: 1, how: Access::AtAny },
            ],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("hits", Domain::Grid(Extent { input: 2, shape: camera_data::pixels }))
        }],
        code: vec![("scalar", ray_query::holdings_code!("hits, bin", "hits"))],
        meta: &[("is", "technique")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "The nearest front face hit through each pixel, faces binned into screen tiles.",
            mr_core::node_maker(|k| {
                let size = k.get("size").max(1.0) as u32;
                let held = ray_query::held_out(k, 0);
                Box::new(Node { tmax: k.get("tmax") as f32, size, held, across: 0, bins: vec![] })
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use camera::Pinhole;
    use mr_core::math;

    fn next(s: &mut u64) -> u32 {
        *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (*s >> 33) as u32
    }

    /// Tiled faces equal the brute-force nearest by the shared order, over random faces,
    /// cameras and tile sizes (ties among coplanar faces' edges included).
    #[test]
    fn binned_faces_equal_the_nearest_of_all() {
        let mut s = 7u64;
        for round in 0..300 {
            let mut r = |m: u32| (next(&mut s) % m) as i32;
            let set: Vec<Face> = (0..r(40) + 1)
                .map(|_| {
                    let mut normal = [0i8; 3];
                    normal[r(3) as usize] = if r(2) == 0 { 1 } else { -1 };
                    Face { cell: [r(7) - 3, r(7) - 3, r(7) - 3], normal, material: 1 + r(5) as u16 }
                })
                .collect();
            let set: faces::Value = Arc::new(set);
            let eye = [r(21) as f32 * 0.5 - 5.0, r(21) as f32 * 0.5 - 5.0, r(21) as f32 * 0.5 - 5.0];
            let forward = math::normalize(math::sub([0.5, 0.25, 0.0], eye));
            let right = math::normalize(math::cross(forward, [0.0, 1.0, 0.0]));
            let up = math::cross(right, forward);
            let cam = Pinhole { eye, forward, right, up, half: 0.6, shift: 0.0 };
            let view = View { w: 37, h: 23, ..View::EMPTY };
            let mut node = Node { tmax: 1000.0, size: 1 + (round % 9) as u32 * 3, held: 0, across: 0, bins: vec![] };
            bin(&mut node, &cam, &set, &view);
            for y in 0..view.h {
                for x in 0..view.w {
                    let got: Hit = hits(&node, [x, y], [view.w, view.h], &cam, &set);
                    let ray = cam.ray([x, y], [view.w, view.h]);
                    let want = set
                        .iter()
                        .filter_map(|f| faces::meet(f, ray.origin, ray.dir).filter(|&t| t <= 1000.0).map(|t| (t, f)))
                        .min_by(|a, b| a.0.total_cmp(&b.0).then(faces::tie_key(a.1).cmp(&faces::tie_key(b.1))));
                    match want {
                        None => assert_eq!(got.material, 0, "round {round} px {x},{y}"),
                        Some((t, f)) => {
                            assert_eq!((got.t, got.cell, got.material), (t, f.cell, f.material), "round {round} px {x},{y}")
                        }
                    }
                }
            }
        }
    }
}
