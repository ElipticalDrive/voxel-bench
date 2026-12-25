//! Checkerboard primary rays: half the pixels cast, in a checkerboard alternating by frame, each
//! uncast pixel given the hit of its horizontal neighbour cast in the same frame. Pixels are
//! taken in pairs along x (`2k`, `2k + 1`); of each pair the pixel of parity `(y + frame) % 2`
//! is cast and its hit written to both. The last pair of a row of odd width has one pixel: it is
//! always cast. Lossy by design against the rays through every pixel (the reference of the
//! type, `pixel_rays`): an uncast pixel holds its neighbour's hit (another t, another cell at
//! edges); the cast half is exact. The fill uses the current frame only: a fill from the frame
//! before (temporal) would read hits of an older camera, which the type cannot say. Scalar only,
//! as its pattern `pixel_rays`.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data::{self, View},
    field,
    ray_query::{self, Finds, Held, Hit, Members, laid},
};
use mr_core::{Access, Combine, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Samplings, Write};

pub struct Node {
    tmax: f32,
    /// The frame's number: how many frames `advance` began.
    frame: u32,
    /// The parts its hits hold.
    held: u32,
}

/// The grid of one index per pair of pixels along x.
static PAIRS: mr_core::Shape = mr_core::Shape::new(|words| {
    let v = View::of(words);
    [v.w.div_ceil(2), v.h]
});

/// A new frame begins: the other half of the pixels is cast.
#[inline]
pub fn advance(node: &mut Node) {
    node.frame = node.frame.wrapping_add(1);
}

/// Pair `px` (pixels `2 px[0]`, `2 px[0] + 1` of row `px[1]`): the pixel of this frame's parity
/// cast, its hit scattered to both; for scalar code built together (camera and query compiled
/// in where the build gives them as their providers' own values) and its node's own `call`
/// alike.
#[inline]
#[allow(clippy::too_many_arguments)]
pub fn hits<I: Members, O: Members, C: Camera + ?Sized, Q: Finds + ?Sized>(
    node: &Node,
    px: [u32; 2],
    _: [u32; 2],
    cam: &C,
    query: &Q,
    view: &View,
    hits: &mut Vec<(u32, f32, Hit<O>)>,
    sets: (I, O),
) {
    let (screen, x0, y) = ([view.w, view.h], px[0] * 2, px[1]);
    let cast = x0 + (y.wrapping_add(node.frame) & 1);
    let cast = if cast < screen[0] { cast } else { x0 };
    let hit = ray_query::cast_placed(query, &cam.ray([cast, y], screen), node.tmax, sets);
    hits.extend((x0..(x0 + 2).min(screen[0])).map(|x| (y * screen[0] + x, 0.0, hit)));
}
ray_query::holdings!(hits<C: Camera, Q: Finds>(node: &Node, px: [u32; 2], extent: [u32; 2],
    cam: &C, query: &Q, view: &View, hits: &mut Vec<(u32, f32, Hit<O>)>); sets);

impl Node {
    fn run(&self, io: &mut Io) {
        let held = Held::new(self.held);
        let cam: &camera::Value = io.input(0);
        let query = ray_query::input(io, 1);
        let view: &View = io.input(2);
        let mut values = vec![Hit::miss(held); view.w as usize * view.h as usize];
        let (grid, mut landed) = (PAIRS.of(&view.words()), vec![]);
        for y in 0..grid[1] {
            for k in 0..grid[0] {
                hits(self, [k, y], grid, &**cam, &query, view, &mut landed, (held, held));
                for (i, _, hit) in landed.drain(..) {
                    values[i as usize] = hit;
                }
            }
        }
        io.put::<laid::Value>(0, Arc::new(laid::HitField::of(held.bits(), &values)));
    }
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            advance(self);
        } else {
            self.run(io)
        }
    }
}

