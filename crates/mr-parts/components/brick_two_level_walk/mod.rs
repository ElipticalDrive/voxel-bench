//! A walk: steps a ray cell by cell through a voxel volume's bounds (Amanatides and Woo) and
//! stops at the first non-empty cell, in two levels. Over the bounds it lays bricks of `size`
//! cells a side (the knob `size`, 8, aligned from the bounds' lowest cell). Where its volume
//! offers `empty` (is this whole box empty?), each brick the ray enters is asked once, as the
//! walk first stands in it: an empty one is stepped over by one outer step to the face the ray
//! leaves it through (crossing the same faces at the same distances as the cell steps would),
//! the others are walked by the inner cell steps; else its plain code is built, the cell steps
//! alone. It hits exactly what the plain walk hits. Where its volume offers a cursor, the walk
//! keeps it from one lookup to the next.
use crate::edges::{
    ray_query::{self, Hit, Set, RayQuery, Rules},
    voxel_volume::{self, VoxelVolume, stepping::{self, Dda}},
};
use mr_core::{
    Access, Choices, Component, Cursor, Domain, DynNode, FnDecl, Io, KnobDecl, No, Off, Out, Pick, Ray, Read,
    Write, is_on,
};
use std::marker::PhantomData;

/// The optional functions of its volume its code chooses by, in the order of its choices
/// ([`Choices`]): choice [`EMPTY`] the code asking `empty`, [`CURSOR`] the code keeping a cursor.
const CHOICES: [&str; 2] = ["empty", "cursor"];
const EMPTY: u32 = 0;
const CURSOR: u32 = 1;

/// Whether the box `lo..hi` is empty, asked with the cursor where the walk keeps one.
#[inline]
fn is_empty<V: VoxelVolume>(v: &V, cursor: bool, lo: [i32; 3], hi: [i32; 3], at: &mut Cursor) -> bool {
    if cursor { v.empty_at(lo, hi, at) } else { v.empty(lo, hi) }
}

/// The walk over volume `V`, its code chosen by `C` (when its node is made), with the volume's
/// bounds asked once when it is made (once a frame), not per ray.
pub struct Walk<V, C>(V, ([i32; 3], [i32; 3]), i32, PhantomData<C>);

impl<V: VoxelVolume, C> Walk<V, C> {
    fn over(volume: V, size: i32) -> Walk<V, C> {
        let bounds = volume.bounds();
        Walk(volume, bounds, size, PhantomData)
    }
}

impl<V: VoxelVolume, C: Choices, O: Set> RayQuery<O> for Walk<V, C> {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>> {
        let (skip, cursor) = const { (is_on::<C>(EMPTY), is_on::<C>(CURSOR)) };
        let (lo, hi) = self.1;
        let mut w = Dda::enter(ray, lo, hi, tmax)?;
        let size = self.2.max(1);
        // The brick last asked.
        let mut asked = [i32::MIN; 3];
        let mut at = Cursor::default();
        for _ in 0..w.limit() {
            if skip {
                let origin = [0, 1, 2].map(|a| (w.cell[a] - lo[a]) / size);
                let mut found = None;
                if origin != asked {
                    asked = origin;
                    let clo = [0, 1, 2].map(|a| lo[a] + origin[a] * size);
                    let chi = [0, 1, 2].map(|a| (clo[a] + size).min(hi[a]));
                    if is_empty(&self.0, cursor, clo, chi, &mut at) {
                        found = Some((clo, chi));
                    }
                }
                if let Some((clo, chi)) = found {
                    if !w.jump(clo, chi) {
                        return None;
                    }
                    continue;
                }
            }
            let cell = w.cell;
            let material = if cursor { self.0.material_at(cell, &mut at) } else { self.0.material(cell) };
            if material != 0 {
                return Some(Hit::new(w.t, cell, material).orientation(|| w.normal().map(f32::from)));
            }
            if !w.step() {
                return None;
            }
        }
        None
    }
}

/// The same walk in WGSL.
const WGSL: &str = "
fn $self.query.cast(ray: Ray, tmax: f32) -> $type.query {
    var miss: $type.query;
    var w = volume_dda_enter(ray, $volume.bounds_min(), $volume.bounds_max(), tmax);
    if (!w.inside) { return miss; }
    let lo = w.lo;
    let hi = w.hi;
    let limit = (hi.x - lo.x) + (hi.y - lo.y) + (hi.z - lo.z) + 1;
$if volume.empty
    let size = max(i32($knob.size), 1);
    var asked = vec3<i32>(-2147483647 - 1);
$end
$if volume.cursor
    var at: $volume.cursor;
$end
    for (var i = 0; i < limit; i++) {
$if volume.empty
        var found = false;
        var clo = vec3<i32>(0);
        var chi = vec3<i32>(0);
        let origin = (w.cell - lo) / vec3<i32>(size);
        if (any(origin != asked)) {
            asked = origin;
            clo = lo + origin * size;
            chi = min(clo + vec3<i32>(size), hi);
            var is_empty = false;
$if volume.cursor
            is_empty = $volume.empty_at(clo, chi, &at);
$else
            is_empty = $volume.empty(clo, chi);
$end
            found = is_empty;
        }
        if (found) {
            w = volume_dda_jump(w, ray, clo, chi);
            if (!w.inside) { return miss; }
            continue;
        }
$end
$if volume.cursor
        let m = $volume.material_at(w.cell, &at);
$else
        let m = $volume.material(w.cell);
$end
        if (m != 0u) {
            var h: $type.query;
            h.t = w.t; h.cx = w.cell.x; h.cy = w.cell.y; h.cz = w.cell.z; h.material = m;
$holds query.orientation
            let normal = volume_dda_normal(w);
            h.nx = f32(normal.x); h.ny = f32(normal.y); h.nz = f32(normal.z);
$end
            return h;
        }
        w = volume_dda_step(w, ray);
        if (!w.inside) { return miss; }
    }
    return miss;
}
";

