//! Discovery by tile corners, lossy by design: a tile no ray of which can meet the volume's
//! bounds (as the camera bounds them) is left empty; otherwise the rays through its four corner
//! pixels ask the query. Corners that all meet one face (the side of the cell met that the ray
//! crosses, exposed in the volume) accept the tile: each of its pixels holds where its ray meets
//! that face's square (a pixel whose ray misses the square asks the query). Corners that all
//! miss accept a tile no larger than `sky` pixels a side as empty. A tile no larger than two
//! pixels a side is all corners: each holds its corner's answer. Any other tile is split into
//! four, given back as children for the next round. Lossy: something small between agreeing
//! corners (a cell in front of the face, a hole in it, a cell in the sky) is not seen. Nothing
//! hit: `Hit::miss(gives)`. Work that creates work: its children reach its own tiles by an iterated
//! edge. What the camera sees of the volume's bounds is its state, made once a frame (`sight`).
//! Its hits hold the face's normal as their orientation where asked, and the place on the face
//! from it (`ray_query::place`) where asked; the ray they are made from is computed whole
//! whatever of it is read (in WGSL through an identity no compiler sees through, else a
//! driver computes it otherwise once the direction is not written), so a part withheld changes
//! nothing that remains.
mod known;

use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    faces::{self, Face},
    field,
    ray_query::{self, Finds, Held, Hit, Members, Set, laid},
    tiles::{self, Tile},
    voxel_volume::{self, VoxelVolume},
};
use crate::edges::camera_data::{self, View};
use mr_core::{Extent, Access, Combine, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Ray, Read, Write};

