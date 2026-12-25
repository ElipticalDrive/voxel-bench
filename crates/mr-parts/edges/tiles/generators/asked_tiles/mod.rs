//! The reference of the tiles still to ask (hits of the frame before + changes + camera + view
//! -> tiles), pixel by pixel: the screen in blocks of `size` pixels cut to it, row by row, the
//! grid shifted left and up by (h(2f), h(2f + 1)) % `size` with `jitter` (f the count of frames
//! before divided by `period` where not 0, h the integer hash `mix`), else not. A pixel is known sky where a tile given the frame
//! before held it and the
//! hits given (the frame before's) are empty there; where the view's words differ from the frame
//! before's no pixel is sky and every block is asked; a changed cell's box, bounded through the
//! camera, forgets the sky of its pixels and asks the blocks holding them; block b (of the
//! shifted grid, row by row) is asked where b % `period` = the count of frames before % `period`; and a
//! block holding a pixel empty and not sky is asked. Hits not of the view's size count as empty everywhere.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data::{self, View},
    field,
    ray_query::{self, Hit, laid},
    tiles::{self, Tile},
    the_world::geometry,
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Read, Write};

#[derive(Default)]
pub struct Node {
    size: u32,
    period: u32,
    sky: Vec<bool>,
    /// Per pixel: in a tile given the frame before.
    asked: Vec<bool>,
    jitter: bool,
    view: Option<View>,
    frame: u32,
}

/// The hash the grid's offsets are drawn by from the count of frames.
fn mix(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ x >> 16
}

/// The function `holes`, for scalar code built together (one per holding of its hits:
/// [`holds`]) and its node's own `call` alike: the blocks into `out`.
#[inline]
pub fn holes<O, H: laid::Indexed<O> + ?Sized, C: Camera + ?Sized>(
    node: &mut Node,
    hits: &H,
    changes: &geometry::Value,
    cam: &C,
    view: &View,
    out: &mut Vec<Tile>,
) {
    let view = *view;
    let (w, h, s) = (view.w, view.h, node.size.max(1));
    let n = (w * h) as usize;
    if node.sky.len() != n || node.asked.len() != n {
        node.sky = vec![false; n];
        node.asked = vec![false; n];
    }
    let empty: Vec<bool> = (0..n).map(|p| hits.count() != n || hits.hit(p).material == 0).collect();
    for p in 0..n {
        if node.asked[p] {
            node.sky[p] = empty[p];
        }
    }
    let moved = !node.view.is_some_and(|v| v.words() == view.words());
    node.view = Some(view);
    if moved {
        node.sky = vec![false; n];
    }
    let mut want = vec![moved; n];
    for c in changes.iter() {
        let corners: Vec<[f32; 3]> = (0..8).map(|k| [0, 1, 2].map(|a| (c.cell[a] + (k >> a & 1)) as f32)).collect();
        let [x0, y0, x1, y1] = cam.bounds(&corners, [w, h]);
        for p in 0..n {
            let (x, y) = (p as u32 % w, p as u32 / w);
            if x >= x0 && x < x1 && y >= y0 && y < y1 {
                node.sky[p] = false;
                want[p] = true;
            }
        }
    }
    let f = node.frame.checked_div(node.period).unwrap_or(node.frame);
    let (ox, oy) = if node.jitter { (mix(2 * f) % s, mix(2 * f + 1) % s) } else { (0, 0) };
    let nbx = (w + ox).div_ceil(s);
    let blocks = (nbx * (h + oy).div_ceil(s)) as usize;
    let mut ask = vec![false; blocks];
    for p in 0..n {
        let (x, y) = (p as u32 % w, p as u32 / w);
        let b = (y + oy) / s * nbx + (x + ox) / s;
        let in_turn = node.period > 0 && b % node.period == node.frame % node.period;
        if want[p] || in_turn || (empty[p] && !node.sky[p]) {
            ask[b as usize] = true;
        }
    }
    node.frame += 1;
    let tiles: Vec<Tile> = (0..blocks)
        .filter(|&b| ask[b])
        .map(|b| {
            let (bx, by) = (b as u32 % nbx, b as u32 / nbx);
            let lo = |k: u32, o: u32, end: u32| if k * s < o { 0 } else { (k * s - o).min(end) };
            Tile { x0: lo(bx, ox, w), y0: lo(by, oy, h), x1: lo(bx + 1, ox, w), y1: lo(by + 1, oy, h) }
        })
        .collect();
    for (p, asked) in node.asked.iter_mut().enumerate() {
        let (x, y) = (p as u32 % w, p as u32 / w);
        *asked = tiles.iter().any(|t| x >= t.x0 && x < t.x1 && y >= t.y0 && y < t.y1);
    }
    out.extend(tiles);
}
ray_query::holdings!(holes<H: laid::Indexed<O>, C: Camera>(node: &mut Node, hits: &H,
    changes: &geometry::Value, cam: &C, view: &View, out: &mut Vec<Tile>));

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let hits: &laid::Value = io.input(0);
        let changes: &geometry::Value = io.input(1);
        let cam: &camera::Value = io.input(2);
        let view = *io.input::<View>(3);
        let mut out = vec![];
        holes(self, &**hits, changes, &**cam, &view, &mut out);
        io.put::<tiles::Value>(0, Arc::new(out));
    }
}

