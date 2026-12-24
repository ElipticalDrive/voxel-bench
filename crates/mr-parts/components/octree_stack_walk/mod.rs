//! A walk: steps a ray cell by cell through a voxel volume's bounds (Amanatides and Woo) and
//! stops at the first non-empty cell. Over the bounds it lays an implicit octree (the smallest
//! cube from the lowest cell holding them, halved down to cubes of 2 cells). Where its volume
//! offers `empty` (is this whole box empty?), it descends from the root to the cell by asking
//! it of the cube of each level below, keeping the cubes found not empty on an explicit stack
//! of levels (popped when the walk leaves one, so a cube is asked once as the walk enters it),
//! and jumps over the first empty cube to where the stepping would leave it, crossing the same
//! faces at the same distances (so it hits exactly what the plain walk hits); else its plain
//! code is built. Where its volume offers a cursor, the walk keeps it from one lookup to the
//! next.
use crate::edges::{ray_query::{Hit, Members}, voxel_volume::{VoxelVolume, stepping::Dda}};
use crate::nodes::volume_query::walks::{self, Stepping, Walk};
use mr_core::{Choices, Component, Cursor, No, Off, Ray};

/// The origin of the cube of level `l` holding `cell`, aligned from `lo`.
#[inline]
fn origin(lo: [i32; 3], cell: [i32; 3], l: u32) -> [i32; 3] {
    [0, 1, 2].map(|a| lo[a] + (((cell[a] - lo[a]) >> l) << l))
}

/// How it steps.
#[derive(Clone, Copy)]
pub struct Steps;

impl Stepping for Steps {
    const CHOOSES: &'static [&'static str] = &["empty", "cursor"];
    type Shape = Off<Off<No>>;
    fn find<V: VoxelVolume, C: Choices, O: Members>(
        walk: &Walk<V, Self, C>,
        ray: &Ray,
        tmax: f32,
        none: O,
    ) -> Option<Hit<O>> {
        let (lo, hi) = walk.bounds;
        let mut w = Dda::enter(ray, lo, hi, tmax)?;
        // The root's level: the smallest cube from the bounds' lowest cell holding them (a cube
        // of level `l` is `1 << l` cells a side, aligned from there).
        let extent = (0..3).map(|a| hi[a] - lo[a]).max().unwrap_or(1) as u32;
        let root = (1..30).find(|&l| 1u32 << l >= extent).unwrap_or(30);
        let mut known = [[0i32; 3]; 32];
        known[root as usize] = lo;
        let mut top = root;
        let mut at = Cursor::default();
        for _ in 0..w.limit() {
            if walk.skips() {
                let mut found: Option<([i32; 3], [i32; 3])> = None;
                // Pop the levels whose node no longer holds the cell, then descend by asking each
                // level below the top; the levels not empty are pushed.
                while top < root && origin(lo, w.cell, top) != known[top as usize] {
                    top += 1;
                }
                while top > 1 {
                    let l = top - 1;
                    let o = origin(lo, w.cell, l);
                    let (clo, chi) = (o, o.map(|v| v + (1 << l)));
                    if walk.empty(clo, chi, &mut at) {
                        found = Some((clo, chi));
                        break;
                    }
                    known[l as usize] = o;
                    top = l;
                }
                if let Some((clo, chi)) = found {
                    if !w.jump(clo, chi) {
                        return None;
                    }
                    continue;
                }
            }
            let cell = w.cell;
            let material = walk.material(cell, &mut at);
            if material != 0 {
                return Some(Hit::of(none, w.t, cell, material).orientation(|| w.normal().map(f32::from)));
            }
            if !w.step() {
                return None;
            }
        }
        None
    }
}

/// The same walk in WGSL.
const WGSL: &str = concat!(
    crate::edges::voxel_volume::stepping::hit_wgsl!(),
    "
fn $self.query.cast(ray: Ray, tmax: f32) -> $type.query {
    var miss: $type.query;
    var w = volume_dda_enter(ray, $volume.bounds_min(), $volume.bounds_max(), tmax);
    if (!w.inside) { return miss; }
    let lo = w.lo;
    let hi = w.hi;
    let limit = volume_dda_limit(w);
$if volume.empty
    let extent = max(hi.x - lo.x, max(hi.y - lo.y, hi.z - lo.z));
    var root = 1u;
    for (; root < 30u && (1u << root) < u32(extent); root++) {}
    var known: array<vec3<i32>, 32>;
    known[root] = lo;
    var top = root;
$end
$if volume.cursor
    var at: $volume.cursor;
$end
    for (var i = 0; i < limit; i++) {
$if volume.empty
        var found = false;
        var clo = vec3<i32>(0);
        var chi = vec3<i32>(0);
        for (; top < root; top++) {
            let o = lo + ((((w.cell - lo) >> vec3<u32>(top)) << vec3<u32>(top)));
            if (all(o == known[top])) { break; }
        }
        for (; top > 1u; ) {
            let l = top - 1u;
            let o = lo + ((((w.cell - lo) >> vec3<u32>(l)) << vec3<u32>(l)));
            var is_empty = false;
$if volume.cursor
            is_empty = $volume.empty_at(o, o + vec3<i32>(1 << l), &at);
$else
            is_empty = $volume.empty(o, o + vec3<i32>(1 << l));
$end
            if (is_empty) {
                found = true;
                clo = o;
                chi = o + vec3<i32>(1 << l);
                break;
            }
            known[l] = o;
            top = l;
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
            return $self.hit(w, m);
        }
        w = volume_dda_step(w, ray);
        if (!w.inside) { return miss; }
    }
    return miss;
}
"
);

/// Its node, of the choices `C`.
pub type Node<C> = walks::Node<Steps, C>;

pub type Is<'s> = crate::nodes::volume_query::VolumeQuery<'s>;

pub fn component() -> Component {
    walks::component(
        "Steps through the volume's bounds to the first non-empty cell, descending an implicit octree by the volume's empty-cube function with a stack of levels.",
        vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{Node::cast}"))],
        |_| Steps,
    )
}
