//! Primary rays at half resolution along each axis: one ray per block of 2 x 2 pixels, through
//! the centre of its top left pixel, its hit written to every pixel of the block (the nearest
//! upscale; blocks at the right and bottom edges of a frame of odd size are cut to it). Lossy by
//! design against the rays through every pixel (the reference of the type, `pixel_rays`): a
//! quarter of the pixels is exact, the others hold their block's hit (another t, another cell at
//! edges). Scalar only, as its pattern `pixel_rays`.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data::{self, View},
    field::{self, Field},
    ray_query::{self, Hit, RayQuery, Set},
};
use mr_core::{Access, Combine, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Write};

pub struct Node {
    tmax: f32,
    /// The parts its hits hold.
    held: u32,
}

/// The grid of one index per block of 2 x 2 pixels.
fn blocks(words: &[u32]) -> [u32; 2] {
    let v = View::of(words);
    [v.w.div_ceil(2), v.h.div_ceil(2)]
}

/// Block `px` (pixels `2 px` to `2 px + 1` along each axis): its top left pixel cast, the hit
/// scattered to the block's pixels in the frame; for scalar code built together (camera and
/// query compiled in where the build gives them as their providers' own values) and its node's
/// own `call` alike.
#[inline]
#[allow(clippy::too_many_arguments)]
pub fn hits<I: Set, O: Set, C: Camera + ?Sized, Q: RayQuery<I> + ?Sized>(
    node: &Node,
    px: [u32; 2],
    _: [u32; 2],
    cam: &C,
    query: &Q,
    view: &View,
    hits: &mut Vec<(u32, f32, Hit<O>)>,
) {
    let (screen, x0, y0) = ([view.w, view.h], px[0] * 2, px[1] * 2);
    let hit = ray_query::cast_placed(query, &cam.ray([x0, y0], screen), node.tmax);
    for y in y0..(y0 + 2).min(screen[1]) {
        hits.extend((x0..(x0 + 2).min(screen[0])).map(|x| (y * screen[0] + x, 0.0, hit)));
    }
}
ray_query::holdings!(hits<C: Camera, Q: RayQuery<I>>(node: &Node, px: [u32; 2], extent: [u32; 2],
    cam: &C, query: &Q, view: &View, hits: &mut Vec<(u32, f32, Hit<O>)>));

impl Node {
    fn run<O: Set>(&self, io: &mut Io) {
        let cam: &camera::Value = io.input(0);
        let query = ray_query::input::<O>(io, 1);
        let view: &View = io.input(2);
        let mut values = vec![Hit::<O>::MISS; view.w as usize * view.h as usize];
        let (grid, mut landed) = (blocks(&view.words()), vec![]);
        for by in 0..grid[1] {
            for bx in 0..grid[0] {
                hits::<O, O, _, _>(self, [bx, by], grid, &**cam, &*query, view, &mut landed);
                for (i, _, hit) in landed.drain(..) {
                    values[i as usize] = hit;
                }
            }
        }
        io.put::<field::Value<Hit<O>>>(0, Arc::new(Field { values }));
    }
}

impl ray_query::Holding for Node {
    fn run<S: Set>(&mut self, io: &mut Io) {
        Node::run::<S>(self, io)
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.held;
        ray_query::run(self, held, io)
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![camera::port("camera"), ray_query::port("query"), camera_data::port("view")],
        outputs: vec![field::parted::<ray_query::Hits>("hits").carries("query").gives(ray_query::PLACE).gives(ray_query::DIRECTION)],
        knobs: vec![KnobDecl { name: "tmax", default: 1000.0, doc: "how far rays go", ..Default::default() }],
        functions: vec![FnDecl {
            reads: vec![
                Read::Input { input: 0, how: Access::Calls },
                Read::Input { input: 1, how: Access::Calls },
                Read::Input { input: 2, how: Access::AtAny },
            ],
            writes: vec![Write::Output { port: 0, how: Out::Scatter(Combine::Unique, Extent { input: 2, shape: camera_data::pixels }) }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("hits", Domain::Grid(Extent { input: 2, shape: blocks }))
        }],
        code: vec![("scalar", ray_query::holdings_code!("hits", "hits", "query"))],
        meta: &[("is", "technique")],
        loss: mr_core::Loss::Design,
        ..Component::new(
            "The first hit along the camera's ray through the top left pixel of each block of 2 x 2, given to the block.",
            mr_core::node_maker(|k| Box::new(Node { tmax: k.get("tmax") as f32, held: ray_query::held_out(k, 0) })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::camera::Pinhole;
    use crate::edges::ray_query::Full;
    use mr_core::Ray;

    /// A query answering every ray with a hit naming its direction's bits.
    struct Echo;

    impl RayQuery<Full> for Echo {
        fn cast(&self, ray: &Ray, _: f32) -> Option<Hit<Full>> {
            let c = ray.dir.map(|d| d.to_bits() as i32);
            Some(ray_query::axis_hit(1.0, c, [0, 0, 1], 1))
        }
    }

    #[test]
    fn each_pixel_holds_the_hit_of_its_block_s_top_left_pixel() {
        let cam = Pinhole::looking([1.0, 2.0, 3.0], [4.0, 1.0, -2.0], 70.0, 0.5);
        let node = Node { tmax: 1000.0, held: 0 };
        for (w, h) in [(7, 5), (8, 4), (1, 1), (3, 1), (1, 6)] {
            let view = View { w, h, ..View::EMPTY };
            let grid = blocks(&view.words());
            let mut out = vec![None; (w * h) as usize];
            for by in 0..grid[1] {
                for bx in 0..grid[0] {
                    let mut landed = vec![];
                    hits::<Full, Full, _, _>(&node, [bx, by], grid, &cam, &Echo, &view, &mut landed);
                    for (i, _, hit) in landed {
                        assert!(out[i as usize].replace(hit).is_none(), "pixel {i} written twice");
                    }
                }
            }
            for y in 0..h {
                for x in 0..w {
                    let ray = cam.ray([x & !1, y & !1], [w, h]);
                    let want = Echo.cast(&ray, 1000.0).map(|h| h.placed(&ray));
                    assert_eq!(out[(y * w + x) as usize], want, "pixel {x} {y} of {w} x {h}");
                }
            }
        }
    }
}
