//! The blocks of the screen (squares of `size` pixels, cut to the screen; with `jitter` the grid
//! shifted by offsets from 0 to `size` - 1 drawn anew each turn of `period` frames (each frame
//! where `period` is 0), so the tiles' corners fall elsewhere turn to turn) still to ask, from the hits drawn the frame before (wired back by a late edge: in the first frame, and
//! after the view's size changed, a grid of misses). A pixel drawn empty is a hole unless it is
//! known sky: a pixel of a block asked the frame before and still drawn empty is remembered as
//! sky. A block is asked where it holds a hole; where the view changed since the frame before
//! (every block, the sky forgotten); where a cell the world changed this frame is seen through
//! the camera (its box's bounds: the blocks holding its pixels, their sky forgotten); and one
//! block in `period` each frame, in turn (so what it draws is met again; 0: none). Its state: the sky,
//! the blocks asked, the view and a count of frames. The blocks given in order, row by row.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data::{self, View},
    field,
    ray_query::{self, laid},
    tiles::{self, Tile},
    the_world::geometry::{self, Change},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Read, Write};
use crate::random::hash;

#[derive(Default)]
pub struct Node {
    size: u32,
    period: u32,
    /// The parts its hits hold.
    /// The screen the state is of.
    screen: [u32; 2],
    /// Per pixel: known sky.
    sky: Vec<bool>,
    /// Per pixel: in a block asked the frame before.
    asked: Vec<bool>,
    /// The knob `jitter`.
    jitter: bool,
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
    pub fn asked<S, H, C>(&mut self, hits: &H, changes: &[Change], cam: &C, view: &View) -> Vec<Tile>
    where
        H: laid::Indexed<S> + ?Sized,
        C: Camera + ?Sized,
    {
        let screen = [view.w, view.h];
        let s = self.size.max(1);
        let pixels = (screen[0] * screen[1]) as usize;
        if screen != self.screen || self.sky.len() != pixels {
            self.screen = screen;
            self.sky = vec![false; pixels];
            self.asked = vec![false; pixels];
        }
        let drawn = hits.count() == pixels;
        let empty = |p: usize| !drawn || hits.hit(p).material == 0;
        // What was asked and is still drawn empty is sky.
        for (p, sky) in self.sky.iter_mut().enumerate() {
            if self.asked[p] {
                *sky = empty(p);
            }
        }
        let now = words(view);
        let moved = self.view != Some(now);
        self.view = Some(now);
        if moved {
            self.sky.fill(false);
        }
        // Per pixel: wanted.
        let mut want = vec![moved; pixels];
        for c in changes {
            let [x0, y0, x1, y1] = cam.bounds(&corners(c.cell), screen);
            for y in y0..y1.max(y0) {
                let row = (y * screen[0]) as usize;
                let r = row + x0 as usize..row + x1.max(x0) as usize;
                self.sky[r.clone()].fill(false);
                want[r].fill(true);
            }
        }
        let (period, turn) = (self.period, self.frame as u32 % self.period.max(1));
        // The grid stays for a turn of `period` frames, so every block of it comes in turn.
        let f = (self.frame as u32).checked_div(period).unwrap_or(self.frame as u32);
        let [ox, oy] = if self.jitter { [hash(2 * f) % s, hash(2 * f + 1) % s] } else { [0, 0] };
        let nb = [(screen[0] + ox).div_ceil(s), (screen[1] + oy).div_ceil(s)];
        let mut ask = vec![false; (nb[0] * nb[1]) as usize];
        for y in 0..screen[1] {
            for x in 0..screen[0] {
                let p = (y * screen[0] + x) as usize;
                let b = (y + oy) / s * nb[0] + (x + ox) / s;
                let in_turn = period > 0 && b % period == turn;
                if want[p] || in_turn || empty(p) && !self.sky[p] {
                    ask[b as usize] = true;
                }
            }
        }
        self.frame += 1;
        let tiles: Vec<Tile> = (0..ask.len() as u32)
            .filter(|&b| ask[b as usize])
            .map(|b| {
                let (bx, by) = (b % nb[0], b / nb[0]);
                let at = |k: u32, o: u32, end: u32| (k * s).saturating_sub(o).min(end);
                Tile { x0: at(bx, ox, screen[0]), y0: at(by, oy, screen[1]), x1: at(bx + 1, ox, screen[0]), y1: at(by + 1, oy, screen[1]) }
            })
            .collect();
        self.asked.fill(false);
        for t in &tiles {
            for y in t.y0..t.y1 {
                let row = (y * screen[0]) as usize;
                self.asked[row + t.x0 as usize..row + t.x1 as usize].fill(true);
            }
        }
        tiles
    }
    fn run(&mut self, io: &mut Io) {
        let hits: laid::Value = io.input::<laid::Value>(0).clone();
        let changes: geometry::Value = io.input::<geometry::Value>(1).clone();
        let cam: camera::Value = io.input::<camera::Value>(2).clone();
        let view = *io.input::<View>(3);
        let out = self.asked(&*hits, &changes, &*cam, &view);
        io.put::<tiles::Value>(0, Arc::new(out));
    }
}

/// The function `blocks`, for scalar code built together (one per holding of its hits:
/// [`holds`]) and its node's own `call` alike: the blocks into `out`, the camera compiled in
/// where the build gives it as its provider's own value.
#[inline]
pub fn blocks<O, H: laid::Indexed<O> + ?Sized, C: Camera + ?Sized>(
    node: &mut Node,
    hits: &H,
    changes: &geometry::Value,
    cam: &C,
    view: &View,
    out: &mut Vec<Tile>,
) {
    out.extend(node.asked(hits, changes, cam, view));
}
ray_query::holdings!(blocks<H: laid::Indexed<O>, C: Camera>(node: &mut Node, hits: &H,
    changes: &geometry::Value, cam: &C, view: &View, out: &mut Vec<Tile>));

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        self.run(io)
    }
}

pub type Is<'s> = crate::nodes::hits_tiles::HitsTiles<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![field::parted::<ray_query::Hits>("hits"), crate::edges::the_world::port("changes").reads("geometry"), camera::port("camera"), camera_data::port("view")],
        outputs: vec![tiles::port("tiles")],
        knobs: vec![
            KnobDecl { name: "size", default: 8.0, doc: "the side of a block, pixels", step: 1.0, ..Default::default() },
            KnobDecl { name: "period", default: 8.0, doc: "one block in this many asked each frame in turn (0: none)", step: 1.0, ..Default::default() },
            KnobDecl { name: "jitter", default: 0.0, doc: "1: the grid of blocks shifted each frame by offsets drawn from the count of frames", step: 1.0, ..Default::default() },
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
            apis: vec!["scalar"],
            // It asks the next blocks in turn and learns what is sky from its own last blocks: it
            // goes on in a frame in which nothing it reads changed.
            pure: false,
            ..FnDecl::new("blocks", Domain::Once)
        }],
        code: vec![("scalar", ray_query::holdings_code!("blocks", "hits"))],
        meta: &[("is", "technique")],
        ..Component::new(
            "Blocks asked where the frame before drew a hole (empty, not known sky), the view changed, a changed cell is seen, or in turn one in `period`.",
            mr_core::node_maker(|k| Box::new(Node { size: k.get("size") as u32, period: k.get("period") as u32, jitter: k.get("jitter") != 0.0, ..Node::default() })),
        )
    }
}
