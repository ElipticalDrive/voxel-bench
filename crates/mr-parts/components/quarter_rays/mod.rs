//! The reference of tile discovery (camera + volume + query + tiles -> children + hits): no
//! culling. Each tile is cut to the frame; a single pixel asks the query along its camera ray,
//! up to 1000 along it (a miss where nothing is met); any larger tile is quartered (halved
//! where one pixel wide or high) and its quarters given back as children. Run round by round
//! until no child is left, every pixel of the tiles first given has been cast once. The volume
//! is not read: without culling nothing needs its bounds.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data,
    field::{self, Field},
    ray_query::{self, Hit, Set, RayQuery},
    tiles::{self, Tile},
    voxel_volume,
};
use mr_core::{Access, Combine, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

/// The parts its hits hold.
pub struct Node(u32);

/// `t`'s quarters, none empty: split at the middle, rounded up, in x and in y.
fn quarters(t: Tile) -> Vec<Tile> {
    let (xm, ym) = ((t.x0 + t.x1).div_ceil(2), (t.y0 + t.y1).div_ceil(2));
    let mut out = vec![];
    for (x0, x1) in [(t.x0, xm), (xm, t.x1)] {
        for (y0, y1) in [(t.y0, ym), (ym, t.y1)] {
            if x0 < x1 && y0 < y1 {
                out.push(Tile { x0, y0, x1, y1 });
            }
        }
    }
    out
}

/// Tile `tile` cut to the `screen`: a pixel cast (its hit scattered there), a larger tile
/// quartered into `children`; for scalar code built together (camera and query compiled in
/// where the build gives them as their providers' own values) and its node's own `call` alike.
#[inline]
#[allow(clippy::too_many_arguments)]
pub fn quarter<I: Set, O: Set, C: Camera + ?Sized, Q: RayQuery<I> + ?Sized>(
    _: &Node,
    _: u32,
    _: u32,
    screen: [u32; 2],
    cam: &C,
    query: &Q,
    tile: &Tile,
    children: &mut Vec<Tile>,
    hits: &mut Vec<(u32, f32, Hit<O>)>,
) {
    let t = Tile { x0: tile.x0, y0: tile.y0, x1: tile.x1.min(screen[0]), y1: tile.y1.min(screen[1]) };
    if t.x0 >= t.x1 || t.y0 >= t.y1 {
        return;
    }
    if t.size() == [1, 1] {
        let hit = query.cast(&cam.ray([t.x0, t.y0], screen), 1000.0).map_or(Hit::MISS, Hit::to);
        hits.push((t.y0 * screen[0] + t.x0, 0.0, hit));
    } else {
        children.extend(quarters(t));
    }
}
ray_query::holdings!(quarter<C: Camera, Q: RayQuery<I>>(node: &Node, i: u32, count: u32,
    screen: [u32; 2], cam: &C, query: &Q, tile: &Tile, children: &mut Vec<Tile>,
    hits: &mut Vec<(u32, f32, Hit<O>)>));

impl ray_query::Holding for Node {
    fn run<S: Set>(&mut self, io: &mut Io) {
        run::<S>(self, io)
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.0;
        ray_query::run(self, held, io)
    }
}

fn run<O: Set>(node: &Node, io: &mut Io) {
    let cam: &camera::Value = io.input(0);
    let query = ray_query::input::<O>(io, 2);
    let tiles: &tiles::Value = io.input(3);
    let screen = io.extent;
    let mut values = vec![Hit::<O>::MISS; screen[0] as usize * screen[1] as usize];
    let (mut children, mut landed) = (vec![], vec![]);
    let count = tiles.len() as u32;
    for (i, t) in tiles.iter().enumerate() {
        let (i, cam, out) = (i as u32, &**cam, &mut children);
        quarter::<O, O, _, _>(node, i, count, screen, cam, &*query, t, out, &mut landed);
    }
    for (k, _, hit) in landed {
        values[k as usize] = hit;
    }
    io.put::<tiles::Value>(0, Arc::new(children));
    io.put::<field::Value<Hit<O>>>(1, Arc::new(Field { values }));
}

pub fn component() -> Component {
    Component {
        inputs: vec![camera::port("camera"), voxel_volume::port("volume"), ray_query::port("query"), tiles::port("tiles"), camera_data::port("view")],
        outputs: vec![tiles::port("children"), field::parted::<ray_query::Hits>("hits").carries("query")],
        functions: vec![FnDecl {
            reads: vec![
                Read::Input { input: 0, how: Access::Calls },
                Read::Input { input: 2, how: Access::Calls },
                Read::Input { input: 3, how: Access::AtOwn },
            ],
            writes: vec![
                Write::Output { port: 0, how: Out::Work },
                Write::Output { port: 1, how: Out::Scatter(Combine::Unique, Extent { input: 4, shape: camera_data::pixels }) },
            ],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("quarter", Domain::Items { input: 3 })
        }],
        code: vec![("scalar", ray_query::holdings_code!("quarter", "hits", "query"))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: tiles quartered down to pixels, every pixel cast; no culling.",
            mr_core::node_maker(|k| Box::new(Node(ray_query::held_out(k, 1)))),
        )
    }
}
