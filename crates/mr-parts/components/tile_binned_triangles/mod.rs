//! Triangles seen through a camera by screen tiles: once a frame the triangles are binned into
//! tiles of `size` pixels by the pixels the camera bounds each to (`bin`, its state); each pixel
//! then meets only the triangles of its own tile (Möller and Trumbore: the ray's barycentric
//! coordinates, edges included, decided before any division; where one is within its rounding
//! of an edge, decided exactly by [`triangles::sides`]), the nearest by the computed t wins, of
//! equal ones the first listed (so of triangles met at one distance any, as t rounds). Seen
//! from both sides. A hit names the cell just behind its point along the ray
//! ([`ray_query::BEHIND`]) and the triangle's orientation turned towards the ray. Nothing hit:
//! `Hit::MISS`. Scalar only: the bins are lists of a length known only after the triangles are
//! counted, and WGSL here has no storage that grows in a pass of its own to make them in.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data::{self, View},
    field::{self, Field},
    ray_query::{self, Hit, Set},
    triangles::{self, Triangle, meet::{self, meet}},
};
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Write};

pub struct Node {
    tmax: f32,
    size: u32,
    /// The parts its hits hold.
    held: u32,
    /// Tiles across.
    across: u32,
    /// Per tile (row by row), the indices of the triangles bounded into it (`bin`).
    bins: Vec<Vec<u32>>,
}

