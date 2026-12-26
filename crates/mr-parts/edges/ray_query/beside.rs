//! A query asked along a pixel's ray that meets an edge of cells exactly, as the ray falls on one
//! side of it ([`Beside`]): the corner case [`sides::EDGE`] of whoever casts the camera's rays into
//! a query, for their references, once ([`on_each_side`]): whatever a reader makes of the query's
//! answers along the ray, one or many, it makes anew of those of each side.
//!
//! A query is asked, not read: the cells near the edge are found by asking along the ray turned by
//! a small number to the side; which of them the ray comes into on that side, and where, is then
//! decided exactly ([`Turned`]). What was found and does not hold so (or is no cell) allows
//! nothing: the side is dropped.
use std::cell::Cell;

use super::{Exit, Finds, Hit, Members, exit_of};
use crate::{box_tree::box_enter, sides::{self, Entry, Turned, reached}, through::Through};
use mr_core::{Ray, math::rounding_steps};

/// How far the ray is turned to find what lies beside an edge, in its own length: past what f32
/// rounds, and little enough to stay beside the edge.
const TURNS: [f64; 2] = [1.0 / 262144.0, 1.0 / 16384.0];

/// The query `query` along a pixel's ray as it is cast, or as it falls on a side of the edges it
/// meets.
pub struct Beside<'a, Q: ?Sized> {
    query: &'a Q,
    side: Option<(&'a Through, &'a Turned<'a>)>,
    /// Whether something was met of which the side cannot be told.
    lost: Cell<bool>,
}

/// Whether what `h` met along `ray` is its cell (and not a thing within it): met where the ray
/// comes into it, or started within.
fn is_cell<S>(h: &Hit<S>, ray: &Ray) -> bool {
    let lo = h.cell.map(|c| c as f32);
    h.t == 0.0 || box_enter(lo, lo.map(|c| c + 1.0), ray.origin, ray.dir, f32::MAX).is_some_and(|t| rounding_steps(t, h.t) <= 8)
}

impl<Q: Finds + ?Sized> Finds for Beside<'_, Q> {
    /// `ray`: the pixel's, or the same from a place farther along it.
    fn find<S: Members>(&self, ray: &Ray, tmax: f32, none: S) -> Option<Hit<S>> {
        let own = self.query.find(ray, tmax, none);
        let Some((through, turned)) = self.side else { return own };
        let gone = through.gone(ray.origin, ray.dir);
        // A little farther than asked: what lies at its end may be reached a step later beside it.
        let found = TURNS.map(|by| {
            let about = turned.about(ray, gone, by);
            self.query.find(&about, tmax * (1.0 + by as f32), none).map(|h| (h, is_cell(&h, &about)))
        });
        if found.iter().flatten().any(|(_, cell)| !cell) || own.is_some_and(|h| !is_cell(&h, ray)) {
            self.lost.set(true);
            return own;
        }
        let mut near: Option<(Hit<S>, Entry)> = None;
        for h in found.iter().flatten().map(|(h, _)| h).chain(&own) {
            if let Some(e) = turned.enters(h.cell, [1; 3])
                && near.is_none_or(|(_, n)| turned.first(e.plane, n.plane).is_lt())
            {
                near = Some((*h, e));
            }
        }
        let Some((h, Entry { normal, plane, .. })) = near else {
            // Beside it nothing is met, or nothing that holds.
            self.lost.set(self.lost.get() || found.iter().all(Option::is_some));
            return None;
        };
        let t = reached(ray, plane);
        // Started within it: met at once, by no face.
        let normal = if t < 0.0 { [0.0; 3] } else { normal.map(f32::from) };
        let met = Hit { t: t.max(0.0), ..h }.orientation(|| normal);
        // Only what the query itself gives.
        let met = if h.part::<Exit>() == 0.0 { met } else { met.with::<Exit>(|| exit_of(ray, h.cell)) };
        (t <= tmax).then_some(met)
    }
}

