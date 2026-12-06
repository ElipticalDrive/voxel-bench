//! Blocks seen through a camera by a bounding volume hierarchy ([`tree`]): built over the
//! blocks whenever they change, walked per pixel's ray with a stack, nodes the ray does not
//! enter before the nearest hit so far passed by. Each block a leaf holds is entered by the slab
//! method as the blocks' reference enters it (`box_rays`: the face entered, of the cell of the
//! block it belongs to; at an edge or corner the face of least order), up to `tmax`; the nearest
//! wins, of equally near ones the first by the faces' shared order ([`faces::tie_key`]). A ray
//! starting inside a block does not meet it. Nothing hit: `Hit::MISS`. Scalar only, as the
//! reference: the tree is the node's state, made by code on the host.
mod known;
use crate::box_tree as tree;

use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data,
    blocks::{self, Block},
    faces::{self, Face},
    field::{self, Field},
    ray_query::{self, Hit, Set},
};
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Write};

pub struct Node {
    tmax: f32,
    /// The parts its hits hold.
    held: u32,
    /// The blocks the tree was built over.
    blocks: Option<blocks::Value>,
    tree: tree::Tree,
}

/// The tree over the blocks, built anew where they changed; for scalar code built together
/// and its node's own `call` alike.
#[inline]
pub fn build(node: &mut Node, set: &blocks::Value) {
    if node.blocks.as_ref().is_some_and(|b| **b == **set) {
        return;
    }
    let boxes: Vec<[[f32; 3]; 2]> = set
        .iter()
        .map(|b| {
            let lo = b.cell.map(|c| c as f32);
            [lo, [0, 1, 2].map(|a| lo[a] + b.extent[a] as f32)]
        })
        .collect();
    node.tree = tree::build(&boxes);
    node.blocks = Some(set.clone());
}

/// The nearest block along pixel `px`'s ray, of the blocks the tree was built over (its leaves
/// index them), for scalar code built together (the camera compiled in where the build gives
/// it as its provider's own value) and its node's own `call` alike.
#[inline]
pub fn hits<O: Set, C: Camera + ?Sized>(node: &Node, px: [u32; 2], screen: [u32; 2], cam: &C) -> Hit<O> {
    let set: &[Block] = node.blocks.as_deref().map_or(&[], |b| &b[..]);
    let ray = cam.ray(px, screen);
    let mut best: Option<(f32, Face)> = None;
    node.tree.walk(ray.origin, ray.dir, node.tmax, |i| {
        let b = &set[i as usize];
        if let Some((t, f)) = b.enter(ray.origin, ray.dir, node.tmax)
            .map(|(t, cell, normal)| (t, Face { cell, normal, material: b.material }))
            && best.is_none_or(|(bt, bf)| t < bt || (t == bt && faces::tie_key(&f) < faces::tie_key(&bf)))
        {
            best = Some((t, f));
        }
        best.map_or(f32::INFINITY, |b| b.0)
    });
    best.map_or(Hit::MISS, |(t, f)| Hit::new(t, f.cell, f.material).orientation(|| f.normal.map(f32::from)))
}
ray_query::holdings!(hits<C: Camera>(node: &Node, px: [u32; 2], screen: [u32; 2], cam: &C) -> Hit<O>);

impl ray_query::Holding for Node {
    fn run<S: Set>(&mut self, io: &mut Io) {
        Node::run::<S>(self, io)
    }
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            let set: blocks::Value = io.input::<blocks::Value>(1).clone();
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
        let screen = io.extent;
        let out = Field::from_fn(io.extent, io.rows, |px| hits(self, px, screen, &**cam));
        io.put::<field::Value<Hit<O>>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![camera::port("camera"), blocks::port("blocks"), camera_data::port("view")],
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
                reads: vec![Read::State, Read::Input { input: 0, how: Access::Calls }],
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
            "The nearest block entered through each pixel, through a bounding volume hierarchy.",
            mr_core::node_maker(|k| {
                let held = ray_query::held_out(k, 0);
                Box::new(Node { tmax: k.get("tmax") as f32, held, blocks: None, tree: tree::Tree::default() })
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

    /// Through the tree each pixel holds the brute-force nearest entry by the shared order,
    /// over random blocks (touching ones included) and cameras.
    #[test]
    fn the_tree_answers_as_every_block_tried() {
        let mut s = 7u64;
        let mut met = 0;
        for round in 0..300 {
            let mut r = |m: u32| (next(&mut s) % m) as i32;
            // A cell is covered at most once: a block overlapping one kept is left out.
            let mut set: Vec<Block> = vec![];
            for _ in 0..r(120) + 1 {
                let b = Block {
                    cell: [r(9) - 4, r(9) - 4, r(9) - 4],
                    extent: [1 + r(3) as u32, 1 + r(3) as u32, 1 + r(3) as u32],
                    material: 1 + r(5) as u16,
                };
                let apart = |c: &Block| (0..3).any(|a| b.cell[a] >= c.cell[a] + c.extent[a] as i32 || c.cell[a] >= b.cell[a] + b.extent[a] as i32);
                if set.iter().all(apart) {
                    set.push(b);
                }
            }
            let set: blocks::Value = Arc::new(set);
            let eye = [r(31) as f32 * 0.5 - 7.5, r(31) as f32 * 0.5 - 7.5, r(31) as f32 * 0.5 - 7.5];
            let forward = math::normalize(math::sub([0.5, 0.25, 0.0], eye));
            let right = math::normalize(math::cross(forward, [0.0, 1.0, 0.0]));
            let up = math::cross(right, forward);
            let cam = Pinhole { eye, forward, right, up, half: 0.6, shift: 0.0 };
            let view = View { w: 37, h: 23, ..View::EMPTY };
            let mut node = Node { tmax: 1000.0, held: 0, blocks: None, tree: tree::Tree::default() };
            build(&mut node, &set);
            for y in 0..view.h {
                for x in 0..view.w {
                    let got: Hit = hits(&node, [x, y], [view.w, view.h], &cam);
                    let ray = cam.ray([x, y], [view.w, view.h]);
                    let want = set
                        .iter()
                        .filter_map(|b| b.enter(ray.origin, ray.dir, 1000.0).map(|(t, cell, normal)| (t, Face { cell, normal, material: b.material })))
                        .min_by(|a, b| a.0.total_cmp(&b.0).then(faces::tie_key(&a.1).cmp(&faces::tie_key(&b.1))));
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
}
