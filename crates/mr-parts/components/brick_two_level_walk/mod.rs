//! A walk: steps a ray cell by cell through a voxel volume's bounds (Amanatides and Woo) and
//! stops at the first non-empty cell, in two levels. Over the bounds it lays bricks of `size`
//! cells a side (the knob `size`, 8, aligned from the bounds' lowest cell). Where its volume
//! offers `empty` (is this whole box empty?), each brick the ray enters is asked once, as the
//! walk first stands in it: an empty one is stepped over by one outer step to the face the ray
//! leaves it through (crossing the same faces at the same distances as the cell steps would),
//! the others are walked by the inner cell steps; else its plain code is built, the cell steps
//! alone. It hits exactly what the plain walk hits. Where its volume offers a cursor, the walk
//! keeps it from one lookup to the next.
use crate::edges::{ray_query::{Hit, Members}, voxel_volume::{VoxelVolume, stepping::Dda}};
use crate::nodes::volume_query::walks::{self, Stepping, Walk};
use mr_core::{Choices, Component, Cursor, KnobDecl, No, Off, Ray};

/// How it steps: by bricks of `size` cells a side.
#[derive(Clone, Copy)]
pub struct Steps {
    size: i32,
}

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
        let size = walk.steps.size.max(1);
        // The brick last asked.
        let mut asked = [i32::MIN; 3];
        let mut at = Cursor::default();
        for _ in 0..w.limit() {
            if walk.skips() {
                let origin = [0, 1, 2].map(|a| (w.cell[a] - lo[a]) / size);
                let mut found = None;
                if origin != asked {
                    asked = origin;
                    let clo = [0, 1, 2].map(|a| lo[a] + origin[a] * size);
                    let chi = [0, 1, 2].map(|a| (clo[a] + size).min(hi[a]));
                    if walk.empty(clo, chi, &mut at) {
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

pub fn component() -> Component {
    Component {
        knobs: vec![KnobDecl {
            name: "size",
            default: 8.0,
            doc: "the side of a brick, in cells (at least 1)",
            step: 1.0,
            ..Default::default()
        }],
        ..walks::component(
            "Steps through the volume's bounds to the first non-empty cell in two levels: bricks of a knob's size, the empty ones stepped over by the volume's empty-cube function, the others by cells.",
            vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{Node::cast}"))],
            |k| Steps { size: k.get("size") as i32 },
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::edges::{ray_query::{self, RayQuery}, voxel_volume};
    use super::*;
    use std::sync::Arc;

    /// Its hits, with and without the volume's empty-cube function, are the reference's.
    #[test]
    fn it_hits_what_the_references_stepping_hits() {
        let of = |cells: &[([i32; 3], u16)]| -> voxel_volume::Value {
            Arc::new(voxel_volume::Given { bounds: ([-1; 3], [5; 3]), cells: cells.to_vec() })
        };
        ray_query::hits_what_the_references_stepping_hits([
            &|cells, ray| Walk::<_, _, Off<Off<No>>>::over(of(cells), Steps { size: 3 }).cast(ray, 1000.0),
            &|cells, ray| Walk::<_, _, mr_core::On<Off<No>>>::over(of(cells), Steps { size: 3 }).cast(ray, 1000.0),
        ]);
    }
}
