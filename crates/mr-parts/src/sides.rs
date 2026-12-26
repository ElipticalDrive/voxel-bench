//! A ray that without rounding ([`Through`]) meets an edge of cells exactly: the corner case
//! [`EDGE`] of every node type whose nodes cast the rays of a view, and what is seen on each side of
//! the edge, for the references of them all. A side is the ray turned towards it by
//! less than any number ([`Turned`]), so on it no edge is met, no plane reached together with
//! another, and every question has one answer, found by the signs of exact products: no width, no
//! tolerance. A ray beside an edge, however little, has sides that all see the same.
use std::cmp::Ordering;

use crate::through::{Through, cross};
use mr_core::{Case, Mode, Ray};

/// A ray of a view that without rounding ([`Through`]) meets an edge of cells exactly:
/// the side it falls on as it is cast (rounded), or any: that and what is seen passing the edge
/// on each side of it, the cell there, or past an outer edge what lies behind. Who casts the ray
/// rounds it, so this is a case of whoever casts it, not of what the ray is asked of. A ray
/// beside an edge, however little, is no such ray.
pub const EDGE: Case = Case {
    name: "edge",
    doc: "of a view's ray meeting an edge of cells exactly: 0 the side it falls on as cast, 1 any side (the one of `rank`)",
    answers: &[Mode { value: 0.0, name: "cast" }],
    any: Some(Mode { value: 1.0, name: "any" }),
    ..Case::NONE
};

/// A side of the edges a ray meets: for each two axes (x and y, y and z, z and x) the sign of
/// `d_a e_b - d_b e_a`, of the ray's direction `d` turned by a little `e`.
type Side = [i8; 3];

/// A plane of the cell grid: its axis and where along it.
pub(crate) type Plane = (usize, i32);

/// Where a ray comes into a box of cells from outside: the cell it comes into, the normal of the face
/// of that cell it comes through, and the face's plane.
#[derive(Clone, Copy)]
pub(crate) struct Entry {
    pub cell: [i32; 3],
    pub normal: [i8; 3],
    pub plane: Plane,
}

/// The ray `through`, turned to a side by less than any number.
pub(crate) struct Turned<'a> {
    through: &'a Through,
    side: Side,
}

