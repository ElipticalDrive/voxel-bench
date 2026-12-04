//! The reference of the tiles still to ask (hits of the frame before + changes + camera + view
//! -> tiles), pixel by pixel: the screen in blocks of `size` pixels (the last row and column
//! cut), row by row. A pixel is known sky where its block was asked the frame before and the
//! hits given (the frame before's) are empty there; where the view's words differ from the frame
//! before's no pixel is sky and every block is asked; a changed cell's box, bounded through the
//! camera, forgets the sky of its pixels and asks the blocks it touches; block b is asked where
//! b % `period` equals the count of frames before % `period`; and a block holding a pixel empty
//! and not sky is asked. Hits not of the view's size count as empty everywhere.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data::{self, View},
    field,
    ray_query::{self, Hit, Set},
    tiles::{self, Tile},
    world_changes,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Read, Write};

#[derive(Default)]
struct Node {
    size: u32,
    period: u32,
    held: u32,
    sky: Vec<bool>,
    asked: Vec<bool>,
    view: Option<View>,
    frame: u32,
}

fn same(a: &View, b: &View) -> bool {
    let f = |v: &View| [v.eye, v.target].concat().into_iter().chain([v.fov, v.shift]).map(f32::to_bits).chain([v.w, v.h]).collect::<Vec<_>>();
    f(a) == f(b)
}

impl ray_query::Holding for Node {
    fn run<S: Set>(&mut self, io: &mut Io) {
        let hits: &field::Value<Hit<S>> = io.input(0);
        let changes: &world_changes::Value = io.input(1);
        let cam: &camera::Value = io.input(2);
        let view = *io.input::<View>(3);
        let (w, h, s) = (view.w, view.h, self.size.max(1));
        let nbx = w.div_ceil(s);
        let blocks = (nbx * h.div_ceil(s)) as usize;
        let n = (w * h) as usize;
        let block_of = |p: usize| ((p as u32 / w) / s * nbx + (p as u32 % w) / s) as usize;
        if self.sky.len() != n || self.asked.len() != blocks {
            self.sky = vec![false; n];
            self.asked = vec![false; blocks];
        }
        let empty: Vec<bool> = (0..n).map(|p| hits.values.len() != n || hits.values[p].material == 0).collect();
        for p in 0..n {
            if self.asked[block_of(p)] {
                self.sky[p] = empty[p];
            }
        }
        let moved = !self.view.is_some_and(|v| same(&v, &view));
        self.view = Some(view);
        let mut ask = vec![moved; blocks];
        if moved {
            self.sky = vec![false; n];
        }
        for c in changes.iter() {
            let corners: Vec<[f32; 3]> = (0..8).map(|k| [0, 1, 2].map(|a| (c.cell[a] + (k >> a & 1)) as f32)).collect();
            let [x0, y0, x1, y1] = cam.bounds(&corners, [w, h]);
            for (p, sky) in self.sky.iter_mut().enumerate() {
                let (x, y) = (p as u32 % w, p as u32 / w);
                if x >= x0 && x < x1 && y >= y0 && y < y1 {
                    *sky = false;
                }
            }
            for (b, a) in ask.iter_mut().enumerate() {
                let (bx, by) = (b as u32 % nbx, b as u32 / nbx);
                if bx * s < x1 && x0 < (bx + 1) * s && by * s < y1 && y0 < (by + 1) * s && x0 < x1 && y0 < y1 {
                    *a = true;
                }
            }
        }
        for (b, a) in ask.iter_mut().enumerate() {
            if self.period > 0 && b as u32 % self.period == self.frame % self.period {
                *a = true;
            }
        }
        for p in 0..n {
            if empty[p] && !self.sky[p] {
                ask[block_of(p)] = true;
            }
        }
        self.frame += 1;
        self.asked = ask;
        let out: Vec<Tile> = (0..blocks)
            .filter(|&b| self.asked[b])
            .map(|b| {
                let (bx, by) = (b as u32 % nbx, b as u32 / nbx);
                Tile { x0: bx * s, y0: by * s, x1: ((bx + 1) * s).min(w), y1: ((by + 1) * s).min(h) }
            })
            .collect();
        io.put::<tiles::Value>(0, Arc::new(out));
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
        inputs: vec![field::parted::<ray_query::Hits>("hits"), world_changes::port("changes"), camera::port("camera"), camera_data::port("view")],
        outputs: vec![tiles::port("tiles")],
        knobs: vec![
            KnobDecl { name: "size", default: 8.0, doc: "the side of a block, pixels", ..Default::default() },
            KnobDecl { name: "period", default: 8.0, doc: "one block in this many asked each frame in turn (0: none)", ..Default::default() },
        ],
        functions: vec![FnDecl {
            reads: vec![
                Read::Input { input: 0, how: Access::AtAny },
                Read::Input { input: 1, how: Access::AtAny },
                Read::Input { input: 2, how: Access::Calls },
                Read::Input { input: 3, how: Access::AtAny },
                Read::State,
            ],
            writes: vec![Write::State, Write::Output { port: 0, how: Out::Emit }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("holes", Domain::Once)
        }],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: blocks asked pixel by pixel where the frame before left a hole, the view changed, a changed cell is seen, or one in period in turn.",
            mr_core::node_maker(|k| Box::new(Node { size: k.get("size") as u32, period: k.get("period") as u32, held: ray_query::held_in(k, 0), ..Node::default() })),
        )
    }
}

