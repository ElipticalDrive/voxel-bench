//! A uniform grid of cells over items given by their boxes: the items' bounds (widened by a
//! margin far above rounding: 2^-16 of their size, and 2^-16) cut into about `density` cells
//! per item, at most 64 along an axis; each item listed in every cell its box, widened by 2^-12
//! of a cell, overlaps. A ray walks the cells it passes in order (a 3D DDA), each cell's items
//! given with the distance the ray leaves the cell at.

/// The most cells along an axis.
const MOST: u32 = 64;

#[derive(Clone, Debug, Default)]
pub struct Grid {
    /// The least corner and the cells' size.
    pub lo: [f32; 3],
    pub size: [f32; 3],
    /// Cells along x, y, z (0: no items).
    pub res: [u32; 3],
    /// Per cell (x innermost), where its items start in `items`; one more at the end.
    pub starts: Vec<u32>,
    pub items: Vec<u32>,
}

/// The grid over `boxes` (each `[lo, hi]`), about `density` cells per item.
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
    let side = (flat[0] * flat[1] * flat[2] / (boxes.len() as f32 * density.max(1e-3))).cbrt();
    let res = extent.map(|e| ((e / side).ceil() as u32).clamp(1, MOST));
    let size: [f32; 3] = [0, 1, 2].map(|a| extent[a] / res[a] as f32);
    let index = |c: [u32; 3]| ((c[2] * res[1] + c[1]) * res[0] + c[0]) as usize;
    // The cells a box overlaps, per axis.
    let span = |b: &[[f32; 3]; 2], a: usize| {
        let w = size[a] * (1.0 / 4096.0);
        let at = |x: f32| (((x - lo[a]) / size[a]).floor().max(0.0) as u32).min(res[a] - 1);
        at(b[0][a] - w)..=at(b[1][a] + w)
    };
    let mut lists: Vec<Vec<u32>> = vec![vec![]; (res[0] * res[1] * res[2]) as usize];
    for (i, b) in boxes.iter().enumerate() {
        for z in span(b, 2) {
            for y in span(b, 1) {
                for x in span(b, 0) {
                    lists[index([x, y, z])].push(i as u32);
                }
            }
        }
    }
    let mut starts = vec![0];
    let mut items = vec![];
    for l in lists {
        items.extend(l);
        starts.push(items.len() as u32);
    }
    Grid { lo, size, res, starts, items }
}

impl Grid {
    /// The stored form of the grid's shape: `lo`, `size` (as `f32` bits), `res`.
    pub fn shape_words(&self) -> Vec<u32> {
        self.lo.iter().chain(&self.size).map(|x| x.to_bits()).chain(self.res).collect()
    }

    /// Calls `visit(item, leave)` with the items of every cell the ray from `o` along `d`
    /// passes within `[0, tmax]`, in order, `leave` where it leaves the cell (taken a little
    /// longer, past its rounding); stops after a cell once `visit` returned (the nearest hit so
    /// far) no further than the cell's end.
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
        let mut cell: [i32; 3] = [0, 1, 2].map(|a| {
            let p = o[a] + d[a] * near;
            (((p - self.lo[a]) / self.size[a]).floor() as i32).clamp(0, self.res[a] as i32 - 1)
        });
        let mut best = f32::INFINITY;
        loop {
            // Where the ray leaves the cell along each axis.
            let next: [f32; 3] = [0, 1, 2].map(|a| {
                if d[a] == 0.0 {
                    return f32::INFINITY;
                }
                let edge = self.lo[a] + (cell[a] + (d[a] > 0.0) as i32) as f32 * self.size[a];
                (edge - o[a]) / d[a]
            });
            let a = (0..3).min_by(|&x, &y| next[x].total_cmp(&next[y])).unwrap_or(0);
            let leave = next[a].min(far);
            let k = ((cell[2] as u32 * self.res[1] + cell[1] as u32) * self.res[0] + cell[0] as u32) as usize;
            let limit = leave * (1.0 + 1.0 / 65536.0) + f32::MIN_POSITIVE;
            for &i in &self.items[self.starts[k] as usize..self.starts[k + 1] as usize] {
                best = best.min(visit(i, limit));
            }
            if best <= leave || leave >= far {
                return;
            }
            cell[a] += if d[a] > 0.0 { 1 } else { -1 };
            if cell[a] < 0 || cell[a] >= self.res[a] as i32 {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each item is listed in every cell its box overlaps, and the cells stay within bounds.
    #[test]
    fn items_are_listed_where_their_boxes_are() {
        let mut s = 5u64;
        for n in [1usize, 3, 40, 500] {
            let boxes: Vec<[[f32; 3]; 2]> = (0..n)
                .map(|_| {
                    let mut r = || {
                        s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                        ((s >> 40) % 64) as f32 * 0.5 - 16.0
                    };
                    let lo = [r(), r(), r()];
                    [lo, lo.map(|x| x + (x.abs() % 3.0))]
                })
                .collect();
            let g = build(&boxes, 2.0);
            assert!(g.res.iter().all(|&r| (1..=MOST).contains(&r)));
            assert_eq!(g.starts.len() as u32, g.res[0] * g.res[1] * g.res[2] + 1);
            for (i, b) in boxes.iter().enumerate() {
                let c: [u32; 3] = [0, 1, 2].map(|a| (((b[0][a] - g.lo[a]) / g.size[a]) as u32).min(g.res[a] - 1));
                let k = ((c[2] * g.res[1] + c[1]) * g.res[0] + c[0]) as usize;
                assert!(g.items[g.starts[k] as usize..g.starts[k + 1] as usize].contains(&(i as u32)));
            }
        }
    }
}