pub struct Node {
    tmax: f32,
    /// The knob `sky`: the largest side of a tile whose corners all miss accepted as empty.
    sky: u32,
    /// The parts its hits hold.
    held: u32,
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

/// The face of `hit` (met along `ray`): of the sides of its cell the ray can cross going in, the
/// one whose plane the point met lies nearest, among those exposed in the volume (the cell
/// beside it empty); none where no such side is exposed, nor where the ray starts inside the
/// cell, crossing none.
fn face_of<S: Members, V: VoxelVolume + ?Sized>(volume: &V, ray: &Ray, hit: &Hit<S>) -> Option<Face> {
    if ray.origin.map(|o| o.floor() as i32) == hit.cell {
        return None;
    }
    let p = [0, 1, 2].map(|a| ray.origin[a] + ray.dir[a] * hit.t);
    let mut sides: Vec<(f32, usize)> = (0..3)
        .filter(|&a| ray.dir[a] != 0.0)
        .map(|a| {
            let plane = hit.cell[a] as f32 + if ray.dir[a] < 0.0 { 1.0 } else { 0.0 };
            ((p[a] - plane).abs(), a)
        })
        .collect();
    sides.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
    sides.into_iter().find_map(|(_, a)| {
        let mut normal = [0i8; 3];
        normal[a] = if ray.dir[a] < 0.0 { 1 } else { -1 };
        let mut beside = hit.cell;
        beside[a] += normal[a] as i32;
        (volume.material(beside) == 0).then_some(Face { cell: hit.cell, normal, material: hit.material })
    })
}

/// What the query answers along `ray`, with its face where it meets one.
fn ask<I: Members, Q: Finds + ?Sized, V: VoxelVolume + ?Sized>(
    query: &Q,
    volume: &V,
    ray: &Ray,
    tmax: f32,
    asks: I,
) -> (Hit<I>, Option<Face>) {
    match query.find(ray, tmax, asks) {
        Some(h) => (h, face_of(volume, ray, &h)),
        None => (Hit::miss(asks), None),
    }
}

/// `hit` along `ray` as a hit holding `O`, its orientation the face's normal, the place on the
/// face from it where held ([`Hit::placed`]).
fn holding<I: Members, O: Members>(
    hit: Hit<I>,
    face: Option<Face>,
    ray: &camera::Cast,
    gives: O,
) -> Hit<O> {
    let n = face.map_or([0.0; 3], |f| f.normal.map(f32::from));
    let h = hit.kept_in(gives).orientation(|| n);
    if h.material == 0 { h } else { h.placed(ray) }
}

/// The same in WGSL, `sight` once, `discover` one call per tile; children land in any order.
const WGSL: &str = concat!("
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
// The face of a hit at t in `cell` along `ray`: its normal and 1, or 0 for none (one
// it starts inside too).
fn $self.face_of(ray: Ray, t: f32, cell: vec3<i32>) -> vec4<i32> {
    if (all(vec3<i32>(floor(ray.origin)) == cell)) { return vec4<i32>(0); }
    var d = vec3<f32>(FAR);
    for (var a = 0u; a < 3u; a++) {
        if (ray.dir[a] != 0.0) {
            let plane = f32(cell[a]) + select(0.0, 1.0, ray.dir[a] < 0.0);
            d[a] = abs(ray.origin[a] + ray.dir[a] * t - plane);
        }
    }
    var tried = vec3<bool>(false);
    for (var k = 0u; k < 3u; k++) {
        var best = 3u;
        for (var a = 0u; a < 3u; a++) {
            if (!tried[a] && ray.dir[a] != 0.0 && (best == 3u || d[a] < d[best])) { best = a; }
        }
        if (best == 3u) { break; }
        tried[best] = true;
        var n = vec3<i32>(0);
        n[best] = select(-1, 1, ray.dir[best] < 0.0);
        if ($volume.material(cell + n) == 0u) { return vec4<i32>(n, 1); }
    }
    return vec4<i32>(0);
}
// Where `ray` meets the face of `cell` with normal `n` from its front, within tmax: t, else -1.
fn $self.meet(ray: Ray, cell: vec3<i32>, n: vec3<i32>) -> f32 {
    var a = 0u;
    if (n.y != 0) { a = 1u; } else if (n.z != 0) { a = 2u; }
    let s = f32(n[a]);
    let da = ray.dir[a];
    if (da * s >= 0.0) { return -1.0; }
    let plane = f32(cell[a] + select(0, 1, s > 0.0));
    let t = (plane - ray.origin[a]) / da;
    if (!(t >= 0.0 && t <= f32($knob.tmax))) { return -1.0; }
    let w = plane - ray.origin[a];
    let sg = sign(da);
    for (var k = 1u; k < 3u; k++) {
        let b = (a + k) % 3u;
        let lo = f32(cell[b]) - ray.origin[b];
        let hi = f32(cell[b]) + 1.0 - ray.origin[b];
        let q = sg * (w * ray.dir[b]);
        if (!(q >= sg * (lo * da) && q <= sg * (hi * da))) { return -1.0; }
    }
    return t;
}
// `x` itself, through an identity no compiler sees through: what is computed before it is
// computed whole, whatever reads it after (so a part withheld changes nothing remaining).
fn $self.opaque(x: vec3<f32>) -> vec3<f32> {
    return bitcast<vec3<f32>>(vec3<u32>(
        pack2x16unorm(unpack2x16unorm(bitcast<u32>(x.x))),
        pack2x16unorm(unpack2x16unorm(bitcast<u32>(x.y))),
        pack2x16unorm(unpack2x16unorm(bitcast<u32>(x.z)))));
}
fn $self.put(px: vec2<u32>, screen: vec2<u32>, t: f32, cell: vec3<i32>, material: u32, normal: vec3<i32>) {
    var out: $type.hits;
    out.t = t; out.cx = cell.x; out.cy = cell.y; out.cz = cell.z; out.material = material;
$holds hits.orientation
    out.nx = f32(normal.x); out.ny = f32(normal.y); out.nz = f32(normal.z);
$end
    // Computed whole whatever part of it is read.
    let made = $camera.ray(px, screen);
    let ray = Ray($self.opaque(made.origin), $self.opaque(made.dir));
", ray_query::placed_wgsl!(), "
    $scatter.hits(px.y * screen.x + px.x, 0.0, out);
}
// A pixel cast: its hit, its face's normal and 1 in w (0 for none).
fn $self.cast(px: vec2<u32>, screen: vec2<u32>, hit: ptr<function, $type.query>) -> vec4<i32> {
    let ray = $camera.ray(px, screen);
    *hit = $query.cast(ray, f32($knob.tmax));
    if ((*hit).material == 0u) { return vec4<i32>(0); }
    return $self.face_of(ray, (*hit).t, vec3<i32>((*hit).cx, (*hit).cy, (*hit).cz));
}
fn $self.quarter(q: Tile) {
    if (q.x0 < q.x1 && q.y0 < q.y1) { $emit.children(q); }
}
fn $self.discover(i: u32, count: u32, screen: vec2<u32>, t: Tile) {
    let seen = vec4<u32>($self.seen[0], $self.seen[1], $self.seen[2], $self.seen[3]);
    let c = Tile(max(t.x0, seen.x), max(t.y0, seen.y), min(t.x1, seen.z), min(t.y1, seen.w));
    if (c.x0 >= c.x1 || c.y0 >= c.y1) { return; }
    var at = array<vec2<u32>, 4>(vec2<u32>(c.x0, c.y0), vec2<u32>(c.x1 - 1u, c.y0), vec2<u32>(c.x0, c.y1 - 1u), vec2<u32>(c.x1 - 1u, c.y1 - 1u));
    var hits: array<$type.query, 4>;
    var faces: array<vec4<i32>, 4>;
    var cells: array<vec3<i32>, 4>;
    let w = c.x1 - c.x0;
    let h = c.y1 - c.y0;
    var one = true;
    var miss = true;
    // Corners that are the same pixel (a tile one pixel wide or high) cast once: `same[k]`.
    let same = array<u32, 4>(0u, select(1u, 0u, w == 1u), select(2u, 0u, h == 1u), select(select(3u, 1u, h == 1u), 2u, w == 1u));
    for (var k = 0u; k < 4u; k++) {
        var hit: $type.query;
        if (same[k] == k) {
            faces[k] = $self.cast(at[k], screen, &hit);
        } else {
            faces[k] = faces[same[k]];
            hit = hits[same[k]];
        }
        hits[k] = hit;
        cells[k] = vec3<i32>(hit.cx, hit.cy, hit.cz);
        if (hit.material != 0u) { miss = false; }
        if (faces[k].w == 0 || any(faces[k] != faces[0]) || any(cells[k] != cells[0]) || hit.material != hits[0].material) { one = false; }
    }
    if (w <= 2u && h <= 2u) {
        for (var k = 0u; k < 4u; k++) {
            if (same[k] != k) { continue; }
            $self.put(at[k], screen, hits[k].t, cells[k], hits[k].material, faces[k].xyz);
        }
        return;
    }
    if (one) {
        for (var y = c.y0; y < c.y1; y++) {
            for (var x = c.x0; x < c.x1; x++) {
                let ray = $camera.ray(vec2<u32>(x, y), screen);
                let d = $self.meet(ray, cells[0], faces[0].xyz);
                if (d >= 0.0) {
                    $self.put(vec2<u32>(x, y), screen, d, cells[0], hits[0].material, faces[0].xyz);
                } else {
                    var hit: $type.query;
                    let f = $self.cast(vec2<u32>(x, y), screen, &hit);
                    $self.put(vec2<u32>(x, y), screen, hit.t, vec3<i32>(hit.cx, hit.cy, hit.cz), hit.material, f.xyz);
                }
            }
        }
    } else if (miss && max(w, h) <= u32($knob.sky)) {
        for (var y = c.y0; y < c.y1; y++) {
            for (var x = c.x0; x < c.x1; x++) {
                $self.put(vec2<u32>(x, y), screen, 0.0, vec3<i32>(0), 0u, vec3<i32>(0));
            }
        }
    } else {
        let m = vec2<u32>((c.x0 + c.x1 + 1u) / 2u, (c.y0 + c.y1 + 1u) / 2u);
        $self.quarter(Tile(c.x0, c.y0, m.x, m.y));
        $self.quarter(Tile(c.x0, m.y, m.x, c.y1));
        $self.quarter(Tile(m.x, c.y0, c.x1, m.y));
        $self.quarter(Tile(m.x, m.y, c.x1, c.y1));
    }
}
");

/// What the camera sees of the volume's bounds on the output `view` gives the size of (nothing
/// for an empty volume), set as its state from those alone; for scalar code built together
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

/// Tile `tile` clipped to what the camera sees of the volume's bounds (its state): its corners
/// cast; accepted (its pixels' hits scattered there) or quartered into `children`; for scalar
/// code built together and its node's own `call` alike.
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
    (asks, gives): (I, O),
) where
    I: Members,
    O: Members,
    C: Camera + ?Sized,
    V: VoxelVolume + ?Sized,
    Q: Finds + ?Sized,
{
    let Some(t) = clip(tile, node.seen) else { return };
    let index = |x: u32, y: u32| y * screen[0] + x;
    let mut at = [[t.x0, t.y0], [t.x1 - 1, t.y0], [t.x0, t.y1 - 1], [t.x1 - 1, t.y1 - 1]].to_vec();
    at.dedup();
    at.sort();
    at.dedup();
    let rays: Vec<_> = at.iter().map(|&px| cam.ray(px, screen)).collect();
    let cast: Vec<_> = rays.iter().map(|ray| ask(query, volume, ray, node.tmax, asks)).collect();
    let [w, h] = t.size();
    if w <= 2 && h <= 2 {
        for ((&[x, y], &(hit, face)), ray) in at.iter().zip(&cast).zip(&rays) {
            hits.push((index(x, y), 0.0, holding(hit, face, ray, gives)));
        }
        return;
    }
    let first = cast[0].1;
    let one_face = first.is_some() && cast.iter().all(|c| c.1 == first);
    let all_miss = cast.iter().all(|c| c.0.material == 0);
    if one_face {
        let f = first.expect("a face");
        for y in t.y0..t.y1 {
            for x in t.x0..t.x1 {
                let ray = cam.ray([x, y], screen);
                let hit = match faces::meet(&f, ray.origin, ray.dir).filter(|&d| d <= node.tmax) {
                    Some(d) => holding(Hit::of(asks, d, f.cell, f.material), Some(f), &ray, gives),
                    None => {
                        let (hit, face) = ask(query, volume, &ray, node.tmax, asks);
                        holding(hit, face, &ray, gives)
                    }
                };
                hits.push((index(x, y), 0.0, hit));
            }
        }
    } else if all_miss && w.max(h) <= node.sky {
        for y in t.y0..t.y1 {
            for x in t.x0..t.x1 {
                hits.push((index(x, y), 0.0, Hit::miss(gives)));
            }
        }
    } else {
        children.extend(t.quarters());
    }
}
ray_query::holdings!(discover<C: Camera, V: VoxelVolume, Q: Finds>(node: &Node, i: u32,
    count: u32, screen: [u32; 2], cam: &C, volume: &V, query: &Q, tile: &Tile,
    children: &mut Vec<Tile>, hits: &mut Vec<(u32, f32, Hit<O>)>); sets);

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            let cam: camera::Value = io.input::<camera::Value>(0).clone();
            let volume: voxel_volume::Value = io.input::<voxel_volume::Value>(1).clone();
            let view = *io.input::<View>(4);
            sight(self, &*cam, &*volume, &view);
        } else {
            self.run(io)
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
    fn run(&self, io: &mut Io) {
        let held = Held::new(self.held);
        let cam: &camera::Value = io.input(0);
        let volume: &voxel_volume::Value = io.input(1);
        let query = ray_query::input(io, 2);
        let tiles: &tiles::Value = io.input(3);
        let screen = io.extent;
        let (children, values) = ray_query::settled(held, screen[0] as usize * screen[1] as usize, tiles.iter(), |i, count, t, out, landed| {
            let sets = (ray_query::Plain::NONE, held);
            discover(self, i, count, screen, &**cam, &**volume, &query, t, out, landed, sets)
        });
        io.put::<tiles::Value>(0, Arc::new(children));
        io.put::<laid::Value>(1, Arc::new(laid::HitField::of(held.bits(), &values)));
    }
}

