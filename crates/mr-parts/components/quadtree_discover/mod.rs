//! Quadtree discovery over the screen: a tile no ray of which can meet the volume's bounds (as
//! the camera bounds them) is left empty; a single pixel asks the ray query along its ray; any
//! other tile is split into four, given back as children for the next round. Nothing hit:
//! `Hit::MISS`. Work that creates work: its children reach its own tiles by an iterated edge.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    field::{self, Field},
    ray_query::{self, Hit, Orient, Orientation, RayQuery},
    tiles::{self, Tile},
    voxel_volume::{self, VoxelVolume},
};
use crate::edges::camera_data;
use mr_core::{Extent, Access, Combine, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Read, Write};

pub struct Node {
    tmax: f32,
    /// Whether its hits hold the orientation.
    oriented: bool,
}

/// The box's eight corners.
fn corners((lo, hi): ([i32; 3], [i32; 3])) -> [[f32; 3]; 8] {
    std::array::from_fn(|k| [0, 1, 2].map(|a| if k >> a & 1 == 0 { lo[a] } else { hi[a] } as f32))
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

/// The same in WGSL, one call per tile; children land in any order.
const WGSL: &str = "
fn $self.quarter(q: Tile) {
    if (q.x0 < q.x1 && q.y0 < q.y1) { $emit.children(q); }
}
fn $self.discover(i: u32, count: u32, screen: vec2<u32>, t: Tile) {
    let lo = $volume.bounds_min();
    let hi = $volume.bounds_max();
    var seen = vec4<u32>(0u);
    if (all(hi > lo)) { seen = $camera.bounds(vec3<f32>(lo), vec3<f32>(hi), screen); }
    let c = Tile(max(t.x0, seen.x), max(t.y0, seen.y), min(t.x1, seen.z), min(t.y1, seen.w));
    if (c.x0 >= c.x1 || c.y0 >= c.y1) { return; }
    if (c.x1 - c.x0 == 1u && c.y1 - c.y0 == 1u) {
        let h = $query.cast($camera.ray(vec2<u32>(c.x0, c.y0), screen), f32($knob.tmax));
$holds hits.orientation
        $scatter.hits(c.y0 * screen.x + c.x0, 0.0, h);
$else
        $scatter.hits(c.y0 * screen.x + c.x0, 0.0, Hit(h.t, h.cx, h.cy, h.cz, h.material));
$end
        return;
    }
    let m = vec2<u32>((c.x0 + c.x1 + 1u) / 2u, (c.y0 + c.y1 + 1u) / 2u);
    $self.quarter(Tile(c.x0, c.y0, m.x, m.y));
    $self.quarter(Tile(c.x0, m.y, m.x, c.y1));
    $self.quarter(Tile(m.x, c.y0, c.x1, m.y));
    $self.quarter(Tile(m.x, m.y, c.x1, c.y1));
}
";

/// Tile `tile` clipped to what the camera sees of the volume's bounds: a pixel cast (its hit
/// scattered there), a larger tile quartered into `children`; for scalar code built together
/// (camera, volume and query compiled in where the build gives them as their providers' own
/// values) and its node's own `call` alike.
#[inline]
#[allow(clippy::too_many_arguments)]
pub fn discover<I, O, C, V, Q>(
    node: &Node,
    _: u32,
    _: u32,
    screen: [u32; 2],
    cam: &C,
    volume: &V,
    query: &Q,
    tile: &Tile,
    children: &mut Vec<Tile>,
    hits: &mut Vec<(u32, f32, Hit<O>)>,
) where
    I: Orient,
    O: Orient,
    C: Camera + ?Sized,
    V: VoxelVolume + ?Sized,
    Q: RayQuery<I> + ?Sized,
{
    let (lo, hi) = volume.bounds();
    let seen = if (0..3).any(|a| hi[a] <= lo[a]) { [0; 4] } else { cam.bounds(&corners((lo, hi)), screen) };
    let Some(t) = clip(tile, seen) else { return };
    if t.size() == [1, 1] {
        let hit = query.cast(&cam.ray([t.x0, t.y0], screen), node.tmax).map_or(Hit::MISS, Hit::to);
        hits.push((t.y0 * screen[0] + t.x0, 0.0, hit));
    } else {
        children.extend(quarters(&t));
    }
}
ray_query::holdings!(discover<C: Camera, V: VoxelVolume, Q: RayQuery<I>>(node: &Node, i: u32,
    count: u32, screen: [u32; 2], cam: &C, volume: &V, query: &Q, tile: &Tile,
    children: &mut Vec<Tile>, hits: &mut Vec<(u32, f32, Hit<O>)>));

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        if self.oriented { self.run::<Orientation>(io) } else { self.run::<()>(io) }
    }
}

impl Node {
    fn run<O: Orient>(&self, io: &mut Io) {
        let cam: &camera::Value = io.input(0);
        let volume: &voxel_volume::Value = io.input(1);
        let query = ray_query::input::<O>(io, 2);
        let tiles: &tiles::Value = io.input(3);
        let screen = io.extent;
        let mut values = vec![Hit::<O>::MISS; screen[0] as usize * screen[1] as usize];
        let (mut children, mut landed) = (vec![], vec![]);
        let count = tiles.len() as u32;
        for (i, t) in tiles.iter().enumerate() {
            let (cam, volume) = (&**cam, &**volume);
            let (i, out) = (i as u32, &mut children);
            discover::<O, O, _, _, _>(self, i, count, screen, cam, volume, &*query, t, out, &mut landed);
        }
        for (k, _, hit) in landed {
            values[k as usize] = hit;
        }
        io.put::<tiles::Value>(0, Arc::new(children));
        io.put::<field::Value<Hit<O>>>(1, Arc::new(Field { values }));
    }
}

pub fn component() -> Component {
    Component {
        doc: "Tiles split until a pixel or out of the volume's sight; single pixels cast.",
        inputs: vec![camera::port("camera"), voxel_volume::port("volume"), ray_query::port("query"), tiles::port("tiles"), camera_data::port("view")],
        outputs: vec![tiles::port("children"), field::parted::<ray_query::Hits>("hits").carries("query")],
        knobs: vec![KnobDecl { name: "tmax", default: 1000.0, doc: "how far rays go", modes: &[] }],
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
                Write::Output { port: 1, how: Out::Scatter(Combine::Unique, Extent { input: 4, shape: camera_data::pixels }) },
            ],
            pure: true,
            apis: vec!["scalar", "wgsl"],
        }],
        new: mr_core::node_maker(|k| Box::new(Node { tmax: k.get("tmax") as f32, oriented: k.output_holds(1, ray_query::ORIENTATION) })),
        code: vec![
            ("wgsl", WGSL),
            ("scalar", ray_query::holdings_code!("discover", "hits", "query")),
        ],
        meta: &[("is", "technique")],
        known: mr_core::known_maker(mr_core::known::none),
        cases: Default::default(),
    }
}
