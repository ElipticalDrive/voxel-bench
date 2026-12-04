//! Discovery by tile corners, lossy by design: a tile no ray of which can meet the volume's
//! bounds (as the camera bounds them) is left empty; otherwise the rays through its four corner
//! pixels ask the query. Corners that all meet one face (the side of the cell met that the ray
//! crosses, exposed in the volume) accept the tile: each of its pixels holds where its ray meets
//! that face's square (a pixel whose ray misses the square asks the query). Corners that all
//! miss accept a tile no larger than `sky` pixels a side as empty. A tile no larger than two
//! pixels a side is all corners: each holds its corner's answer. Any other tile is split into
//! four, given back as children for the next round. Lossy: something small between agreeing
//! corners (a cell in front of the face, a hole in it, a cell in the sky) is not seen. Nothing
//! hit: `Hit::MISS`. Work that creates work: its children reach its own tiles by an iterated
//! edge. What the camera sees of the volume's bounds is its state, made once a frame (`sight`).
//! Its hits hold the face's normal as their orientation where asked.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    faces::{self, Face},
    field::{self, Field},
    ray_query::{self, Hit, Set, RayQuery},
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

/// The tile's quarters (halves for a tile one pixel wide or high), none empty.
fn quarters(t: &Tile) -> impl Iterator<Item = Tile> {
    let (xm, ym) = ((t.x0 + t.x1).div_ceil(2), (t.y0 + t.y1).div_ceil(2));
    let t = *t;
    [(t.x0, xm), (xm, t.x1)]
        .into_iter()
        .flat_map(move |(x0, x1)| [(t.y0, ym), (ym, t.y1)].map(|(y0, y1)| Tile { x0, y0, x1, y1 }))
        .filter(|q| q.x0 < q.x1 && q.y0 < q.y1)
}

/// The face of `hit` (met along `ray`): of the sides of its cell the ray can cross going in, the
/// one whose plane the point met lies nearest, among those exposed in the volume (the cell
/// beside it empty); none where no such side is exposed.
pub fn face_of<S: Set, V: VoxelVolume + ?Sized>(volume: &V, ray: &Ray, hit: &Hit<S>) -> Option<Face> {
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
fn ask<I: Set, Q: RayQuery<I> + ?Sized, V: VoxelVolume + ?Sized>(query: &Q, volume: &V, ray: &Ray, tmax: f32) -> (Hit<I>, Option<Face>) {
    match query.cast(ray, tmax) {
        Some(h) => (h, face_of(volume, ray, &h)),
        None => (Hit::MISS, None),
    }
}

/// `hit` as a hit holding `O`, its orientation the face's normal.
fn holding<I: Set, O: Set>(hit: Hit<I>, face: Option<Face>) -> Hit<O> {
    let n = face.map_or([0.0; 3], |f| f.normal.map(f32::from));
    hit.to::<O>().orientation(|| n)
}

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
) where
    I: Set,
    O: Set,
    C: Camera + ?Sized,
    V: VoxelVolume + ?Sized,
    Q: RayQuery<I> + ?Sized,
{
    let Some(t) = clip(tile, node.seen) else { return };
    let index = |x: u32, y: u32| y * screen[0] + x;
    let mut at = [[t.x0, t.y0], [t.x1 - 1, t.y0], [t.x0, t.y1 - 1], [t.x1 - 1, t.y1 - 1]].to_vec();
    at.dedup();
    at.sort();
    at.dedup();
    let cast: Vec<_> = at.iter().map(|&px| ask::<I, _, _>(query, volume, &cam.ray(px, screen), node.tmax)).collect();
    let [w, h] = t.size();
    if w <= 2 && h <= 2 {
        for (&[x, y], &(hit, face)) in at.iter().zip(&cast) {
            hits.push((index(x, y), 0.0, holding(hit, face)));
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
                    Some(d) => holding::<I, O>(Hit::new(d, f.cell, f.material), Some(f)),
                    None => {
                        let (hit, face) = ask::<I, _, _>(query, volume, &ray, node.tmax);
                        holding(hit, face)
                    }
                };
                hits.push((index(x, y), 0.0, hit));
            }
        }
    } else if all_miss && w.max(h) <= node.sky {
        for y in t.y0..t.y1 {
            for x in t.x0..t.x1 {
                hits.push((index(x, y), 0.0, Hit::MISS));
            }
        }
    } else {
        children.extend(quarters(&t));
    }
}
ray_query::holdings!(discover<C: Camera, V: VoxelVolume, Q: RayQuery<I>>(node: &Node, i: u32,
    count: u32, screen: [u32; 2], cam: &C, volume: &V, query: &Q, tile: &Tile,
    children: &mut Vec<Tile>, hits: &mut Vec<(u32, f32, Hit<O>)>));

