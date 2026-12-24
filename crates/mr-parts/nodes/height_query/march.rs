//! The march through a heightfield's columns, written once for the techniques of this node type
//! to draw on: a ray is stepped column by column through the (x, z) bounds (Amanatides and Woo in
//! the plane) and stops at the first column whose solid span it meets while over it, passing over
//! what the technique knows to be free ([`Ahead`]) to where the stepping would come, across the
//! same faces at the same distances, so that it hits the same whatever is known.
use crate::edges::{
    heightfield::Heightfield,
    ray_query::{Finds, Hit, Members},
    voxel_volume::stepping,
};
use mr_core::Ray;

/// The plane's axes in a ray's coordinates.
const AXES: [usize; 2] = [0, 2];
/// After every axis, in the order of faces crossed at once.
const AFTER: usize = 3;

/// What a march is told of the free space ahead of a ray.
pub trait Ahead {
    /// A distance up to which `ray`, at distance `t` over the column at `cell` (x, z), is known
    /// to meet no column (`t` or less: nothing is known).
    fn free(&self, ray: &Ray, cell: [i32; 2], t: f32) -> f32;
}

/// Nothing is known: every column is asked.
pub struct Unknown;

impl Ahead for Unknown {
    #[inline]
    fn free(&self, _: &Ray, _: [i32; 2], t: f32) -> f32 {
        t
    }
}

/// The march over heightfield `H`, passing over what `A` knows to be free, with the bounds asked
/// once when it is made (once a frame), not per ray.
pub struct March<H, A> {
    heightfield: H,
    ahead: A,
    bounds: ([i32; 2], [i32; 2]),
}

impl<H: Heightfield, A> March<H, A> {
    pub fn over(heightfield: H, ahead: A) -> March<H, A> {
        let bounds = heightfield.bounds();
        March { heightfield, ahead, bounds }
    }
}

