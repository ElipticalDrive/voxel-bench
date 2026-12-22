//! A two-level grid of cells over items given by their boxes (Kalojanov, Billeter and Slusallek,
//! "Two-Level Grids for Ray Tracing on GPUs", 2011): the items' bounds (widened by a margin far
//! above rounding: 2^-16 of their size, and 2^-16) cut into a top grid of about 8 items per cell
//! (at most 64 along an axis); each top cell with items holds a grid of its own, at most 8 along
//! an axis, fitted to its number of items (about `density` sub-cells per item, flat cells given
//! a floor of an eighth of the widest side); each item listed in every sub-cell its box, widened
//! by 2^-12 of a sub-cell, overlaps. A ray walks the top cells it passes in order (a 3D DDA) and
//! in each the sub-cells, each sub-cell's items given with the distance the ray leaves it at.

use crate::tree_mesh::{Walk, never_empty};

/// The most top cells along an axis.
const MOST: u32 = 64;
/// The most sub-cells along an axis.
const SUB: u32 = 8;
/// About how many items a top cell holds.
const TOP_DENSITY: f32 = 0.125;

#[derive(Clone, Debug, Default)]
pub struct Grid {
    /// The least corner and the top cells' size.
    pub lo: [f32; 3],
    pub size: [f32; 3],
    /// Top cells along x, y, z (0: no items).
    pub res: [u32; 3],
    /// Per top cell (x innermost): its sub-cells along x, y, z as `rx | ry << 8 | rz << 16` (0:
    /// none), and the index of its first sub-cell.
    pub top: Vec<[u32; 2]>,
    /// Per sub-cell (x innermost within its top cell), where its items start in `items`; one
    /// more at the end.
    pub starts: Vec<u32>,
    pub items: Vec<u32>,
}

/// The sub-cells along each axis of a top cell of extent `e` holding `n` items.
fn sub_res(n: usize, e: [f32; 3], density: f32) -> [u32; 3] {
    if n == 0 {
        return [0; 3];
    }
    let widest = e.iter().fold(0.0f32, |w, &x| w.max(x));
    let flat = e.map(|x| x.max(widest / SUB as f32));
    let side = (flat[0] * flat[1] * flat[2] / (n as f32 * density)).cbrt();
    e.map(|x| ((x / side).ceil() as u32).clamp(1, SUB))
}

/// The cells of `res` a box overlaps along axis `a`, the grid at `lo` with cells of `size`.
fn span(b: &[[f32; 3]; 2], a: usize, lo: [f32; 3], size: [f32; 3], res: [u32; 3], widen: f32) -> std::ops::RangeInclusive<u32> {
    let w = size[a] * widen;
    let at = |x: f32| (((x - lo[a]) / size[a]).floor().max(0.0) as u32).min(res[a] - 1);
    at(b[0][a] - w)..=at(b[1][a] + w)
}