/// The node; its fields: the parts its query's hits hold ([`ray_query::held_out`]), the size of a brick.
pub struct Node<C>(u32, i32, PhantomData<C>);

/// Its query, for scalar code built together (the volume compiled in where the build gives it
/// as its provider's own value, the choices its volume's offers make given first) and its
/// node's own `call` alike: the walk over the volume.
#[inline]
pub fn cast<C: Choices, V: VoxelVolume>(_: C, node: &Node<C>, volume: V) -> Walk<V, C> {
    Walk::over(volume, node.1)
}

/// Its scalar code: its element function.
const SCALAR: &str = concat!(module_path!(), "::{cast}");

impl<C: Choices> DynNode for Node<C> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let volume: &voxel_volume::Value = io.input(0);
        ray_query::put(io, 0, self.0, cast(C::VALUE, self, volume.clone()));
    }
}

/// Makes its node with the choices it is given; its fields: the parts its query's hits hold, the size.
struct Make(u32, i32);

impl Pick for Make {
    type Out = Box<dyn DynNode>;
    fn make<C: Choices>(self) -> Box<dyn DynNode> {
        Box::new(Node::<C>(self.0, self.1, PhantomData))
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![CHOICES.iter().fold(stepping::port("volume"), |p, c| p.chooses(c))],
        outputs: vec![ray_query::port("query").gives(ray_query::ORIENTATION)],
        knobs: vec![KnobDecl {
            name: "size",
            default: 8.0,
            doc: "the side of a brick, in cells (at least 1)",
            ..Default::default()
        }],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("cast", Domain::Open)
        }],
        code: vec![("wgsl", WGSL), ("scalar", SCALAR)],
        meta: &[("is", "technique")],
        // It visits exactly the cells of a walk stepping face by face, from outside the bounds
        // too; in wgsl, of faces met at once, the one the device's division rounds nearer.
        cases: Rules::stepping(&["scalar"], &["wgsl"]),
        ..Component::new(
            "Steps through the volume's bounds to the first non-empty cell in two levels: bricks of a knob's size, the empty ones stepped over by the volume's empty-cube function, the others by cells.",
            mr_core::node_maker(|k| {
                let made = Make(ray_query::held_out(k, 0), k.get("size") as i32);
                mr_core::pick::<Off<Off<No>>, _, 2>(CHOICES.map(|c| k.offered(0, c)), made)
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::ray_query::{Contact, Full, Orientation, Rules, nearest_cell_in};
    use std::sync::Arc;

    /// Rays from a generator of fixed seed, a third of them on a grid of quarters (so that
    /// faces are met at once), against cells of a volume with bounds `[-1, 5)`: the hits of
    /// the walk, with and without the volume's empty-cube function, against the reference's
    /// stepping, bit by bit; the count of those that differ.
    fn differing() -> (usize, Option<String>) {
        let mut seed = 12345u64;
        let mut random = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((seed >> 33) as u32 % 1000) as f32 / 1000.0
        };
        let (mut bad, mut first) = (0, None);
        for k in 0..3000 {
            let mut cells: Vec<([i32; 3], u16)> = (0..40).map(|_| ([0; 3].map(|_| (random() * 6.0) as i32 - 1), 1)).collect();
            cells.sort_by_key(|c| (c.0[2], c.0[1], c.0[0]));
            cells.dedup_by_key(|c| c.0);
            let snap = |v: f32| if k % 3 == 0 { (v * 4.0).round() / 4.0 } else { v };
            let origin = [0; 3].map(|_| snap(random() * 12.0 - 3.0));
            let dir = [0; 3].map(|_| snap(random() * 2.0 - 1.0));
            let ray = Ray { origin, dir };
            let rules = Rules { contact: Contact::Step, ..Rules::default() };
            let want = nearest_cell_in::<Full>(&cells, &ray, 1000.0, rules);
            let volume: voxel_volume::Value = Arc::new(voxel_volume::Given { bounds: ([-1; 3], [5; 3]), cells });
            let bits = |h: Option<Hit<Full>>| h.map(|h| (h.t.to_bits(), h.cell, h.part::<Orientation>().map(f32::to_bits)));
            let plain: Option<Hit<Full>> = Walk::<_, Off<Off<No>>>::over(volume.clone(), 3).cast(&ray, 1000.0);
            let skipping: Option<Hit<Full>> = Walk::<_, mr_core::On<Off<No>>>::over(volume, 3).cast(&ray, 1000.0);
            for got in [plain, skipping] {
                if bits(got) != bits(want) {
                    bad += 1;
                    first.get_or_insert_with(|| format!("{ray:?}: got {:?}, want {:?}", bits(got), bits(want)));
                }
            }
        }
        (bad, first)
    }

    /// Its hits are the reference's, bit by bit, rays meeting faces at once among them.
    #[test]
    fn it_hits_what_the_references_stepping_hits() {
        let (bad, first) = differing();
        assert_eq!(bad, 0, "the first {first:?}");
    }
}