impl<H: Heightfield, A: Ahead> Finds for March<H, A> {
    fn find<O: Members>(&self, ray: &Ray, tmax: f32, none: O) -> Option<Hit<O>> {
        let (lo, hi) = self.bounds;
        if (0..2).any(|i| hi[i] <= lo[i]) {
            return None;
        }
        let (o, d) = (ray.origin, ray.dir);
        // Where the ray enters the plane's box within [0, tmax] (a box unbounded in height), and
        // the axis entered (of the plane's, by its index there).
        let low = [lo[0] as f32, f32::NEG_INFINITY, lo[1] as f32];
        let high = [hi[0] as f32, f32::INFINITY, hi[1] as f32];
        let (mut t, t_out, axis) = stepping::enter(ray, low, high, tmax)?;
        let axis = axis.and_then(|a| AXES.iter().position(|&x| x == a));
        let step = AXES.map(|a| if d[a] > 0.0 { 1 } else { -1 });
        // The distance to face `f` of axis `a` (where a cell index changes).
        let face = |a: usize, f: i32| (f as f32 - o[a]) / d[a];
        // The cell on axis `a` once the faces crossed before the crossing of axis `by` at `t`
        // (nearer, or as near and the axis lower) are, found from the point there; `none` by: at
        // the start.
        let reached = |a: usize, t: f32, by: Option<usize>| {
            let first = o[a].floor() as i32;
            let Some(by) = by.filter(|_| d[a] != 0.0) else { return first };
            let up = d[a] > 0.0;
            let step = if up { 1 } else { -1 };
            let crossed = |f: i32| face(a, f) < t || (face(a, f) == t && a < by);
            let mut c = (o[a] + d[a] * t).floor() as i32;
            while (c - first) * step > 0 && !crossed(c + !up as i32) {
                c -= step;
            }
            if (c - first) * step < 0 {
                c = first;
            }
            while crossed(c + up as i32) {
                c += step;
            }
            c
        };
        let mut cell = [0; 2];
        for (i, a) in AXES.into_iter().enumerate() {
            cell[i] = if axis == Some(i) {
                if step[i] > 0 { lo[i] } else { hi[i] - 1 }
            } else {
                reached(a, t, axis.map(|i| AXES[i]))
            };
            if cell[i] < lo[i] || cell[i] >= hi[i] {
                return None;
            }
        }
        // What the ray crossed into a column across the plane's axis `i`: the face's normal and the
        // axis (at the start no face, before all axes).
        let across = |i: usize| {
            let mut normal = [0i8; 3];
            normal[AXES[i]] = -step[i] as i8;
            (normal, Some(AXES[i]))
        };
        let (mut normal, mut by) = axis.map_or(([0; 3], None), across);
        // The distance to each side this column is left through, computed afresh (no drift).
        let next = |cell: [i32; 2], i: usize| {
            let a = AXES[i];
            if d[a] == 0.0 { f32::INFINITY } else { ((cell[i] + (step[i] > 0) as i32) as f32 - o[a]) / d[a] }
        };
        let limit = (0..2).map(|i| (hi[i] - lo[i]) as usize).sum::<usize>() + 1;
        for _ in 0..limit {
            let free = self.ahead.free(ray, cell, t);
            if free > t {
                if free > t_out {
                    return None;
                }
                // On to the column stood over at `free`, entered across the last face crossed at or
                // before it (of those crossed at once the higher axis), as steps would enter it.
                let there = AXES.map(|a| reached(a, free, Some(AFTER)));
                let crossed = |i: usize| (face(AXES[i], there[i] + (step[i] < 0) as i32), i);
                let last = (0..2).filter(|&i| there[i] != cell[i]).map(crossed).max_by(|x, y| x.0.total_cmp(&y.0));
                if let Some((at, i)) = last {
                    if (0..2).any(|i| there[i] < lo[i] || there[i] >= hi[i]) {
                        return None;
                    }
                    (t, cell) = (at, there);
                    (normal, by) = across(i);
                }
            }
            let i = if next(cell, 0) <= next(cell, 1) { 0 } else { 1 };
            if let Some(c) = self.heightfield.column(cell[0], cell[1]) {
                // Where the ray enters and leaves the column's heights, [bottom, top + 1).
                let (b, top) = (c.bottom, c.top + 1);
                let inside = o[1] >= b as f32 && o[1] < top as f32;
                let (near, far) = if d[1] > 0.0 { (b, top) } else { (top, b) };
                let ahead = inside || (d[1] != 0.0 && (o[1] < b as f32) == (d[1] > 0.0));
                let y1 = if d[1] == 0.0 { f32::INFINITY } else { face(1, far) };
                // Whether crossing (t, axis) comes before another.
                let before = |x: (f32, usize), y: (f32, usize)| x.0 < y.0 || (x.0 == y.0 && x.1 < y.1);
                let left = (next(cell, i), AXES[i]);
                // Entered within the heights, or the heights entered within the column.
                let entered = by.is_none() && inside || by.is_some_and(|x| before((t, x), (y1, 1)) && (inside || !before((t, x), (face(1, near), 1))));
                if ahead && entered {
                    let y = reached(1, t, by).clamp(c.bottom, c.top);
                    return Some(Hit::of(none, t, [cell[0], y, cell[1]], c.material).orientation(|| normal.map(f32::from)));
                }
                let y0 = (face(1, near), 1);
                if ahead && !inside && y0.0 <= t_out && before(y0, left) && by.is_none_or(|x| before((t, x), y0)) {
                    let y = if d[1] > 0.0 { c.bottom } else { c.top };
                    return Some(Hit::of(none, y0.0, [cell[0], y, cell[1]], c.material).orientation(|| [0.0, -d[1].signum(), 0.0]));
                }
            }
            t = next(cell, i);
            cell[i] += step[i];
            if t > t_out || cell[i] < lo[i] || cell[i] >= hi[i] {
                return None;
            }
            (normal, by) = across(i);
        }
        None
    }
}
