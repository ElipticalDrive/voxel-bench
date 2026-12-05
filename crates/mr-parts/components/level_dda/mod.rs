//! A walk: steps a ray cell by cell through a voxel volume's bounds (Amanatides and Woo) and
//! stops at the first non-empty cell. Where its volume offers `empty` (is this whole box
//! empty?), its code asks it, largest first, of the aligned cubes of 16, 8, 4 and 2 cells a side
//! holding the cell it stands in (each cube asked once, as the walk first enters it) and jumps
//! over the first empty one to where the stepping would leave it, crossing the same faces at
//! the same distances (so it hits exactly what the plain walk hits); else its plain code is
//! built. Where its volume offers a cursor, the walk keeps it from one lookup to the next.
use crate::edges::{
    ray_query::{self, Hit, Set, RayQuery, Rules},
    voxel_volume::{self, VoxelVolume, stepping::{self, Dda}},
};
use mr_core::{
    Access, Choices, Component, Cursor, Domain, DynNode, FnDecl, Io, No, Off, Out, Pick, Ray, Read,
    Write, is_on,
};
use std::marker::PhantomData;

/// The shifts of the cubes asked, largest first: sides 16, 8, 4 and 2 cells; cubes are aligned
/// to their side.
const SHIFTS: [u32; 4] = [4, 3, 2, 1];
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
        // The cube last asked at each level.
        let mut asked = [[i32::MIN; 3]; SHIFTS.len()];
        let mut at = Cursor::default();
        for _ in 0..w.limit() {
            if skip {
                let mut found: Option<([i32; 3], [i32; 3])> = None;
                for (l, &shift) in SHIFTS.iter().enumerate() {
                    let origin = w.cell.map(|v| v >> shift);
                    if origin == asked[l] {
                        continue;
                    }
                    asked[l] = origin;
                    let (clo, chi) = (origin.map(|v| v << shift), origin.map(|v| (v + 1) << shift));
                    if is_empty(&self.0, cursor, clo, chi, &mut at) {
                        found = Some((clo, chi));
                        break;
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
    let limit = (w.hi.x - w.lo.x) + (w.hi.y - w.lo.y) + (w.hi.z - w.lo.z) + 1;
$if volume.empty
    var asked: array<vec3<i32>, 4>;
    for (var l = 0; l < 4; l++) { asked[l] = vec3<i32>(-2147483647 - 1); }
$end
$if volume.cursor
    var at: $volume.cursor;
$end
    for (var i = 0; i < limit; i++) {
$if volume.empty
        var found = false;
        var clo = vec3<i32>(0);
        var chi = vec3<i32>(0);
        for (var l = 0; l < 4; l++) {
            let shift = u32(4 - l);
            let origin = w.cell >> vec3<u32>(shift);
            if (all(origin == asked[l])) { continue; }
            asked[l] = origin;
            clo = origin << vec3<u32>(shift);
            chi = (origin + vec3<i32>(1)) << vec3<u32>(shift);
            var is_empty = false;
$if volume.cursor
            is_empty = $volume.empty_at(clo, chi, &at);
$else
            is_empty = $volume.empty(clo, chi);
$end
            if (is_empty) { found = true; break; }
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
            "Steps through the volume's bounds to the first non-empty cell, jumping empty cubes of 16, 8, 4 and 2 cells asked largest first.",
            mr_core::node_maker(|k| {
                let made = Make(ray_query::held_out(k, 0));
                mr_core::pick::<Off<Off<No>>, _, 2>(CHOICES.map(|c| k.offered(0, c)), made)
            }),
        )
    }
}