pub type Is<'s> = crate::nodes::tiled_hits::TiledHits<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![camera::port("camera"), voxel_volume::port("volume"), ray_query::port("query"), tiles::port("tiles").starts_as("first"), camera_data::port("view"), tiles::port("first").optional()],
        outputs: vec![tiles::port("children"), ray_query::casting(field::parted::<ray_query::Hits>("hits").gives(ray_query::ORIENTATION))],
        knobs: vec![
            KnobDecl { name: "tmax", default: Some(1000.0), doc: "how far rays go", ..Default::default() },
            KnobDecl { name: "sky", default: Some(4.0), doc: "the largest side (pixels) of a tile whose corners all miss accepted as empty", step: 1.0, ..Default::default() },
        ],
        functions: vec![FnDecl {
            reads: vec![
                Read::Input { input: 0, how: Access::Calls },
                Read::Input { input: 1, how: Access::Calls },
                Read::Input { input: 4, how: Access::AtAny },
            ],
            writes: vec![Write::State],
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("sight", Domain::Once)
        }, FnDecl {
            reads: vec![
                Read::State,
                Read::Input { input: 0, how: Access::Calls },
                Read::Input { input: 1, how: Access::Calls },
                Read::Input { input: 2, how: Access::Calls },
                Read::Input { input: 3, how: Access::AtOwn },
            ],
            writes: vec![
                Write::Output { port: 0, how: Out::Work },
                Write::Output { port: 1, how: Out::Scatter(Combine::Unique, Extent { input: 4, shape: &camera_data::PIXELS }) },
            ],
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("discover", Domain::Items { input: 3 })
        }],
        code: vec![("wgsl", WGSL), ("scalar", ray_query::holdings_code!("discover", ["sight"], "hits", "query"))],
        meta: &[("is", "technique")],
        known: mr_core::known_maker(known::answers),
        loss: mr_core::Loss::Design,
        ..Component::new(
            "Lossy: tiles accepted where their corner rays meet one face (each pixel then meets that face's square) or all miss (small tiles), else split; small tiles cast.",
            mr_core::node_maker(|k| {
                let held = ray_query::held_out(k, 1);
                Box::new(Node { tmax: k.get("tmax") as f32, sky: k.get("sky") as u32, held, seen: [0; 4], version: 0 })
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::edges::ray_query::{Set};
    use crate::edges::{camera::Rays, ray_query::Full, voxel_volume::Given};

    /// The nearest of the given cells, each cast counted.
    struct Counted<'a>(&'a [([i32; 3], u16)], Cell<u32>);

    impl Finds for Counted<'_> {
        fn find<O: Members>(&self, ray: &Ray, tmax: f32, none: O) -> Option<Hit<O>> {
            self.1.set(self.1.get() + 1);
            ray_query::nearest_cell(self.0, ray, tmax, none)
        }
    }

    /// A tile of 8 x 8 pixels, parallel rays along +z from `[x, y]` = (pixel + 0.5) * `step`
    /// onto a wall of cells at z = 4 from x, y = 0 to 3, besides the `more` cells: the
    /// discoverer's hits by pixel, its children and the rays cast; pixel (4, 4) along `aside`
    /// where given.
    fn tile(step: f32, more: &[([i32; 3], u16)], aside: Option<Ray>) -> (Vec<Hit<Full>>, Vec<Tile>, u32) {
        let mut cells: Vec<_> = (0..16).map(|k| ([k % 4, k / 4, 4], 1)).collect();
        cells.extend_from_slice(more);
        let volume = Given { bounds: ([-8; 3], [8; 3]), cells: cells.clone() };
        let ray = |k: u32| Ray { origin: [((k % 8) as f32 + 0.5) * step, ((k / 8) as f32 + 0.5) * step, 0.0], dir: [0.0, 0.0, 1.0] };
        let cam = Rays((0..64).map(|k| if k == 36 { aside.unwrap_or(ray(k)) } else { ray(k) }).collect());
        let node = Node { tmax: 1000.0, sky: 4, held: 1, seen: [0, 0, 8, 8], version: 0 };
        let query = Counted(&cells, Cell::new(0));
        let (mut children, mut landed) = (vec![], vec![]);
        let t = Tile { x0: 0, y0: 0, x1: 8, y1: 8 };
        discover(&node, 0, 1, [8, 8], &cam, &volume, &query, &t, &mut children, &mut landed, (Full::NONE, Full::NONE));
        let mut hits = vec![Hit::MISS; 64];
        for (k, _, h) in landed {
            hits[k as usize] = h;
        }
        (hits, children, query.1.get())
    }

    /// Corners on one face: the tile accepted on four rays, every pixel on that face with its
    /// normal; corners on two cells: split on four rays, nothing written.
    #[test]
    fn corners_on_one_face_accept_the_tile() {
        let (hits, children, rays) = tile(0.1, &[], None);
        assert_eq!((children.len(), rays), (0, 4));
        assert!(hits.iter().all(|h| h.cell == [0, 0, 4] && h.t == 4.0 && h.part::<ray_query::Orientation>() == [0.0, 0.0, -1.0]));
        let (hits, children, rays) = tile(0.5, &[], None);
        assert_eq!((children.len(), rays), (4, 4));
        assert!(hits.iter().all(|h| h.material == 0));
    }

    /// Lossy: a cell in front of the face that only a ray between agreeing corners passes
    /// through is not seen (pixel (4, 4) aimed slanting at the face through cell [2, 0, 3]).
    #[test]
    fn a_cell_between_agreeing_corners_is_missed() {
        let aside = Ray { origin: [5.5, 0.5, 2.5], dir: [-5.0, 0.0, 1.5] };
        let (hits, children, rays) = tile(0.1, &[([2, 0, 3], 2)], Some(aside));
        assert_eq!((children.len(), rays), (0, 4));
        assert_eq!(hits[36].cell, [0, 0, 4]);
        let query = Counted(&[([2, 0, 3], 2), ([0, 0, 4], 1)], Cell::new(0));
        assert_eq!(query.find(&aside, 1000.0, Full::NONE).map(|h| h.cell), Some([2, 0, 3]), "a ray of its own sees it");
    }

    /// The face of a hit is the side its ray crosses going in, a hidden side passed over.
    #[test]
    fn the_face_is_the_exposed_side_crossed() {
        let volume = Given { bounds: ([-8; 3], [8; 3]), cells: vec![([0, 0, 0], 1), ([0, 0, -1], 1)] };
        let ray = Ray { origin: [0.5, 0.5, 3.0], dir: [0.0, 0.0, -1.0] };
        let hit = Hit::<Full>::new(2.0, [0, 0, 0], 1);
        assert_eq!(face_of(&volume, &ray, &hit), Some(Face { cell: [0, 0, 0], normal: [0, 0, 1], material: 1 }));
        // At the edge of x = 0 and z = 1, both sides crossed: the lower axis, unless hidden.
        let ray = Ray { origin: [-1.0, 0.5, 2.0], dir: [0.5, 0.0, -0.5] };
        let hit = Hit::<Full>::new(2.0, [0, 0, 0], 1);
        assert_eq!(face_of(&volume, &ray, &hit).map(|f| f.normal), Some([-1, 0, 0]));
        let hidden = Given { bounds: ([-8; 3], [8; 3]), cells: vec![([0, 0, 0], 1), ([-1, 0, 0], 1)] };
        assert_eq!(face_of(&hidden, &ray, &hit).map(|f| f.normal), Some([0, 0, 1]));
    }

    /// A ray starting inside a cell meets it through none of its faces, also from a point on its
    /// lower side, which is the cell's; from its upper side, outside it, through that side.
    #[test]
    fn a_ray_starting_inside_a_cell_meets_no_face() {
        let volume = Given { bounds: ([-8; 3], [8; 3]), cells: vec![([0, 0, 0], 1)] };
        let from = |x: f32, along: f32| {
            let hit = Hit::<Full>::new(0.0, [0, 0, 0], 1);
            face_of(&volume, &Ray { origin: [x, 0.5, 0.5], dir: [along, 0.0, 0.0] }, &hit).map(|f| f.normal)
        };
        assert_eq!([from(0.5, 1.0), from(0.0, 1.0), from(1.0, -1.0)], [None, None, Some([1, 0, 0])]);
    }
}
