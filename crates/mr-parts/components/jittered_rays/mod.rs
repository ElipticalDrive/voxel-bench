//! Jittered primary rays: for every pixel, asks a ray query along a camera ray through a point
//! inside the pixel moved from its centre by a jitter chosen once per frame from `seed` and the
//! frame's number, the same for every pixel of the frame (as temporal antialiasing moves it).
//! The camera gives rays through pixel centres only, so the point is the centre of one of
//! `grid` x `grid` equal sub-pixels: the camera asked for pixel `[x * grid + jx, y * grid + jy]`
//! of a frame `grid` times as wide and high. Every camera answers for any frame, so this holds
//! for every camera. Lossy by design against the rays through the centres (the reference of
//! the type, `pixel_rays`): a jittered ray is another ray, its hit at another t, often in
//! another cell at edges; only with `grid` odd and the middle sub-pixel drawn is a frame exact.
//! Scalar only, as its pattern `pixel_rays`.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data,
    field,
    ray_query::{self, Finds, Held, Hit, Members, laid},
};
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Samplings, Write};
use crate::random::{self, hash};

pub struct Node {
    seed: u32,
    grid: u32,
    tmax: f32,
    /// The frame's number: how many frames `advance` began.
    frame: u32,
    /// The parts its hits hold.
    held: u32,
}

impl Node {
    /// The frame's sub-pixel, each of `0..grid`.
    fn jitter(&self) -> [u32; 2] {
        let s = random::of_frame(self.seed, self.frame);
        [s % self.grid, hash(s) % self.grid]
    }
}

/// A new frame begins: its jitter drawn.
#[inline]
pub fn advance(node: &mut Node) {
    node.frame = node.frame.wrapping_add(1);
}

/// `hits` per pixel, for scalar code built together (camera and query compiled in where the
/// build gives them as their providers' own values) and its node's own `call` alike.
#[inline]
pub fn hits<I: Members, O: Members, C: Camera + ?Sized, Q: Finds + ?Sized>(
    node: &Node,
    px: [u32; 2],
    extent: [u32; 2],
    cam: &C,
    query: &Q,
    (asks, gives): (I, O),
) -> Hit<O> {
    let (k, j) = (node.grid, node.jitter());
    let mut ray = cam.ray([px[0] * k + j[0], px[1] * k + j[1]], [extent[0] * k, extent[1] * k]);
    // The ray stands for its pixel of the frame, not of the finer grid it is cast through: its
    // footprint is the pixel's (asked of the camera only where the hits hold it).
    if gives.holds::<ray_query::Footprint>() {
        ray.cone = cam.ray(px, extent).cone;
    }
    ray_query::cast_placed(query, &ray, node.tmax, (asks, gives))
}
ray_query::holdings!(hits<C: Camera, Q: Finds>(node: &Node, px: [u32; 2], extent: [u32; 2],
    cam: &C, query: &Q) -> Hit<O>; sets);

impl Node {
    fn run(&self, io: &mut Io) {
        let held = Held::new(self.held);
        let cam: &camera::Value = io.input(0);
        let query = ray_query::input(io, 1);
        let screen = io.extent;
        let out = laid::HitField::from_fn(held, io.extent, io.rows, |px| {
            hits(self, px, screen, &**cam, &query, (held, held))
        });
        io.put::<laid::Value>(0, Arc::new(out));
    }
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            advance(self);
        } else {
            Node::run(self, io)
        }
    }
}

pub fn component() -> Component {
    let knob = |name, default, doc| KnobDecl { name, default, doc, ..Default::default() };
    let whole = |name, default, doc| KnobDecl { kind: mr_core::Numbers::Whole, ..knob(name, default, doc) };
    Component {
        inputs: vec![camera::port("camera"), ray_query::port("query"), camera_data::port("view")],
        outputs: vec![ray_query::casting(field::parted::<ray_query::Hits>("hits").carries("query"))],
        knobs: vec![
            whole("seed", 1.0, "which jitters"),
            whole("grid", 4.0, "sub-pixels along each axis a jitter chooses among (below 1 taken as 1: the centres, no jitter)"),
            knob("tmax", 1000.0, "how far rays go"),
        ],
        functions: vec![
            FnDecl {
                reads: vec![Read::State],
                writes: vec![Write::State],
                apis: vec!["scalar"],
                chooses: Some(Samplings { spread: 0.03 }),
                ..FnDecl::new("advance", Domain::Once)
            },
            FnDecl {
                reads: vec![Read::State, Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::Calls }],
                writes: vec![Write::Output { port: 0, how: Out::One }],
                apis: vec!["scalar"],
                ..FnDecl::new("hits", Domain::Grid(Extent { input: 2, shape: camera_data::pixels }))
            },
        ],
        code: vec![("scalar", ray_query::holdings_code!("hits", ["advance"], "hits", "query"))],
        meta: &[("is", "technique")],
        loss: mr_core::Loss::Design,
        ..Component::new(
            "The first hit along a camera ray through each pixel, moved inside it by a jitter drawn per frame.",
            mr_core::node_maker(|k| {
                let grid = (k.get("grid") as u32).max(1);
                Box::new(Node { seed: k.get("seed") as u32, grid, tmax: k.get("tmax") as f32, frame: 0, held: ray_query::held_out(k, 0) })
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::ray_query::{RayQuery, Set};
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
    fn each_frame_one_sub_pixel_for_every_pixel_and_grid_one_gives_the_centres() {
        let cam = Pinhole::looking([1.0, 2.0, 3.0], [4.0, 1.0, -2.0], 60.0, 0.25);
        let mut seen = std::collections::HashSet::new();
        for (seed, grid) in [(1, 4), (7, 3), (3, 1)] {
            let mut node = Node { seed, grid, tmax: 1000.0, frame: 0, held: 0 };
            for _ in 0..200 {
                advance(&mut node);
                let j = node.jitter();
                assert!(j[0] < grid && j[1] < grid);
                seen.insert((grid, j));
                for (px, screen) in [([0, 0], [7, 5]), ([6, 4], [7, 5]), ([3, 9], [16, 10])] {
                    let got: Hit<Full> = hits(&node, px, screen, &cam, &ray_query::Kept(Echo), (Full::NONE, Full::NONE));
                    // The finer grid's ray, the footprint its pixel's.
                    let fine = cam.ray([px[0] * grid + j[0], px[1] * grid + j[1]], [screen[0] * grid, screen[1] * grid]);
                    let want = crate::cone::Cast { cone: cam.ray(px, screen).cone, ..fine };
                    assert_eq!(got, Echo.cast(&want, 1000.0).expect("a hit").placed(&want));
                    if grid == 1 {
                        let ray = cam.ray(px, screen);
                        assert_eq!(got, Echo.cast(&ray, 1000.0).expect("a hit").placed(&ray));
                    }
                }
            }
        }
        // Every sub-pixel is drawn over 200 frames.
        assert_eq!(seen.len(), 16 + 9 + 1);
    }
}