/// What `see` makes of `query`'s answers along a pixel's ray, up to `reach`: the answer of the
/// ray as cast, then with `free` (the ray without rounding, where [`sides::EDGE`] is left free and
/// the camera says it) those of each side of an edge it meets exactly; the one of `rank` among
/// the distinct ones.
pub(crate) fn on_each_side<Q: Finds + ?Sized, T: Copy + PartialEq>(
    query: &Q, reach: f32, free: Option<Through>, rank: usize, see: impl Fn(&Beside<Q>) -> T,
) -> T {
    let ask = |side| {
        let q = Beside { query, side, lost: Cell::new(false) };
        (see(&q), q.lost.get())
    };
    let cast = ask(None).0;
    let Some(through) = free.filter(|t| t.meets_an_edge(reach)) else { return cast };
    let turned: Vec<Turned> = Turned::each(&through).collect();
    let sides = turned.iter().map(|t| ask(Some((&through, t)))).filter(|(_, lost)| !lost).map(|(a, _)| vec![a]);
    let answers = sides::allowed(vec![cast], sides, sides::distinct);
    super::ranked(&answers, rank).unwrap_or(cast)
}

/// Known answers of the case [`sides::EDGE`] of a caster of rays into a query, by hand.
pub(crate) mod worked {
    use super::super::{self as ray_query, Full, RayQuery, axis_hit, nearest_cell, placed_along};
    use super::*;

    /// Some cells, each met as a walk of the references by default meets it.
    struct Cells(Vec<ray_query::Cell>);

    impl RayQuery<Full> for Cells {
        fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<Full>> {
            use mr_core::Set;
            nearest_cell(&self.0, ray, tmax, Full::NONE)
        }
    }

    /// A ray along +z from z = -1, y = 0.5, cast into a query, and the hit, by the setting of the
    /// knobs `edge` and `rank` it is given at.
    pub struct Asked {
        pub name: &'static str,
        pub at: Vec<(&'static str, &'static str)>,
        pub ray: Ray,
        pub query: ray_query::Value,
        pub hit: Hit<Full>,
    }

    /// The rays at x = 1, an edge of cells, and beside it.
    pub fn edges() -> Vec<Asked> {
        // As cast the ray at x = 1 runs in the cells x 1..2, each cell holding its lower sides.
        // Those met first there and at x 0..1, by hand: the plane z = c is met at t = c + 1.
        let of = |name, x: f32, cells: &[[i32; 3]], kept: [Option<usize>; 3]| {
            let asked = move |((mode, rank), kept): ((&'static str, &'static str), Option<usize>)| {
                let ray = Ray { origin: [x, 0.5, -1.0], dir: [0.0, 0.0, 1.0] };
                let query = std::sync::Arc::new(ray_query::Kept(Cells(cells.iter().copied().zip(1..).collect())));
                let hit = kept.map_or(Hit::MISS, |k| axis_hit((cells[k][2] + 1) as f32, cells[k], [0, 0, -1], k as u16 + 1));
                Asked { name, at: vec![("edge", mode), ("rank", rank)], ray, query, hit: placed_along(vec![hit], &[ray])[0] }
            };
            [("cast", "0"), ("any", "0"), ("any", "1")].into_iter().zip(kept).map(asked).collect::<Vec<_>>()
        };
        let step = [[0, 0, 2], [1, 0, 5]];
        [
            of("an edge before a farther cell", 1.0, &step, [Some(1), Some(1), Some(0)]),
            of("an edge before nothing", 1.0, &step[..1], [None, None, Some(0)]),
            // No side sees the wall behind.
            of("an edge two faces of a plane share", 1.0, &[[0, 0, 2], [1, 0, 2], [0, 0, 5], [1, 0, 5]], [Some(1), Some(1), Some(0)]),
            // The least step of f32 beside it, within the near cell.
            of("a rounding step beside an edge", 1.0f32.next_down(), &step, [Some(0); 3]),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}