/// The reference, as the component of its node type declares it.
pub fn reference() -> Component {
    Component {
        inputs: vec![field::parted::<ray_query::Hits>("hits"), crate::edges::the_world::port("changes").reads("geometry"), camera::port("camera"), camera_data::port("view")],
        outputs: vec![tiles::port("tiles")],
        knobs: vec![
            KnobDecl { name: "size", default: Some(8.0), doc: "the side of a block, pixels", step: 1.0, ..Default::default() },
            KnobDecl { name: "period", default: Some(8.0), doc: "one block in this many asked each frame in turn (0: none)", step: 1.0, ..Default::default() },
            KnobDecl { name: "jitter", default: Some(0.0), doc: "1: the grid of blocks shifted each frame by offsets drawn from the count of frames", step: 1.0, ..Default::default() },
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
            ..FnDecl::new("holes", Domain::Once)
        }],
        code: vec![("scalar", ray_query::holdings_code!("holes", "hits"))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: blocks asked pixel by pixel where the frame before left a hole, the view changed, a changed cell is seen, or one in period in turn.",
            mr_core::node_maker(|k| Box::new(Node { size: k.get("size") as u32, period: k.get("period") as u32, jitter: k.get("jitter") != 0.0, ..Node::default() })),
        )
    }
}

pub type Is<'s> = crate::nodes::hits_tiles::HitsTiles<'s>;

/// The generator the type lists: the reference itself, so that its known answers vouch for what
/// it feeds.
pub fn component() -> Component {
    Component { meta: &[("is", "generator")], ..reference() }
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
        fn ray(&self, _: [u32; 2], _: [u32; 2]) -> camera::Cast {
            camera::Cast::point(Ray { origin: [0.0; 3], dir: [0.0, 0.0, 1.0] })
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
        let hits: Vec<_> = (0..128).map(|p| if drawn(p % 16, p / 16) { hit } else { Hit::MISS }).collect();
        let changes: geometry::Value = Arc::new(changes.iter().map(|&cell| geometry::Change { cell, material: 1 }).collect());
        let cam: camera::Value = Arc::new(Fixed);
        Frame {
            inputs: vec![given(laid::of(&hits)), given(changes), given(cam), given(view)],
            expect: vec![Some(Expect::asked(move |got: &tiles::Value| {
                if **got == want { vec![] } else { vec![format!("{got:?}, expected {want:?}")] }
            }))],
        }
    }

    pub fn answers() -> Vec<Known> {
        let moved = View { eye: [1.0, 0.0, 0.0], ..VIEW };
        vec![Known {
            name: "holes asked, sky remembered, a move and a change ask again",
            at: vec![],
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
                // Its height alone another: both again.
                frame(|_, _| true, &[], View { height: 8.0, ..moved }, vec![A, B]),
            ],
        }, Known {
            name: "a view of another size starts again",
            at: vec![],
            frames: vec![
                frame(|_, _| false, &[], VIEW, vec![A, B]),
                // 8 x 8 pixels: one block, asked (the view changed; the hits given, of the
                // size before, count as empty everywhere).
                frame(|_, _| true, &[], View { w: 8, h: 8, ..VIEW }, vec![Tile { x0: 0, y0: 0, x1: 8, y1: 8 }]),
            ],
        }]
    }
}
