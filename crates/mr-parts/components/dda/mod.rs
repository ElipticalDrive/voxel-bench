//! A walk: steps a ray cell by cell through a voxel volume's bounds (Amanatides and Woo) and
//! stops at the first non-empty cell. Where its volume offers `empty` (is this whole box
//! empty?), its code asks it of each aligned cube of [`CUBE`] cells a side the walk enters and
//! jumps over an empty one to where the stepping would leave it, crossing the same faces at the
//! same distances (so it hits exactly what the plain walk hits); else its plain code is built.
//! Where its volume offers a cursor, the walk keeps it from one lookup to the next along the
//! ray (each lookup resuming where the last left off); else its code holds none.
use crate::edges::{
    ray_query::{self, Hit, Set, RayQuery, Rules},
    voxel_volume::{self, VoxelVolume, stepping::{self, Dda}},
};
use mr_core::{
    Access, Choices, Component, Cursor, Domain, DynNode, FnDecl, Io, No, Off, Out, Pick, Ray, Read,
    Write, is_on,
};
use std::marker::PhantomData;

/// The side of the cubes asked `empty`, in cells (`1 << SHIFT`); cubes are aligned to it.
const SHIFT: u32 = 2;
const CUBE: i32 = 1 << SHIFT;

/// The optional functions of its volume its code chooses by, in the order of its choices
/// ([`Choices`]): choice [`EMPTY`] the code asking `empty`, [`CURSOR`] the code keeping a cursor.
const CHOICES: [&str; 2] = ["empty", "cursor"];
const EMPTY: u32 = 0;
const CURSOR: u32 = 1;

/// The walk over volume `V`, its code chosen by `C` (when its node is made), with the volume's
/// bounds asked once when it is made (once a frame), not per ray.
pub struct Walk<V, C>(V, ([i32; 3], [i32; 3]), PhantomData<C>);

impl<V: VoxelVolume, C> Walk<V, C> {
    fn over(volume: V) -> Walk<V, C> {
        let bounds = volume.bounds();
        Walk(volume, bounds, PhantomData)
    }
}

