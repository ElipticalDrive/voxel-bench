//! A walk: steps a ray cell by cell through a voxel volume's bounds (Amanatides and Woo) and
//! stops at the first non-empty cell, choosing the axis of each step with no branch: the
//! distances to the three faces are compared into masks (the lowest axis on a tie, as a branching
//! walk chooses) and the cell, the distance and the face crossed are selected or multiplied by
//! them. It never asks the volume's empty-cube function; where its volume offers a cursor, the
//! walk keeps it from one lookup to the next. It visits exactly the cells of the plain walk.
use crate::edges::{ray_query::{Hit, Members}, voxel_volume::{VoxelVolume, stepping::Dda}};
use crate::nodes::volume_query::walks::{self, Stepping, Walk};
use mr_core::{Choices, Component, Cursor, No, Off, Ray};

/// How it steps.
#[derive(Clone, Copy)]
pub struct Steps;

impl Stepping for Steps {
    const CHOOSES: &'static [&'static str] = &["cursor"];
    type Shape = Off<No>;
    fn find<V: VoxelVolume, C: Choices, O: Members>(
        walk: &Walk<V, Self, C>,
        ray: &Ray,
        tmax: f32,
        none: O,
    ) -> Option<Hit<O>> {
        let (lo, hi) = walk.bounds;
        let mut w = Dda::enter(ray, lo, hi, tmax)?;
        let mut at = Cursor::default();
        for _ in 0..w.limit() {
            let cell = w.cell;
            let material = walk.material(cell, &mut at);
            if material != 0 {
                return Some(Hit::of(none, w.t, cell, material).orientation(|| w.normal().map(f32::from)));
            }
            if !w.step_masked() {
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
$if volume.cursor
    var at: $volume.cursor;
$end
    for (var i = 0; i < limit; i++) {
$if volume.cursor
        let mat = $volume.material_at(w.cell, &at);
$else
        let mat = $volume.material(w.cell);
$end
        if (mat != 0u) {
            return $self.hit(w, mat);
        }
        w = volume_dda_step_masked(w, ray);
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
        "Steps through the volume's bounds to the first non-empty cell, choosing the axis of each step by comparison masks, with no branch.",
        vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{Node::cast}"))],
        |_| Steps,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::{
        ray_query::{Contact, Full, Orientation, RayQuery, Rules, Set, nearest_cell_in},
        voxel_volume,
    };
    use std::sync::Arc;

    /// Rays from in and around the bounds `[0, 4)` per axis, some along an axis or a face, hit
    /// each cell by both walks (with a cursor and without) as the reference's stepping does: the
    /// same distance, cell, material and face, bit for bit.
    #[test]
    fn it_hits_what_the_reference_steps_to() {
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = move || mr_seeded::next(&mut state);
        let cells: Vec<([i32; 3], u16)> = (0..64).filter(|_| next() % 5 == 0).map(|i| ([i % 4, i / 4 % 4, i / 16], 1 + i as u16 % 3)).collect();
        let volume: voxel_volume::Value = Arc::new(voxel_volume::Given { bounds: ([0; 3], [4; 3]), cells: cells.clone() });
        let plain = Walk::<_, _, Off<No>>::over(volume.clone(), Steps);
        let cursor = Walk::<_, _, mr_core::On<No>>::over(volume, Steps);
        let bits = |h: Option<Hit<Full>>| h.map(|h| (h.t.to_bits(), h.cell, h.material, h.part::<Orientation>().map(f32::to_bits)));
        let (mut hits, n) = (0, 4000);
        for k in 0..n {
            // Coordinates on a grid of quarters, so rays start on faces and edges too.
            let mut v = || (next() % 33) as f32 / 4.0 - 2.0;
            let origin = [v(), v(), v()];
            let mut dir = [v(), v(), v()];
            if k % 4 == 0 {
                dir[k / 4 % 3] = 0.0;
            }
            if dir == [0.0; 3] {
                continue;
            }
            let ray = Ray { origin, dir };
            let want = bits(nearest_cell_in(&cells, &ray, 1000.0, Rules { contact: Contact::Step, ..Rules::default() }, Full::NONE));
            assert_eq!(bits(plain.cast(&ray, 1000.0)), want, "{ray:?}");
            assert_eq!(bits(cursor.cast(&ray, 1000.0)), want, "{ray:?}, keeping a cursor");
            hits += usize::from(want.is_some());
        }
        assert!(hits > n / 10 && hits < n * 9 / 10, "{hits} hits of {n}");
    }
}
