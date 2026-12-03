//! Quadtree discovery over the screen: a tile no ray of which can meet the volume's bounds (as
//! the camera bounds them) is left empty; a single pixel asks the ray query along its ray; any
//! other tile is split into four, given back as children for the next round. Nothing hit:
//! `Hit::MISS`. Work that creates work: its children reach its own tiles by an iterated edge.
//! What the camera sees of the volume's bounds is its state, made once a frame (`sight`) and
//! read per tile.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    field::{self, Field},
    ray_query::{self, Hit, Orient, Orientation, RayQuery},
    tiles::{self, Tile},
    voxel_volume::{self, VoxelVolume},
};
use crate::edges::camera_data::{self, View};
use mr_core::{Extent, Access, Combine, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Read, Write};

pub struct Node {
    tmax: f32,
    /// Whether its hits hold the orientation.
    oriented: bool,
    /// What the camera sees of the volume's bounds, `[x0, y0, x1, y1)` (`sight`).
    seen: [u32; 4],
    version: u64,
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

/// The same in WGSL, `sight` once, `discover` one call per tile; children land in any order.
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.seen: array<u32, 4>;
fn $self.sight() {
    let view = $any.view(0u);
    let lo = $volume.bounds_min();
    let hi = $volume.bounds_max();
    var seen = vec4<u32>(0u);
    if (all(hi > lo)) { seen = $camera.bounds(vec3<f32>(lo), vec3<f32>(hi), vec2<u32>(view.w, view.h)); }
    $self.seen[0] = seen.x;
    $self.seen[1] = seen.y;
    $self.seen[2] = seen.z;
    $self.seen[3] = seen.w;
}
fn $self.quarter(q: Tile) {
    if (q.x0 < q.x1 && q.y0 < q.y1) { $emit.children(q); }
}
fn $self.discover(i: u32, count: u32, screen: vec2<u32>, t: Tile) {
    let seen = vec4<u32>($self.seen[0], $self.seen[1], $self.seen[2], $self.seen[3]);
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

/// What the camera sees of the volume's bounds on the output `view` gives the size of (nothing
/// for an empty volume), set as its state from those alone; for scalar code built together
/// (camera and volume compiled in where the build gives them as their providers' own values)
/// and its node's own `call` alike.
#[inline]
pub fn sight<C, V>(node: &mut Node, cam: &C, volume: &V, view: &View)
where
    C: Camera + ?Sized,
    V: VoxelVolume + ?Sized,
{
    let (lo, hi) = volume.bounds();
    let screen = [view.w, view.h];
    let seen = if (0..3).any(|a| hi[a] <= lo[a]) { [0; 4] } else { cam.bounds(&corners((lo, hi)), screen) };
    if seen != node.seen {
        node.seen = seen;
        node.version += 1;
    }
}

/// Tile `tile` clipped to what the camera sees of the volume's bounds (its state): a pixel cast
/// (its hit scattered there), a larger tile quartered into `children`; for scalar code built
/// together (camera and query compiled in where the build gives them as their providers' own
/// values) and its node's own `call` alike.
#[inline]
#[allow(clippy::too_many_arguments)]
pub fn discover<I, O, C, Q>(
    node: &Node,
    _: u32,
    _: u32,
    screen: [u32; 2],
    cam: &C,
    query: &Q,
    tile: &Tile,
    children: &mut Vec<Tile>,
    hits: &mut Vec<(u32, f32, Hit<O>)>,
) where
    I: Orient,
    O: Orient,
    C: Camera + ?Sized,
    Q: RayQuery<I> + ?Sized,
{
    let Some(t) = clip(tile, node.seen) else { return };
    if t.size() == [1, 1] {
        let hit = query.cast(&cam.ray([t.x0, t.y0], screen), node.tmax).map_or(Hit::MISS, Hit::to);
        hits.push((t.y0 * screen[0] + t.x0, 0.0, hit));
    } else {
        children.extend(quarters(&t));
    }
}
ray_query::holdings!(discover<C: Camera, Q: RayQuery<I>>(node: &Node, i: u32, count: u32,
    screen: [u32; 2], cam: &C, query: &Q, tile: &Tile, children: &mut Vec<Tile>,
    hits: &mut Vec<(u32, f32, Hit<O>)>); sight);

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            let cam: camera::Value = io.input::<camera::Value>(0).clone();
            let volume: voxel_volume::Value = io.input::<voxel_volume::Value>(1).clone();
            let view = *io.input::<View>(4);
            sight(self, &*cam, &*volume, &view);
        } else if self.oriented {
            self.run::<Orientation>(io)
        } else {
            self.run::<()>(io)
        }
    }
    fn words_version(&self) -> u64 {
        self.version
    }
    fn words(&self) -> Vec<Vec<u32>> {
        vec![self.seen.to_vec()]
    }
    fn takes_words(&self) -> bool {
        true
    }
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        let w = words.into_iter().next().unwrap_or_default();
        self.seen = std::array::from_fn(|k| w.get(k).copied().unwrap_or(0));
        self.version += 1;
    }
}

impl Node {
    fn run<O: Orient>(&self, io: &mut Io) {
        let cam: &camera::Value = io.input(0);
        let query = ray_query::input::<O>(io, 2);
        let tiles: &tiles::Value = io.input(3);
        let screen = io.extent;
        let mut values = vec![Hit::<O>::MISS; screen[0] as usize * screen[1] as usize];
        let (mut children, mut landed) = (vec![], vec![]);
        let count = tiles.len() as u32;
        for (i, t) in tiles.iter().enumerate() {
            let (i, out) = (i as u32, &mut children);
            discover::<O, O, _, _>(self, i, count, screen, &**cam, &*query, t, out, &mut landed);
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
            name: "sight",
            domain: Domain::Once,
            reads: vec![
                Read::Input { input: 0, how: Access::Calls },
                Read::Input { input: 1, how: Access::Calls },
                Read::Input { input: 4, how: Access::AtAny },
            ],
            writes: vec![Write::State],
            pure: true,
            apis: vec!["scalar", "wgsl"],
        }, FnDecl {
            name: "discover",
            domain: Domain::Items { input: 3 },
            reads: vec![
                Read::State,
                Read::Input { input: 0, how: Access::Calls },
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
        new: mr_core::node_maker(|k| {
            let oriented = k.output_holds(1, ray_query::ORIENTATION);
            Box::new(Node { tmax: k.get("tmax") as f32, oriented, seen: [0; 4], version: 0 })
        }),
        code: vec![
            ("wgsl", WGSL),
            ("scalar", ray_query::holdings_code!("discover, sight", "hits", "query")),
        ],
        meta: &[("is", "technique")],
        known: mr_core::known_maker(known::answers),
        cases: Default::default(),
    }
}