impl<V: VoxelVolume, C: Choices, O: Set> RayQuery<O> for Walk<V, C> {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>> {
        let (skip, cursor) = const { (is_on::<C>(EMPTY), is_on::<C>(CURSOR)) };
        let (lo, hi) = self.1;
        let mut w = Dda::enter(ray, lo, hi, tmax)?;
        // The cube last asked.
        let mut asked = [i32::MIN; 3];
        let mut at = Cursor::default();
        for _ in 0..w.limit() {
            if skip && w.cell.map(|v| v >> SHIFT) != asked {
                asked = w.cell.map(|v| v >> SHIFT);
                let clo = asked.map(|v| v << SHIFT);
                let chi = clo.map(|v| v + CUBE);
                if if cursor { self.0.empty_at(clo, chi, &mut at) } else { self.0.empty(clo, chi) } {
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
    let limit = (w.hi.x - w.lo.x) + (w.hi.y - w.lo.y) + (w.hi.z - w.lo.z) + 1;
$if volume.empty
    var asked = vec3<i32>(-2147483647 - 1);
$end
$if volume.cursor
    var at: $volume.cursor;
$end
    for (var i = 0; i < limit; i++) {
$if volume.empty
        if (any((w.cell >> vec3<u32>(2u)) != asked)) {
            asked = w.cell >> vec3<u32>(2u);
            let clo = asked << vec3<u32>(2u);
$if volume.cursor
            if ($volume.empty_at(clo, clo + vec3<i32>(4), &at)) {
$else
            if ($volume.empty(clo, clo + vec3<i32>(4))) {
$end
                w = volume_dda_jump(w, ray, clo, clo + vec3<i32>(4));
                if (!w.inside) { return miss; }
                continue;
            }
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

/// The node; its field: the parts its query's hits hold ([`ray_query::held_out`]).
pub struct Node<C>(u32, PhantomData<C>);

/// Its query, for scalar code built together (the volume compiled in where the build gives it
/// as its provider's own value, the choices its volume's offers make given first) and its
/// node's own `call` alike: the walk over the volume.
#[inline]
pub fn cast<C: Choices, V: VoxelVolume>(_: C, _: &Node<C>, volume: V) -> Walk<V, C> {
    Walk::over(volume)
}

/// Its scalar code: its element function.
const SCALAR: &str = concat!(module_path!(), "::{cast}");

impl<C: Choices> DynNode for Node<C> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let volume: &voxel_volume::Value = io.input(0);
        ray_query::put(io, 0, self.0, cast(C::VALUE, self, volume.clone()));
    }
}

/// Makes its node with the choices it is given; its field: the parts its query's hits hold.
struct Make(u32);

impl Pick for Make {
    type Out = Box<dyn DynNode>;
    fn make<C: Choices>(self) -> Box<dyn DynNode> {
        Box::new(Node::<C>(self.0, PhantomData))
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![CHOICES.iter().fold(stepping::port("volume"), |p, c| p.chooses(c))],
        outputs: vec![ray_query::port("query").gives(ray_query::ORIENTATION)],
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
            "Steps cell by cell through the volume's bounds to the first non-empty cell.",
            mr_core::node_maker(|k| {
                let made = Make(ray_query::held_out(k, 0));
                mr_core::pick::<Off<Off<No>>, _, 2>(CHOICES.map(|c| k.offered(0, c)), made)
            }),
        )
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::ray_query::{Contact, Full, Orientation, axis_hit, nearest_cell_in};
    use std::sync::Arc;

    const CELLS: [[i32; 3]; 2] = [[0, 0, 1], [1, 1, 0]];

    /// The hit of a ray in the bounds `[0, 2)` per axis holding [`CELLS`], by each walk, which
    /// must be the bits of the reference's stepping.
    fn cast(origin: [f32; 3], dir: [f32; 3]) -> Option<Hit<Full>> {
        let cells = CELLS.map(|c| (c, 1)).to_vec();
        let ray = Ray { origin, dir };
        let want = nearest_cell_in::<Full>(&cells, &ray, 1000.0, Rules { contact: Contact::Step, ..Rules::default() });
        let volume: voxel_volume::Value = Arc::new(voxel_volume::Given { bounds: ([0; 3], [2; 3]), cells });
        let plain = Walk::<_, Off<Off<No>>>::over(volume.clone());
        let got: Option<Hit<Full>> = plain.cast(&ray, 1000.0);
        let skipping = Walk::<_, mr_core::On<Off<No>>>::over(volume);
        let skipping: Option<Hit<Full>> = skipping.cast(&ray, 1000.0);
        let bits = |h: Option<Hit<Full>>| h.map(|h| (h.t.to_bits(), h.cell, h.part::<Orientation>().map(f32::to_bits)));
        assert_eq!(bits(got), bits(want), "{ray:?}");
        assert_eq!(bits(skipping), bits(want), "{ray:?}, skipping");
        got
    }

    /// Each combination of what its volume offers makes a node of a type of its own, the walk
    /// built once per combination with each choice a constant in it.
    #[test]
    fn each_combination_of_offers_is_a_node_type_of_its_own() {
        let new = component().new;
        let mut types: Vec<_> = (0..1usize << CHOICES.len())
            .map(|bits| {
                let on = CHOICES.iter().enumerate().filter(|(i, _)| bits >> i & 1 == 1);
                let offered = on.map(|(_, &c)| (0, c)).collect();
                let knobs = mr_core::Knobs { offered, ..Default::default() };
                let node = new(&knobs);
                (*node).as_any().type_id()
            })
            .collect();
        types.sort();
        types.dedup();
        assert_eq!(types.len(), 1 << CHOICES.len());
    }

    /// A ray starting on the bounds' upper face z = 2: it is outside (each axis [lo, hi)), so
    /// going down it enters [0, 0, 1] across that face at t = (2 - 2) / -1 = -0; going up, or
    /// along the face, it never meets the bounds. On the lower face z = 0 it is inside.
    #[test]
    fn a_ray_starting_on_the_face_of_the_bounds() {
        assert_eq!(cast([0.5, 0.5, 2.0], [0.0, 0.0, -1.0]), Some(axis_hit(-0.0, [0, 0, 1], [0, 0, 1], 1)));
        assert_eq!(cast([0.5, 0.5, 2.0], [0.0, 0.0, 1.0]), None);
        assert_eq!(cast([0.5, 0.5, 2.0], [0.25, 0.0, 0.0]), None);
        assert_eq!(cast([1.5, 1.5, 0.0], [0.0, 0.0, 1.0]), Some(axis_hit(0.0, [1, 1, 0], [0, 0, 0], 1)));
    }

    /// Entering the bounds through an edge, x is crossed before y: from (3, 3, 0.5) along
    /// (-1, -1, 0) at t = 1 into [1, 1, 0], last across y. From (1, -1, 1.5) along (-1, 1, 0)
    /// at t = 1 the ray crosses x = 0, the bounds' own face, before it enters across y: a miss.
    #[test]
    fn a_ray_entering_the_bounds_through_an_edge() {
        assert_eq!(cast([3.0, 3.0, 0.5], [-1.0, -1.0, 0.0]), Some(axis_hit(1.0, [1, 1, 0], [0, 1, 0], 1)));
        assert_eq!(cast([1.0, -1.0, 1.5], [-1.0, 1.0, 0.0]), None);
    }
}
