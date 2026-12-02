//! The reference of tile discovery (camera + volume + query + tiles -> children + hits): no
//! culling. Each tile is cut to the frame; a single pixel asks the query along its camera ray,
//! up to 1000 along it (a miss where nothing is met); any larger tile is quartered (halved
//! where one pixel wide or high) and its quarters given back as children. Run round by round
//! until no child is left, every pixel of the tiles first given has been cast once. The volume
//! is not read: without culling nothing needs its bounds.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera, camera_data,
    field::{self, Field},
    ray_query::{self, Hit, Orient, Orientation},
    tiles::{self, Tile},
    voxel_volume,
};
use mr_core::{Access, Combine, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

/// Whether its hits hold the orientation.
struct Node(bool);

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

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        if self.0 { run::<Orientation>(io) } else { run::<()>(io) }
    }
}

fn run<O: Orient>(io: &mut Io) {
    let cam: &camera::Value = io.input(0);
    let query = ray_query::input::<O>(io, 2);
    let tiles: &tiles::Value = io.input(3);
    let screen = io.extent;
    let mut values = vec![Hit::<O>::MISS; screen[0] as usize * screen[1] as usize];
    let mut children = vec![];
    for t in tiles.iter() {
        let t = Tile { x0: t.x0, y0: t.y0, x1: t.x1.min(screen[0]), y1: t.y1.min(screen[1]) };
        if t.x0 >= t.x1 || t.y0 >= t.y1 {
            continue;
        }
        if t.size() == [1, 1] {
            values[(t.y0 * screen[0] + t.x0) as usize] = query.cast(&cam.ray([t.x0, t.y0], screen), 1000.0).unwrap_or(Hit::MISS);
        } else {
            children.extend(quarters(t));
        }
    }
    io.put::<tiles::Value>(0, Arc::new(children));
    io.put::<field::Value<Hit<O>>>(1, Arc::new(Field { values }));
}

pub fn component() -> Component {
    Component {
        doc: "Reference: tiles quartered down to pixels, every pixel cast; no culling.",
        inputs: vec![camera::port("camera"), voxel_volume::port("volume"), ray_query::port("query"), tiles::port("tiles"), camera_data::port("view")],
        outputs: vec![tiles::port("children"), field::parted::<ray_query::Hits>("hits").carries("query")],
        knobs: vec![],
        functions: vec![FnDecl {
            name: "quarter",
            domain: Domain::Items { input: 3 },
            reads: vec![
                Read::Input { input: 0, how: Access::Calls },
                Read::Input { input: 2, how: Access::Calls },
                Read::Input { input: 3, how: Access::AtOwn },
            ],
            writes: vec![
                Write::Output { port: 0, how: Out::Emit },
                Write::Output { port: 1, how: Out::Scatter(Combine::Unique, Extent { input: 4, shape: camera_data::pixels }) },
            ],
            pure: true,
            apis: vec!["scalar"],
        }],
        new: |k| Box::new(Node(k.output_holds(1, ray_query::ORIENTATION))),
        code: vec![],
        meta: &[("is", "reference")],
        known: known::answers,
        cases: Default::default(),
    }
}