impl ray_query::Holding for Node {
    fn run<S: Set>(&mut self, io: &mut Io) {
        Node::run::<S>(self, io)
    }
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            let cam: camera::Value = io.input::<camera::Value>(0).clone();
            let volume: voxel_volume::Value = io.input::<voxel_volume::Value>(1).clone();
            let view = *io.input::<View>(4);
            sight(self, &*cam, &*volume, &view);
        } else {
            let held = self.held;
            ray_query::run(self, held, io)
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
    fn run<O: Set>(&self, io: &mut Io) {
        let cam: &camera::Value = io.input(0);
        let volume: &voxel_volume::Value = io.input(1);
        let query = ray_query::input::<ray_query::Plain>(io, 2);
        let tiles: &tiles::Value = io.input(3);
        let screen = io.extent;
        let mut values = vec![Hit::<O>::MISS; screen[0] as usize * screen[1] as usize];
        let (mut children, mut landed) = (vec![], vec![]);
        let count = tiles.len() as u32;
        for (i, t) in tiles.iter().enumerate() {
            let (i, out) = (i as u32, &mut children);
            discover::<ray_query::Plain, O, _, _, _>(self, i, count, screen, &**cam, &**volume, &*query, t, out, &mut landed);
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
        inputs: vec![camera::port("camera"), voxel_volume::port("volume"), ray_query::port("query"), tiles::port("tiles"), camera_data::port("view")],
        outputs: vec![tiles::port("children"), field::parted::<ray_query::Hits>("hits").gives(ray_query::ORIENTATION)],
        knobs: vec![
            KnobDecl { name: "tmax", default: 1000.0, doc: "how far rays go", ..Default::default() },
            KnobDecl { name: "sky", default: 4.0, doc: "the largest side (pixels) of a tile whose corners all miss accepted as empty", ..Default::default() },
        ],
        functions: vec![FnDecl {
            reads: vec![
                Read::Input { input: 0, how: Access::Calls },
                Read::Input { input: 1, how: Access::Calls },
                Read::Input { input: 4, how: Access::AtAny },
            ],
            writes: vec![Write::State],
            pure: true,
            apis: vec!["scalar"],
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
                Write::Output { port: 1, how: Out::Scatter(Combine::Unique, Extent { input: 4, shape: camera_data::pixels }) },
            ],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("discover", Domain::Items { input: 3 })
        }],
        code: vec![("scalar", ray_query::holdings_code!("discover, sight", "hits"))],
        meta: &[("is", "technique")],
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
    use crate::edges::{camera::Rays, ray_query::Full, voxel_volume::Given};

    /// The nearest of the given cells, each cast counted.
    struct Counted<'a>(&'a [([i32; 3], u16)], Cell<u32>);

    impl RayQuery<Full> for Counted<'_> {
        fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<Full>> {
            self.1.set(self.1.get() + 1);
            ray_query::nearest_cell(self.0, ray, tmax)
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
        discover::<Full, Full, _, _, _>(&node, 0, 1, [8, 8], &cam, &volume, &query, &t, &mut children, &mut landed);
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
        assert_eq!(query.cast(&aside, 1000.0).map(|h| h.cell), Some([2, 0, 3]), "a ray of its own sees it");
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
}
