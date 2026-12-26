//! The reference of tile discovery (camera + volume + query + tiles -> children + hits): no
//! culling. Each tile is cut to the frame; a single pixel asks the query along its camera ray,
//! up to `view_reach` along it (a miss where nothing is met); any larger tile is quartered (halved
//! where one pixel wide or high) and its quarters given back as children. Run round by round
//! until no child is left, every pixel of the tiles first given has been cast once. The volume
//! is not read: without culling nothing needs its bounds. A ray meeting an edge of cells exactly (the
//! corner case [`EDGE`]) falls on the side it is cast, or is answered on any.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera, EDGE},
    camera_data,
    field,
    ray_query::{self, Finds, Held, Hit, Members, beside, laid},
    tiles::{self, Tile},
    voxel_volume,
};
use mr_core::{Access, Combine, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

pub struct Node {
    tmax: f32,
    /// Whether a ray meeting an edge exactly is answered on any side of it, else as it is cast.
    any_side: bool,
    rank: usize,
    /// The parts its hits hold.
    held: u32,
}

/// Tile `tile` cut to the `screen`: a pixel cast (its hit scattered there), a larger tile
/// quartered into `children`; for scalar code built together (camera and query compiled in
/// where the build gives them as their providers' own values) and its node's own `call` alike.
#[inline]
#[allow(clippy::too_many_arguments)]
pub fn quarter<I: Members, O: Members, C: Camera + ?Sized, Q: Finds + ?Sized>(
    node: &Node,
    _: u32,
    _: u32,
    screen: [u32; 2],
    cam: &C,
    query: &Q,
    tile: &Tile,
    children: &mut Vec<Tile>,
    hits: &mut Vec<(u32, f32, Hit<O>)>,
    sets: (I, O),
) {
    let t = Tile { x0: tile.x0, y0: tile.y0, x1: tile.x1.min(screen[0]), y1: tile.y1.min(screen[1]) };
    if t.x0 >= t.x1 || t.y0 >= t.y1 {
        return;
    }
    if t.size() == [1, 1] {
        let ray = cam.ray([t.x0, t.y0], screen);
        let free = if node.any_side { cam.exact([t.x0, t.y0], screen) } else { None };
        let hit = beside::on_each_side(query, node.tmax, free, node.rank, |q| ray_query::cast_placed(q, &ray, node.tmax, sets));
        hits.push((t.y0 * screen[0] + t.x0, 0.0, hit));
    } else {
        children.extend(t.quarters());
    }
}
ray_query::holdings!(quarter<C: Camera, Q: Finds>(node: &Node, i: u32, count: u32,
    screen: [u32; 2], cam: &C, query: &Q, tile: &Tile, children: &mut Vec<Tile>,
    hits: &mut Vec<(u32, f32, Hit<O>)>); sets);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        run(self, io)
    }
}

fn run(node: &Node, io: &mut Io) {
    let held = Held::new(node.held);
    let cam: &camera::Value = io.input(0);
    let query = ray_query::input(io, 2);
    let tiles: &tiles::Value = io.input(3);
    let screen = io.extent;
    let (children, values) = ray_query::settled(held, screen[0] as usize * screen[1] as usize, tiles.iter(), |i, count, t, out, landed| {
        quarter(node, i, count, screen, &**cam, &query, t, out, landed, (held, held))
    });
    io.put::<tiles::Value>(0, Arc::new(children));
    io.put::<laid::Value>(1, Arc::new(laid::HitField::of(held.bits(), &values)));
}

pub type Is<'s> = crate::nodes::tiled_hits::TiledHits<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![camera::port("camera"), voxel_volume::port("volume"), ray_query::port("query"), tiles::port("tiles").starts_as("first"), camera_data::port("view"), tiles::port("first").optional()],
        outputs: vec![tiles::port("children"), ray_query::casting(field::parted::<ray_query::Hits>("hits").carries("query"))],
        knobs: vec![EDGE.knob(), ray_query::rank_knob()],
        functions: vec![FnDecl {
            reads: vec![
                Read::Input { input: 0, how: Access::Calls },
                Read::Input { input: 2, how: Access::Calls },
                Read::Input { input: 3, how: Access::AtOwn },
            ],
            writes: vec![
                Write::Output { port: 0, how: Out::Work },
                Write::Output { port: 1, how: Out::Scatter(Combine::Unique, Extent { input: 4, shape: &camera_data::PIXELS }) },
            ],
            apis: vec!["scalar"],
            ..FnDecl::new("quarter", Domain::Items { input: 3 })
        }],
        code: vec![("scalar", ray_query::holdings_code!("quarter", "hits", "query"))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        cases: mr_core::Cases { covers: vec![mr_core::Covers::of(EDGE)], rank: Some(ray_query::RANK), ..Default::default() },
        ..Component::new(
            "Reference: tiles quartered down to pixels, every pixel cast; no culling.",
            mr_core::node_maker(|k| Box::new(Node { tmax: camera_data::far(k), any_side: k.get("edge") > 0.0, rank: k.get("rank") as usize, held: ray_query::held_out(k, 1) })),
        )
    }
}
