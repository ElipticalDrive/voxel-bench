//! Quadtree discovery over the screen: a tile no ray of which can meet the volume's bounds (as
//! the camera bounds them) is left empty; a single pixel asks the ray query along its ray; any
//! other tile is split into four, given back as children for the next round. Nothing hit:
//! `Hit::MISS`. Work that creates work: its children reach its own tiles by an iterated edge.
use std::sync::Arc;

use crate::edges::{
    camera,
    field::{self, Field},
    ray_query::{self, Hit},
    tiles::{self, Tile},
    voxel_volume,
};
use mr_core::{Access, Combine, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Read, Write};

struct Node {
    tmax: f32,
}

/// The box's eight corners.
fn corners((lo, hi): ([i32; 3], [i32; 3])) -> Vec<[f32; 3]> {
    (0..8)
        .map(|k| [0, 1, 2].map(|a| if k >> a & 1 == 0 { lo[a] } else { hi[a] } as f32))
        .collect()
}

/// The tile cut to `r` (`[x0, y0, x1, y1)`), if anything is left.
fn clip(t: &Tile, r: [u32; 4]) -> Option<Tile> {
    let c = Tile { x0: t.x0.max(r[0]), y0: t.y0.max(r[1]), x1: t.x1.min(r[2]), y1: t.y1.min(r[3]) };
    (c.x0 < c.x1 && c.y0 < c.y1).then_some(c)
}

/// The tile's quarters (halves for a tile one pixel wide or high), none empty.
fn quarters(t: &Tile) -> impl Iterator<Item = Tile> {
    let (xm, ym) = ((t.x0 + t.x1).div_ceil(2), (t.y0 + t.y1).div_ceil(2));
    let t = *t;
    [(t.x0, xm), (xm, t.x1)]
        .into_iter()
        .flat_map(move |(x0, x1)| [(t.y0, ym), (ym, t.y1)].map(|(y0, y1)| Tile { x0, y0, x1, y1 }))
        .filter(|q| q.x0 < q.x1 && q.y0 < q.y1)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let cam: &camera::Value = io.input(0);
        let volume: &voxel_volume::Value = io.input(1);
        let query: &ray_query::Value = io.input(2);
        let tiles: &tiles::Value = io.input(3);
        let screen = io.screen;
        let (lo, hi) = volume.bounds();
        let seen = if (0..3).any(|a| hi[a] <= lo[a]) { [0; 4] } else { cam.bounds(&corners((lo, hi)), screen) };
        let mut values = vec![Hit::MISS; screen.w as usize * screen.h as usize];
        let mut children = vec![];
        for t in tiles.iter().filter_map(|t| clip(t, seen)) {
            if t.size() == [1, 1] {
                let hit = query.cast(&cam.ray([t.x0, t.y0], screen), self.tmax).unwrap_or(Hit::MISS);
                values[t.y0 as usize * screen.w as usize + t.x0 as usize] = hit;
            } else {
                children.extend(quarters(&t));
            }
        }
        io.put::<tiles::Value>(0, Arc::new(children));
        io.put::<field::Value<Hit>>(1, Arc::new(Field { screen, values }));
    }
}

pub fn component() -> Component {
    Component {
        doc: "Tiles split until a pixel or out of the volume's sight; single pixels cast.",
        inputs: vec![camera::port("camera"), voxel_volume::port("volume"), ray_query::port("query"), tiles::port("tiles")],
        outputs: vec![tiles::port("children"), field::port::<Hit>("hits")],
        knobs: vec![KnobDecl { name: "tmax", default: 1000.0, doc: "how far rays go" }],
        functions: vec![FnDecl {
            name: "discover",
            domain: Domain::Items { input: 3 },
            reads: vec![
                Read::Input { input: 0, how: Access::Calls },
                Read::Input { input: 1, how: Access::Calls },
                Read::Input { input: 2, how: Access::Calls },
                Read::Input { input: 3, how: Access::AtOwn },
            ],
            writes: vec![
                Write::Output { port: 0, how: Out::Emit },
                Write::Output { port: 1, how: Out::Scatter(Combine::Unique) },
            ],
            pure: true,
            apis: vec!["scalar"],
        }],
        new: |k| Box::new(Node { tmax: k.get("tmax") as f32 }),
        code: vec![],
    }
}
