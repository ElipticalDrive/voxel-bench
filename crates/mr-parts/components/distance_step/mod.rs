//! A walk: steps a ray cell by cell through a voxel volume's bounds (Amanatides and Woo) and
//! stops at the first non-empty cell. Where its volume offers `empty` (is this whole box
//! empty?), its code asks it of the cube around the cell it stands in, its side doubling from 3
//! cells to 65 (as long as the cube is empty: sphere tracing over the volume's own question),
//! and jumps over the largest empty cube to where the stepping would leave it, crossing the
//! same faces at the same distances (so it hits exactly what the plain walk hits); else its
//! plain code is built.
use crate::edges::{ray_query::{Hit, Members}, voxel_volume::{VoxelVolume, stepping::Dda}};
use crate::nodes::volume_query::walks::{self, Stepping, Walk};
use mr_core::{Choices, Component, No, Off, Ray};

/// The largest radius asked (the box is `2 * radius + 1` cells a side); the radius doubles
/// from 1.
const MAX_RADIUS: i32 = 32;

/// How it steps.
#[derive(Clone, Copy)]
pub struct Steps;

impl Stepping for Steps {
    const CHOOSES: &'static [&'static str] = &["empty"];
    type Shape = Off<No>;
    fn find<V: VoxelVolume, C: Choices, O: Members>(
        walk: &Walk<V, Self, C>,
        ray: &Ray,
        tmax: f32,
        none: O,
    ) -> Option<Hit<O>> {
        let (lo, hi) = walk.bounds;
        let mut w = Dda::enter(ray, lo, hi, tmax)?;
        for _ in 0..w.limit() {
            if walk.skips() {
                let mut found: Option<([i32; 3], [i32; 3])> = None;
                let mut radius = 1;
                while radius <= MAX_RADIUS {
                    let (clo, chi) = (w.cell.map(|v| v - radius), w.cell.map(|v| v + radius + 1));
                    if !walk.volume.empty(clo, chi) {
                        break;
                    }
                    found = Some((clo, chi));
                    radius *= 2;
                }
                if let Some((clo, chi)) = found {
                    if !w.jump(clo, chi) {
                        return None;
                    }
                    continue;
                }
            }
            let cell = w.cell;
            let material = walk.volume.material(cell);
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
    for (var i = 0; i < limit; i++) {
$if volume.empty
        var found = false;
        var clo = vec3<i32>(0);
        var chi = vec3<i32>(0);
        for (var radius = 1; radius <= 32; radius *= 2) {
            let blo = w.cell - vec3<i32>(radius);
            let bhi = w.cell + vec3<i32>(radius + 1);
            if (!$volume.empty(blo, bhi)) { break; }
            found = true;
            clo = blo;
            chi = bhi;
        }
        if (found) {
            w = volume_dda_jump(w, ray, clo, chi);
            if (!w.inside) { return miss; }
            continue;
        }
$end
        let m = $volume.material(w.cell);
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
        "Steps through the volume's bounds to the first non-empty cell, jumping the largest empty cube around the cell found by doubling its side.",
        vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{Node::cast}"))],
        |_| Steps,
    )
}