/// The grid over `boxes` (each `[lo, hi]`), about `density` sub-cells per item.
pub fn build(boxes: &[[[f32; 3]; 2]], density: f32) -> Grid {
    if boxes.is_empty() {
        return Grid { starts: vec![0], ..Grid::default() };
    }
    let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for b in boxes {
        for a in 0..3 {
            lo[a] = lo[a].min(b[0][a]);
            hi[a] = hi[a].max(b[1][a]);
        }
    }
    let m = |x: f32| x.abs() * (1.0 / 65536.0) + 1.0 / 65536.0;
    let (lo, hi) = (lo.map(|x| x - m(x)), hi.map(|x| x + m(x)));
    let extent: [f32; 3] = [0, 1, 2].map(|a| hi[a] - lo[a]);
    let widest = extent.iter().fold(0.0f32, |w, &e| w.max(e));
    let flat = extent.map(|e| e.max(widest / MOST as f32));
    let side = (flat[0] * flat[1] * flat[2] / (boxes.len() as f32 * TOP_DENSITY)).cbrt();
    let res = extent.map(|e| ((e / side).ceil() as u32).clamp(1, MOST));
    let size: [f32; 3] = [0, 1, 2].map(|a| extent[a] / res[a] as f32);
    let index = |c: [u32; 3]| ((c[2] * res[1] + c[1]) * res[0] + c[0]) as usize;
    let mut lists: Vec<Vec<u32>> = vec![vec![]; (res[0] * res[1] * res[2]) as usize];
    for (i, b) in boxes.iter().enumerate() {
        for z in span(b, 2, lo, size, res, 1.0 / 4096.0) {
            for y in span(b, 1, lo, size, res, 1.0 / 4096.0) {
                for x in span(b, 0, lo, size, res, 1.0 / 4096.0) {
                    lists[index([x, y, z])].push(i as u32);
                }
            }
        }
    }
    let mut top = vec![];
    let mut starts = vec![0];
    let mut items = vec![];
    let mut cells = 0u32;
    for (k, list) in lists.iter().enumerate() {
        let c = [k as u32 % res[0], (k as u32 / res[0]) % res[1], k as u32 / (res[0] * res[1])];
        let sres = sub_res(list.len(), size, density);
        top.push([sres[0] | sres[1] << 8 | sres[2] << 16, cells]);
        if list.is_empty() {
            continue;
        }
        let slo: [f32; 3] = [0, 1, 2].map(|a| lo[a] + c[a] as f32 * size[a]);
        let ssize: [f32; 3] = [0, 1, 2].map(|a| size[a] / sres[a] as f32);
        let mut sub: Vec<Vec<u32>> = vec![vec![]; (sres[0] * sres[1] * sres[2]) as usize];
        for &i in list {
            let b = &boxes[i as usize];
            for z in span(b, 2, slo, ssize, sres, 1.0 / 4096.0) {
                for y in span(b, 1, slo, ssize, sres, 1.0 / 4096.0) {
                    for x in span(b, 0, slo, ssize, sres, 1.0 / 4096.0) {
                        sub[((z * sres[1] + y) * sres[0] + x) as usize].push(i);
                    }
                }
            }
        }
        for l in sub {
            items.extend(l);
            starts.push(items.len() as u32);
            cells += 1;
        }
    }
    Grid { lo, size, res, top, starts, items }
}

/// The cells of the grid at `lo` (cells of `size`, `res` along each axis) the ray from `o` along
/// `d` passes on `[near, far]`, in order: `visit(cell, enter, leave)` returns whether to stop.
#[inline]
fn dda(
    (lo, size, res): ([f32; 3], [f32; 3], [u32; 3]),
    o: [f32; 3],
    d: [f32; 3],
    (near, far): (f32, f32),
    mut visit: impl FnMut([u32; 3], f32, f32) -> bool,
) {
    let mut cell: [i32; 3] = [0, 1, 2].map(|a| {
        let p = o[a] + d[a] * near;
        (((p - lo[a]) / size[a]).floor() as i32).clamp(0, res[a] as i32 - 1)
    });
    let mut enter = near;
    loop {
        // Where the ray leaves the cell along each axis.
        let next: [f32; 3] = [0, 1, 2].map(|a| {
            if d[a] == 0.0 {
                return f32::INFINITY;
            }
            let edge = lo[a] + (cell[a] + (d[a] > 0.0) as i32) as f32 * size[a];
            (edge - o[a]) / d[a]
        });
        let a = (0..3).min_by(|&x, &y| next[x].total_cmp(&next[y])).unwrap_or(0);
        let leave = next[a].min(far);
        if visit(cell.map(|c| c as u32), enter, leave) || leave >= far {
            return;
        }
        enter = leave;
        cell[a] += if d[a] > 0.0 { 1 } else { -1 };
        if cell[a] < 0 || cell[a] >= res[a] as i32 {
            return;
        }
    }
}

impl Grid {
    /// The stored form of the grid's shape: `lo`, `size` (as `f32` bits), `res`.
    pub(crate) fn shape_words(&self) -> Vec<u32> {
        self.lo.iter().chain(&self.size).map(|x| x.to_bits()).chain(self.res).collect()
    }

    /// The stored form of the top cells: two words each.
    pub(crate) fn top_words(&self) -> Vec<u32> {
        self.top.iter().flatten().copied().collect()
    }