/// The triangles binned into the tiles of the screen `view` gives the size of, from the
/// triangles and the camera alone; for scalar code built together (camera and triangles
/// compiled in where the build gives them as their providers' own values) and its node's own
/// `call` alike.
#[inline]
pub fn bin<C: Camera + ?Sized>(node: &mut Node, set: &triangles::Value, cam: &C, view: &View) {
    let screen = [view.w, view.h];
    let size = node.size.max(1);
    node.across = screen[0].div_ceil(size);
    let down = screen[1].div_ceil(size);
    node.bins.clear();
    node.bins.resize((node.across * down) as usize, vec![]);
    for (i, tri) in set.iter().enumerate() {
        let [x0, y0, x1, y1] = cam.bounds(&tri.corners, screen);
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

/// The nearest triangle of pixel `px`'s tile along its ray, for scalar code built together (the
/// camera compiled in where the build gives it as its provider's own value) and its node's own
/// `call` alike.
#[inline]
pub fn hits<O: Set, C: Camera + ?Sized>(
    node: &Node,
    px: [u32; 2],
    screen: [u32; 2],
    set: &triangles::Value,
    cam: &C,
) -> Hit<O> {
    let size = node.size.max(1);
    let ray = cam.ray(px, screen);
    let mut best: Option<(f32, &Triangle, bool)> = None;
    let Some(bin) = node.bins.get(((px[1] / size) * node.across + px[0] / size) as usize) else { return Hit::MISS };
    for &i in bin {
        let tri = &set[i as usize];
        let Some((t, facing)) = meet(tri, ray.origin, ray.dir, node.tmax) else { continue };
        if best.is_none_or(|(bt, ..)| t < bt) {
            best = Some((t, tri, facing));
        }
    }
    best.map_or(Hit::MISS, |(t, tri, facing)| {
        Hit::new(t, ray_query::cell_behind(&ray, t, ray_query::BEHIND), tri.material).orientation(|| {
            triangles::orientation32(meet::normal(tri), facing)
        })
    })
}
ray_query::holdings!(hits<C: Camera>(node: &Node, px: [u32; 2], screen: [u32; 2],
    set: &triangles::Value, cam: &C) -> Hit<O>);

impl ray_query::Holding for Node {
    fn run<S: Set>(&mut self, io: &mut Io) {
        let set: &triangles::Value = io.input(0);
        let cam: &camera::Value = io.input(1);
        let screen = io.extent;
        let out = Field::from_fn(io.extent, io.rows, |px| hits(self, px, screen, set, &**cam));
        io.put::<field::Value<Hit<S>>>(0, Arc::new(out));
    }
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            let set: triangles::Value = io.input::<triangles::Value>(0).clone();
            let cam: camera::Value = io.input::<camera::Value>(1).clone();
            let view = *io.input::<View>(2);
            bin(self, &set, &*cam, &view);
        } else {
            let held = self.held;
            ray_query::run(self, held, io)
        }
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![triangles::port("triangles"), camera::port("camera"), camera_data::port("view")],
        outputs: vec![field::parted::<ray_query::Hits>("hits").gives(ray_query::ORIENTATION)],
        knobs: vec![
            KnobDecl { name: "tmax", default: 1000.0, doc: "how far rays go", ..Default::default() },
            KnobDecl { name: "size", default: 16.0, doc: "the tiles' side in pixels", ..Default::default() },
        ],
        functions: vec![FnDecl {
            reads: vec![
                Read::Input { input: 0, how: Access::AtAny },
                Read::Input { input: 1, how: Access::Calls },
                Read::Input { input: 2, how: Access::AtAny },
            ],
            writes: vec![Write::State],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("bin", Domain::Once)
        }, FnDecl {
            reads: vec![
                Read::State,
                Read::Input { input: 0, how: Access::AtAny },
                Read::Input { input: 1, how: Access::Calls },
            ],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("hits", Domain::Grid(Extent { input: 2, shape: camera_data::pixels }))
        }],
        code: vec![("scalar", ray_query::holdings_code!("hits, bin", "hits"))],
        meta: &[("is", "technique")],
        cases: mr_core::Cases {
            // Of triangles met at one distance the one whose computed t rounds lower is hit (of
            // equal ones the first listed). Edges are its own (closed), not stated as kept: camera
            // rays meet edges too rarely for the check to tell closed from open.
            keeps: [("tie", "any"), ("plane", "miss")].map(|(case, mode)| mr_core::Keeps { case, mode, ..Default::default() }).to_vec(),
            ..Default::default()
        },
        ..Component::new(
            "The nearest triangle hit through each pixel, triangles binned into screen tiles.",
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
    use crate::edges::ray_query::Full;
    use camera::Pinhole;

    /// Tiled triangles equal the nearest of all triangles by the same test, over random
    /// triangles (some sharing corners), cameras and tile sizes.
    #[test]
    fn binned_triangles_equal_the_nearest_of_all() {
        let mut s = 11u64;
        let mut next = |m: u32| {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((s >> 33) as u32 % m) as f32
        };
        for round in 0..200 {
            let mut corners: Vec<[f32; 3]> = vec![];
            let set: Vec<Triangle> = (0..next(30) as usize + 1)
                .map(|_| {
                    let mut c = [[0.0; 3]; 3];
                    for p in &mut c {
                        *p = if !corners.is_empty() && next(3) == 0.0 {
                            corners[next(corners.len() as u32) as usize]
                        } else {
                            [next(9) - 4.0, next(9) - 4.0, next(9) - 4.0]
                        };
                        corners.push(*p);
                    }
                    Triangle { corners: c, material: 1 + next(5) as u16 }
                })
                .collect();
            let set: triangles::Value = Arc::new(set);
            let eye = [next(21) * 0.5 - 5.0, next(21) * 0.5 - 5.0, next(7) - 15.0];
            let cam = Pinhole::looking(eye, [0.0, 0.0, 1.0], 60.0 + next(30), 0.5);
            let view = View { w: 5 + next(20) as u32, h: 3 + next(20) as u32, ..View::EMPTY };
            let screen = [view.w, view.h];
            let mut node = Node { tmax: 1000.0, size: 1 + next(9) as u32, held: 0, across: 0, bins: vec![] };
            bin(&mut node, &set, &cam, &view);
            for y in 0..view.h {
                for x in 0..view.w {
                    let got: Hit<Full> = hits(&node, [x, y], screen, &set, &cam);
                    let ray = cam.ray([x, y], screen);
                    let mut want: Option<(f32, u16)> = None;
                    for tri in set.iter() {
                        if let Some((t, _)) = meet(tri, ray.origin, ray.dir, 1000.0)
                            && want.is_none_or(|(bt, _)| t < bt)
                        {
                            want = Some((t, tri.material));
                        }
                    }
                    assert_eq!((got.t, got.material), want.unwrap_or((0.0, 0)), "round {round} pixel {x} {y}");
                }
            }
        }
    }
}
