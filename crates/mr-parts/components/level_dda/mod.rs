//! A walk: steps a ray cell by cell through a voxel volume's bounds (Amanatides and Woo) and
//! stops at the first non-empty cell. Where its volume offers `empty` (is this whole box
//! empty?), its code asks it, largest first, of the aligned cubes of 16, 8, 4 and 2 cells a side
//! holding the cell it stands in (each cube asked once, as the walk first enters it) and jumps
//! over the first empty one to where the stepping would leave it, crossing the same faces at
//! the same distances (so it hits exactly what the plain walk hits); else its plain code is
//! built. Where its volume offers a cursor, the walk keeps it from one lookup to the next.
use crate::edges::{ray_query::{Hit, Members}, voxel_volume::{VoxelVolume, stepping::Dda}};
use crate::nodes::volume_query::walks::{self, Stepping, Walk};
use mr_core::{Choices, Component, Cursor, No, Off, Ray};

/// The shifts of the cubes asked, largest first: sides 16, 8, 4 and 2 cells; cubes are aligned
/// to their side.
const SHIFTS: [u32; 4] = [4, 3, 2, 1];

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
        // The cube last asked at each level.
        let mut asked = [[i32::MIN; 3]; SHIFTS.len()];
        let mut at = Cursor::default();
        for _ in 0..w.limit() {
            if walk.skips() {
                let mut found: Option<([i32; 3], [i32; 3])> = None;
                for (l, &shift) in SHIFTS.iter().enumerate() {
                    let origin = w.cell.map(|v| v >> shift);
                    if origin == asked[l] {
                        continue;
                    }
                    asked[l] = origin;
                    let (clo, chi) = (origin.map(|v| v << shift), origin.map(|v| (v + 1) << shift));
                    if walk.empty(clo, chi, &mut at) {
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
    let limit = volume_dda_limit(w);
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
        "Steps through the volume's bounds to the first non-empty cell, jumping empty cubes of 16, 8, 4 and 2 cells asked largest first.",
        vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{Node::cast}"))],
        |_| Steps,
    )
}