impl<'a> Turned<'a> {
    /// `through` on every side it can fall on: all signs but those no `e` gives, the three
    /// products, each times the direction along the third axis, adding up to 0.
    pub fn each(through: &'a Through) -> impl Iterator<Item = Turned<'a>> {
        let third = [2, 0, 1].map(|a| through.sign(a));
        let all = (0..8).map(|k| [0, 1, 2].map(|i| if k >> i & 1 == 0 { 1 } else { -1 }));
        let given = move |s: &Side| {
            let along = |sign| (0..3).any(|i| s[i] * third[i] == sign);
            third.iter().filter(|&&d| d != 0).count() < 2 || along(1) && along(-1)
        };
        all.filter(given).map(|side| Turned { through, side })
    }

    /// The sign of `d_a e_b - d_b e_a`.
    fn turn(&self, a: usize, b: usize) -> i8 {
        if b == (a + 1) % 3 { self.side[a] } else { -self.side[b] }
    }

    /// Where it is at the plane `at`, which it reaches ahead: along axis `b` beyond `q` (1) or
    /// before it (-1).
    fn place(&self, at: Plane, (b, q): Plane) -> i8 {
        match self.through.past(at, (b, q)) {
            0 => self.turn(at.0, b) * self.through.sign(at.0),
            s => s,
        }
    }

    /// Which of two planes it moves towards it reaches first; equal: they are one.
    pub(crate) fn first(&self, p: Plane, q: Plane) -> Ordering {
        if p.0 == q.0 {
            return (p.1 * i32::from(self.through.sign(p.0))).cmp(&(q.1 * i32::from(self.through.sign(p.0))));
        }
        // At `p` still before `q` as it goes along `q`'s axis: `p` first.
        (self.place(p, q) * self.through.sign(q.0)).cmp(&0)
    }

    /// Where it comes into the box of least cell `base` and `extent` cells from outside; none where
    /// it passes the box by.
    pub fn enters(&self, base: [i32; 3], extent: [u32; 3]) -> Option<Entry> {
        (0..3).find_map(|a| self.crosses(base, extent, a))
    }

    /// The same if it comes in across axis `a`.
    pub fn crosses(&self, base: [i32; 3], extent: [u32; 3], a: usize) -> Option<Entry> {
        let held = |b: usize| (base[b], base[b] + extent[b] as i32);
        let (mut cell, mut normal) = (base, [0; 3]);
        let plane = (a, match self.through.sign(a) {
            0 => return None,
            1 => held(a).0,
            _ => held(a).1,
        });
        normal[a] = -self.through.sign(a);
        cell[a] = if normal[a] < 0 { plane.1 } else { plane.1 - 1 };
        for b in (0..3).filter(|&b| b != a) {
            let ((lo, hi), near) = (held(b), self.through.about(plane, b).floor());
            // Far beside it: known at once.
            if near < f64::from(lo) - 1.0 || near > f64::from(hi) {
                return None;
            }
            let near = near as i32;
            cell[b] = (near - 1..=near + 1).find(|&k| self.place(plane, (b, k)) > 0 && self.place(plane, (b, k + 1)) < 0)?;
            if !(lo..hi).contains(&cell[b]) {
                return None;
            }
        }
        Some(Entry { cell, normal, plane })
    }

    /// The nearest ahead of the things `met` on it, each by the plane it is met in, within `tmax` along `ray` (itself as cast), each
    /// with its distance: all those in one plane, in their order; none where none is met.
    pub fn nearest<T>(&self, met: impl Iterator<Item = (T, Plane)>, ray: &Ray, tmax: f32) -> Vec<(f32, T)> {
        let mut near: Option<Plane> = None;
        let mut all = vec![];
        for (thing, plane) in met {
            let t = reached(ray, plane);
            if !(0.0..=tmax).contains(&t) {
                continue;
            }
            match near.map_or(Ordering::Less, |n| self.first(plane, n)) {
                Ordering::Greater => continue,
                Ordering::Less => all.clear(),
                Ordering::Equal => {}
            }
            near = Some(plane);
            all.push((t, thing));
        }
        all
    }

    /// The place `p` where the ray came to the plane `at` (moved along that plane's axis or not),
    /// on this side of the edges it meets there: along each other axis no further than the plane
    /// it is on.
    pub fn beside(&self, at: Plane, p: [f32; 3]) -> [f32; 3] {
        let mut out = p;
        for b in (0..3).filter(|&b| b != at.0) {
            let q = p[b].round();
            if self.through.past(at, (b, q as i32)) == 0 {
                out[b] = if self.place(at, (b, q as i32)) > 0 { p[b].max(q) } else { p[b].min(q.next_down()) };
            }
        }
        out
    }

    /// `ray`, starting on it `gone` from the eye, turned to this side by about `by` of its
    /// length: only to find what lies there, each thing found then held against the exact ray.
    pub fn about(&self, ray: &Ray, gone: f64, by: f64) -> Ray {
        let d = ray.dir.map(f64::from);
        let third = [2, 0, 1];
        // Products `d_a e_b - d_b e_a` of these signs, adding up to 0 as those of an `e` do.
        let sum = |sign: f64| (0..3).map(|i| (d[third[i]] * f64::from(self.side[i]) * sign).max(0.0)).sum::<f64>();
        let sums = [sum(1.0), sum(-1.0)];
        let mut w = [0.0; 3];
        for i in 0..3 {
            let along = d[third[i]] * f64::from(self.side[i]);
            let size = if along > 0.0 { 1.0 / sums[0] } else if along < 0.0 { 1.0 / sums[1] } else { 1.0 };
            w[third[i]] = f64::from(self.side[i]) * size;
        }
        let most = w.iter().fold(0.0f64, |m, x| m.max(x.abs()));
        let e = cross(w, d).map(|x| x / most * by);
        let moved = |k: usize, x: f32, times: f64| (f64::from(x) + e[k] * times) as f32;
        Ray { origin: [0, 1, 2].map(|k| moved(k, ray.origin[k], gone)), dir: [0, 1, 2].map(|k| moved(k, ray.dir[k], 1.0)) }
    }
}

/// How far along `ray` the plane `at` is reached.
pub(crate) fn reached(ray: &Ray, (a, p): Plane) -> f32 {
    (p as f32 - ray.origin[a]) / ray.dir[a]
}

/// The answers a ray allows with [`EDGE`] left free: `cast`, those of it as it is cast, then those
/// of each of its `sides`, `new` adding one to the distinct ones. Where all sides see the same, it
/// met no edge, and `cast` stands alone.
pub(crate) fn allowed<T: Clone>(cast: Vec<T>, sides: impl Iterator<Item = Vec<T>>, new: impl Fn(&mut Vec<T>, T)) -> Vec<T> {
    let add = |out: &mut Vec<T>, some: &[T]| some.iter().for_each(|a| new(out, a.clone()));
    let (mut out, mut seen, mut least) = (vec![], vec![], usize::MAX);
    add(&mut out, &cast);
    for side in sides {
        let mut own = vec![];
        add(&mut own, &side);
        add(&mut seen, &own);
        least = least.min(own.len());
    }
    // A side that does not see all that any sees: the sides differ.
    if least < seen.len() {
        add(&mut out, &seen);
    }
    out
}

/// [`allowed`] of answers compared by `==`.
pub(crate) fn distinct<T: PartialEq>(out: &mut Vec<T>, a: T) {
    if !out.contains(&a) {
        out.push(a);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ray through the edge x = y = 1 of the grid along (1, 1, 0): on each side it comes into
    /// the cell beyond by another face, into the cells beside it on one side each, and its sides
    /// tell the planes met at once apart; a step of rounding beside the edge all sides see one.
    #[test]
    fn a_ray_meeting_an_edge_comes_into_each_cell_of_it_on_its_side_alone() {
        let seen = |ray: &Ray, cell| {
            let through = Through::of(ray);
            let mut faces = vec![];
            Turned::each(&through).for_each(|t| distinct(&mut faces, t.enters(cell, [1; 3]).map(|e| e.normal)));
            faces.sort();
            faces
        };
        let on = Ray { origin: [0.5; 3], dir: [1.0, 1.0, 0.0] };
        assert_eq!(seen(&on, [1, 1, 0]), [Some([-1, 0, 0]), Some([0, -1, 0])]);
        assert_eq!(seen(&on, [1, 0, 0]), [None, Some([-1, 0, 0])]);
        assert_eq!(seen(&on, [0, 1, 0]), [None, Some([0, -1, 0])]);
        let beside = Ray { dir: [1.0, 1.0f32.next_down(), 0.0], ..on };
        assert_eq!(seen(&beside, [1, 1, 0]), [Some([0, -1, 0])]);
        assert_eq!(seen(&beside, [1, 0, 0]), [Some([-1, 0, 0])]);
        assert_eq!(seen(&beside, [0, 1, 0]), [None]);
        // Two cells touching along the edge, entered on one side each.
        let through = Through::of(&on);
        for t in Turned::each(&through) {
            let near = t.nearest([[1, 0, 0], [1, 1, 0], [0, 1, 0]].iter().filter_map(|&c| t.enters(c, [1; 3])).map(|e| (e.cell, e.plane)), &on, 9.0);
            assert_eq!(near.len(), 1);
            assert_ne!(near[0].1, [1, 1, 0], "reached behind the one beside it");
        }
    }

    /// Turned by a number, a ray lies on the side it was turned to: beyond the edge as it is said.
    #[test]
    fn a_ray_turned_by_a_number_lies_on_its_side() {
        for dir in [[1.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, -2.0, 0.5], [-0.25, 0.0, 1.0]] {
            let ray = Ray { origin: [0.0; 3], dir };
            let through = Through::of(&ray);
            for t in Turned::each(&through) {
                let d = t.about(&ray, 0.0, 1.0 / 1024.0).dir.map(f64::from);
                for i in 0..3 {
                    let (a, b) = (i, (i + 1) % 3);
                    let (da, db) = (f64::from(dir[a]), f64::from(dir[b]));
                    if da != 0.0 || db != 0.0 {
                        let w = da * (d[b] - db) - db * (d[a] - da);
                        assert_eq!(w.signum(), f64::from(t.side[i]), "{dir:?} {:?} {i}", t.side);
                    }
                }
            }
        }
    }
}