mod known {
    //! Known answers, derived by hand on a screen of 16 x 8 pixels in blocks of 8 (the knobs'
    //! defaults; A: x 0..8, B: x 8..16), period 8 (block 0 asked in frame 0, block 1 in frame 1,
    //! none after up to frame 8). The camera bounds every box to pixel x 12, y 0 (in B).
    use super::*;
    use crate::edges::ray_query::Full;
    use mr_core::known::{Expect, Frame, Known, given};
    use mr_core::{Ray, Vec3};

    struct Fixed;

    impl Camera for Fixed {
        fn ray(&self, _: [u32; 2], _: [u32; 2]) -> Ray {
            Ray { origin: [0.0; 3], dir: [0.0, 0.0, 1.0] }
        }
        fn bounds(&self, _: &[Vec3], _: [u32; 2]) -> [u32; 4] {
            [12, 0, 13, 1]
        }
    }

    const VIEW: View = View { w: 16, h: 8, ..View::EMPTY };
    const A: Tile = Tile { x0: 0, y0: 0, x1: 8, y1: 8 };
    const B: Tile = Tile { x0: 8, y0: 0, x1: 16, y1: 8 };

    fn frame(drawn: impl Fn(u32, u32) -> bool, changes: &[[i32; 3]], view: View, want: Vec<Tile>) -> Frame {
        let hit = Hit::<Full>::new(1.0, [0; 3], 1);
        let hits = (0..128).map(|p| if drawn(p % 16, p / 16) { hit } else { Hit::MISS }).collect();
        let changes: world_changes::Value = Arc::new(changes.iter().map(|&cell| world_changes::Change { cell, material: 1 }).collect());
        let cam: camera::Value = Arc::new(Fixed);
        Frame {
            inputs: vec![given(Arc::new(field::Field { values: hits })), given(changes), given(cam), given(view)],
            expect: vec![Some(Expect::asked(move |got: &tiles::Value| {
                if **got == want { vec![] } else { vec![format!("{got:?}, expected {want:?}")] }
            }))],
        }
    }

    pub fn answers() -> Vec<Known> {
        let moved = View { eye: [1.0, 0.0, 0.0], ..VIEW };
        vec![Known {
            name: "holes asked, sky remembered, a move and a change ask again",
            frames: vec![
                // Nothing drawn, a first view: both blocks.
                frame(|_, _| false, &[], VIEW, vec![A, B]),
                // Both were asked; A drawn but (0, 0), B empty: (0, 0) and all of B now sky;
                // block 1 by the period: B.
                frame(|x, y| x < 8 && (x, y) != (0, 0), &[], VIEW, vec![B]),
                // B asked, still empty: sky. A not asked: (0, 0) stays sky. Nothing.
                frame(|x, y| x < 8 && (x, y) != (0, 0), &[], VIEW, vec![]),
                // (1, 0) no longer drawn and not sky: A.
                frame(|x, y| x < 8 && y + x > 1, &[], VIEW, vec![A]),
                // A change seen at (12, 0) in B: B, that pixel no longer sky; A asked last frame
                // and its two empty pixels now sky: nothing more.
                frame(|x, y| x < 8 && y + x > 1, &[[0, 0, 0]], VIEW, vec![B]),
                // The view moved: both, though nothing is a hole.
                frame(|_, _| true, &[], moved, vec![A, B]),
            ],
        }]
    }
}