pub type Is<'s> = crate::nodes::query_hits::QueryHits<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![camera::port("camera"), ray_query::port("query"), camera_data::port("view")],
        outputs: vec![ray_query::casting(field::parted::<ray_query::Hits>("hits").carries("query"))],
        knobs: vec![KnobDecl { name: "tmax", default: Some(1000.0), doc: "how far rays go", ..Default::default() }],
        functions: vec![
            FnDecl {
                reads: vec![Read::State],
                writes: vec![Write::State],
                apis: vec!["scalar"],
                chooses: Some(Samplings { spread: 0.01 }),
                ..FnDecl::new("advance", Domain::Once)
            },
            FnDecl {
                reads: vec![
                    Read::State,
                    Read::Input { input: 0, how: Access::Calls },
                    Read::Input { input: 1, how: Access::Calls },
                    Read::Input { input: 2, how: Access::AtAny },
                ],
                writes: vec![Write::Output { port: 0, how: Out::Scatter(Combine::Unique, Extent { input: 2, shape: &camera_data::PIXELS }) }],
                apis: vec!["scalar"],
                ..FnDecl::new("hits", Domain::Grid(Extent { input: 2, shape: &PAIRS }))
            },
        ],
        code: vec![("scalar", ray_query::holdings_code!("hits", ["advance"], "hits", "query"))],
        meta: &[("is", "technique")],
        loss: mr_core::Loss::Design,
        ..Component::new(
            "The first hit along the camera's ray through half the pixels, a checkerboard alternating by frame, each other pixel given its cast neighbour's.",
            mr_core::node_maker(|k| Box::new(Node { tmax: k.get("tmax") as f32, frame: 0, held: ray_query::held_out(k, 0) })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::ray_query::{Set};
    use crate::edges::ray_query::RayQuery;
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
    fn half_the_pixels_cast_alternating_by_frame_the_rest_their_neighbours() {
        let cam = Pinhole::looking([1.0, 2.0, 3.0], [4.0, 1.0, -2.0], 70.0, -0.5);
        let mut node = Node { tmax: 1000.0, frame: 0, held: 0 };
        for (w, h) in [(7, 5), (8, 3), (1, 4), (2, 1)] {
            let view = View { w, h, ..View::EMPTY };
            let grid = PAIRS.of(&view.words());
            assert_eq!(grid, [w.div_ceil(2), h]);
            let mut cast_ever = vec![false; (w * h) as usize];
            for _ in 0..2 {
                advance(&mut node);
                let mut out = vec![None; (w * h) as usize];
                for y in 0..h {
                    for k in 0..grid[0] {
                        let mut landed = vec![];
                        hits(&node, [k, y], grid, &cam, &ray_query::Kept(Echo), &view, &mut landed, (Full::NONE, Full::NONE));
                        for (i, _, hit) in landed {
                            assert!(out[i as usize].replace(hit).is_none(), "pixel {i} written twice");
                        }
                    }
                }
                let at = |x: u32, y: u32| {
                    let ray = cam.ray([x, y], [w, h]);
                    Echo.cast(&ray, 1000.0).map(|h| h.placed(&ray))
                };
                let mut exact = 0;
                for y in 0..h {
                    for x in 0..w {
                        let got = out[(y * w + x) as usize].expect("every pixel written");
                        let partner = if x % 2 == 0 { (x + 1).min(w - 1) } else { x - 1 };
                        if Some(got) == at(x, y) {
                            exact += 1;
                            cast_ever[(y * w + x) as usize] = true;
                        } else {
                            assert_eq!(Some(got), at(partner, y), "pixel {x} {y} of {w} x {h}");
                        }
                    }
                }
                // Each pair cast once: half the pixels, the last of an odd row whole.
                assert_eq!(exact, h * (w / 2 + w % 2));
            }
            // Over two frames every pixel is cast.
            assert!(cast_ever.iter().all(|c| *c), "{w} x {h}");
        }
    }
}