    /// Calls `visit(item, leave)` with the items of every sub-cell the ray from `o` along `d`
    /// passes within `[0, tmax]`, in order, `leave` where it leaves the sub-cell (taken a little
    /// longer, past its rounding); stops after a sub-cell once `visit` returned (the nearest hit
    /// so far) no further than the sub-cell's end.
    #[inline]
    pub fn walk(&self, o: [f32; 3], d: [f32; 3], tmax: f32, mut visit: impl FnMut(u32, f32) -> f32) {
        if self.res[0] == 0 {
            return;
        }
        let hi: [f32; 3] = [0, 1, 2].map(|a| self.lo[a] + self.size[a] * self.res[a] as f32);
        let (mut near, mut far) = (0.0f32, tmax);
        for a in 0..3 {
            if d[a] == 0.0 {
                if o[a] < self.lo[a] || o[a] > hi[a] {
                    return;
                }
                continue;
            }
            let (t1, t2) = ((self.lo[a] - o[a]) / d[a], (hi[a] - o[a]) / d[a]);
            near = near.max(t1.min(t2));
            far = far.min(t1.max(t2));
        }
        if near > far {
            return;
        }
        let mut best = f32::INFINITY;
        dda((self.lo, self.size, self.res), o, d, (near, far), |c, enter, leave| {
            let k = ((c[2] * self.res[1] + c[1]) * self.res[0] + c[0]) as usize;
            let [packed, first] = self.top[k];
            if packed != 0 {
                let sres = [packed & 255, packed >> 8 & 255, packed >> 16];
                let slo: [f32; 3] = [0, 1, 2].map(|a| self.lo[a] + c[a] as f32 * self.size[a]);
                let ssize: [f32; 3] = [0, 1, 2].map(|a| self.size[a] / sres[a] as f32);
                dda((slo, ssize, sres), o, d, (enter, leave), |s, _, sleave| {
                    let j = (first + (s[2] * sres[1] + s[1]) * sres[0] + s[0]) as usize;
                    let limit = sleave * (1.0 + 1.0 / 65536.0) + f32::MIN_POSITIVE;
                    for &i in &self.items[self.starts[j] as usize..self.starts[j + 1] as usize] {
                        best = best.min(visit(i, limit));
                    }
                    best <= sleave
                });
            }
            best <= leave
        });
    }
}

impl Walk for Grid {
    fn walk(&self, o: [f32; 3], d: [f32; 3], tmax: f32, visit: impl FnMut(u32, f32) -> f32) {
        Grid::walk(self, o, d, tmax, visit);
    }
    fn words(&self) -> Vec<Vec<u32>> {
        let top = never_empty(&self.top_words());
        vec![self.shape_words(), top, self.starts.clone(), never_empty(&self.items)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sub_cells(packed: &u32) -> u32 {
        (packed & 255) * (packed >> 8 & 255) * (packed >> 16)
    }

    /// The sub-grid fitted to a cell's items (hand cases at density 2).
    #[test]
    fn sub_grids_are_fitted_to_their_items() {
        assert_eq!(sub_res(1, [1.0; 3], 2.0), [2, 2, 2]);
        assert_eq!(sub_res(8, [1.0; 3], 2.0), [3, 3, 3]);
        assert_eq!(sub_res(40, [2.0, 2.0, 0.25], 2.0), [8, 8, 2]);
        assert_eq!(sub_res(0, [1.0; 3], 2.0), [0, 0, 0]);
    }

    /// Each item is listed in every cell its box overlaps, and the cells stay within bounds.
    #[test]
    fn items_are_listed_where_their_boxes_are() {
        let mut s = 5u64;
        for n in [1usize, 3, 40, 500] {
            let boxes: Vec<[[f32; 3]; 2]> = (0..n)
                .map(|_| mr_seeded::made_box(&mut s))
                .collect();
            let g = build(&boxes, 2.0);
            assert!(g.res.iter().all(|&r| (1..=MOST).contains(&r)));
            assert_eq!(g.top.len() as u32, g.res[0] * g.res[1] * g.res[2]);
            assert_eq!(g.starts.len() as u32, g.top.last().map_or(0, |t| t[1]) + 1 + sub_cells(&g.top.last().unwrap()[0]));
            for (i, b) in boxes.iter().enumerate() {
                let c: [u32; 3] = [0, 1, 2].map(|a| (((b[0][a] - g.lo[a]) / g.size[a]) as u32).min(g.res[a] - 1));
                let [packed, first] = g.top[((c[2] * g.res[1] + c[1]) * g.res[0] + c[0]) as usize];
                let sres = [packed & 255, packed >> 8 & 255, packed >> 16];
                assert!(sres.iter().all(|&r| (1..=SUB).contains(&r)));
                let s: [u32; 3] = [0, 1, 2].map(|a| {
                    let slo = g.lo[a] + c[a] as f32 * g.size[a];
                    (((b[0][a] - slo) / (g.size[a] / sres[a] as f32)).max(0.0) as u32).min(sres[a] - 1)
                });
                let k = (first + (s[2] * sres[1] + s[1]) * sres[0] + s[0]) as usize;
                assert!(g.items[g.starts[k] as usize..g.starts[k + 1] as usize].contains(&(i as u32)));
            }
        }
    }
}
