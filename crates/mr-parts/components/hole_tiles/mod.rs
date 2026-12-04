//! The blocks of the screen (squares of `size` pixels, the last row and column cut) still to
//! ask, from the hits drawn the frame before (wired back by a late edge: in the first frame, and
//! after the view's size changed, a grid of misses). A pixel drawn empty is a hole unless it is
//! known sky: a pixel of a block asked the frame before and still drawn empty is remembered as
//! sky. A block is asked where it holds a hole; where the view changed since the frame before
//! (every block, the sky forgotten); where a cell the world changed this frame is seen through
//! the camera (its box's bounds: the blocks they touch, their sky forgotten); and one block in
//! `period` each frame, in turn (so what it draws is met again; 0: none). Its state: the sky,
//! the blocks asked, the view and a count of frames. The blocks given in order, row by row.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data::{self, View},
    field,
    ray_query::{self, Hit, Set},
    tiles::{self, Tile},
    world_changes::{self, Change},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Read, Write};

#[derive(Default)]
pub struct Node {
    size: u32,
    period: u32,
    /// The parts its hits hold.
    held: u32,
    /// The screen the state is of.
    screen: [u32; 2],
    /// Per pixel: known sky.
    sky: Vec<bool>,
    /// Per block, row by row: asked the frame before.
    asked: Vec<bool>,
    /// The view of the frame before, its words.
    view: Option<[u32; 10]>,
    frame: u64,
}

fn words(v: &View) -> [u32; 10] {
    let f = [v.eye[0], v.eye[1], v.eye[2], v.target[0], v.target[1], v.target[2], v.fov, v.shift];
    let mut w = [0; 10];
    for (k, x) in f.iter().enumerate() {
        w[k] = x.to_bits();
    }
    (w[8], w[9]) = (v.w, v.h);
    w
}

/// A cell's box's eight corners.
fn corners(c: [i32; 3]) -> [[f32; 3]; 8] {
    std::array::from_fn(|k| [0, 1, 2].map(|a| (c[a] + (k >> a & 1) as i32) as f32))
}

impl Node {
    /// This frame's blocks.
    pub fn blocks<S: Set, C: Camera + ?Sized>(&mut self, hits: &[Hit<S>], changes: &[Change], cam: &C, view: &View) -> Vec<Tile> {
        let screen = [view.w, view.h];
        let s = self.size.max(1);
        let nb = [screen[0].div_ceil(s), screen[1].div_ceil(s)];
        let pixels = (screen[0] * screen[1]) as usize;
        if screen != self.screen || self.sky.len() != pixels {
            self.screen = screen;
            self.sky = vec![false; pixels];
            self.asked = vec![false; (nb[0] * nb[1]) as usize];
        }
        let drawn = hits.len() == pixels;
        let empty = |p: usize| !drawn || hits[p].material == 0;
        let block = |b: usize| {
            let (bx, by) = (b as u32 % nb[0], b as u32 / nb[0]);
            Tile { x0: bx * s, y0: by * s, x1: ((bx + 1) * s).min(screen[0]), y1: ((by + 1) * s).min(screen[1]) }
        };
        let pixels_of = |t: Tile| (t.y0..t.y1).flat_map(move |y| (t.x0..t.x1).map(move |x| (y * screen[0] + x) as usize));
        // What was asked and is still drawn empty is sky.
        for b in (0..self.asked.len()).filter(|&b| self.asked[b]) {
            for p in pixels_of(block(b)) {
                self.sky[p] = empty(p);
            }
        }
        let now = words(view);
        let moved = self.view != Some(now);
        self.view = Some(now);
        if moved {
            self.sky.fill(false);
        }
        let mut ask = vec![moved; self.asked.len()];
        for c in changes {
            let [x0, y0, x1, y1] = cam.bounds(&corners(c.cell), screen);
            if x0 >= x1 || y0 >= y1 {
                continue;
            }
            for by in y0 / s..y1.div_ceil(s) {
                for bx in x0 / s..x1.div_ceil(s) {
                    ask[(by * nb[0] + bx) as usize] = true;
                }
            }
            for y in y0..y1 {
                self.sky[(y * screen[0] + x0) as usize..(y * screen[0] + x1) as usize].fill(false);
            }
        }
        let period = self.period as u64;
        for (b, a) in ask.iter_mut().enumerate() {
            *a = *a || (period > 0 && b as u64 % period == self.frame % period) || pixels_of(block(b)).any(|p| empty(p) && !self.sky[p]);
        }
        self.frame += 1;
        self.asked = ask;
        (0..self.asked.len()).filter(|&b| self.asked[b]).map(block).collect()
    }
    fn run<S: Set>(&mut self, io: &mut Io) {
        let hits: field::Value<Hit<S>> = io.input::<field::Value<Hit<S>>>(0).clone();
        let changes: world_changes::Value = io.input::<world_changes::Value>(1).clone();
        let cam: camera::Value = io.input::<camera::Value>(2).clone();
        let view = *io.input::<View>(3);
        let out = self.blocks(&hits.values, &changes, &*cam, &view);
        io.put::<tiles::Value>(0, Arc::new(out));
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
            ..FnDecl::new("blocks", Domain::Once)
        }],
        meta: &[("is", "technique")],
        ..Component::new(
            "Blocks asked where the frame before drew a hole (empty, not known sky), the view changed, a changed cell is seen, or in turn one in `period`.",
            mr_core::node_maker(|k| Box::new(Node { size: k.get("size") as u32, period: k.get("period") as u32, held: ray_query::held_in(k, 0), ..Node::default() })),
        )
    }
}
