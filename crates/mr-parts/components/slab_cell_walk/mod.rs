//! A walk: steps a ray cell by cell through a voxel volume's bounds and stops at the first
//! non-empty cell, keeping no incremental state: at each step the box of the current cell is
//! met with the ray anew by the slab method (the distance to the far face of each axis, the
//! least the exit, the lowest axis on a tie), no distance carried from the step before, and the
//! next cell is the one across the exit face. Where the ray leaves the cell through an edge or
//! a corner it crosses one face at a time, the lowest axis first, so the cells between that the
//! ray is in for no length are visited, as a walk stepping face by face visits them. It never
//! asks `empty`; where its volume offers a cursor, the walk keeps it from one lookup to the
//! next.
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
            // The slabs: the distance to the far face of the cell's box on each axis; the exit
            // is the nearest, the lowest axis on a tie.
            let (a, t) = w.exit();
            if t > w.t_out || t.is_infinite() {
                return None;
            }
            w.cell[a] += w.step[a];
            (w.t, w.axis) = (t, Some(a));
            if w.cell[a] < lo[a] || w.cell[a] >= hi[a] {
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
        let e = volume_dda_exit(w, ray);
        if (e.axis < 0 || e.t > w.t_out) { return miss; }
        w.cell[e.axis] += w.step[e.axis];
        w.t = e.t;
        w.axis = e.axis;
        if (w.cell[e.axis] < w.lo[e.axis] || w.cell[e.axis] >= w.hi[e.axis]) { return miss; }
    }
    return miss;
}
"
);

/// Its node, of the choices `C`.
pub type Node<C> = walks::Node<Steps, C>;

pub fn component() -> Component {
    walks::component(
        "Steps through the volume's bounds to the first non-empty cell, meeting each cell's box with the ray anew by the slab method and crossing its exit face, with no distance carried between steps.",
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

    /// Rays from a generator of fixed seed, a third of them on a grid of quarters (so that
    /// faces are met at once), against cells of a volume with bounds `[-1, 5)`: the hits of
    /// the walk, with and without the volume's empty-cube function, against the reference's
    /// stepping, bit by bit; the count of those that differ.
    fn differing() -> (usize, Option<String>) {
        let mut seed = 12345u64;
        let mut random = move || mr_seeded::below(&mut seed, 1000) as f32 / 1000.0;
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
            let want = nearest_cell_in(&cells, &ray, 1000.0, rules, Full::NONE);
            let volume: voxel_volume::Value = Arc::new(voxel_volume::Given { bounds: ([-1; 3], [5; 3]), cells });
            let bits = |h: Option<Hit<Full>>| h.map(|h| (h.t.to_bits(), h.cell, h.part::<Orientation>().map(f32::to_bits)));
            let plain: Option<Hit<Full>> = Walk::<_, _, Off<No>>::over(volume.clone(), Steps).cast(&ray, 1000.0);
            let skipping: Option<Hit<Full>> = Walk::<_, _, mr_core::On<No>>::over(volume, Steps).cast(&ray, 1000.0);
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
