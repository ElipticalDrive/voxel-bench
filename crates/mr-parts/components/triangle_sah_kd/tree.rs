//! A kd-tree over items given by their boxes, built by the surface area heuristic (Wald and
//! Havran, IRT 2006): space split by planes at the ends of the items' boxes, an item reaching
//! across a plane listed on both sides; a leaf holds a range of a shared list of items. The boxes
//! are widened by a margin far above their rounding (2^-18 of their size, and 2^-18), so a ray
//! meeting an item passes through every leaf region listing it. The walk goes front to back with
//! a stack of (node, tmin, tmax).

use crate::kd_tree;
pub use crate::kd_tree::Tree;
use crate::box_tree::area;
use crate::kd_tree::DEPTH;

/// The most items a leaf holds without a better plane being sought.
const LEAF: usize = 4;

/// The tree over `boxes` (each `[lo, hi]`).
pub fn build(boxes: &[[[f32; 3]; 2]]) -> Tree {
    kd_tree::build(boxes, plane)
}

/// The cheapest plane of a cell by the surface area heuristic among the ends of its items' boxes
/// (a side left empty costs 0.8 of its sum), none where it does not cost less than 1.5 per item.
fn plane(
    boxes: &[[[f32; 3]; 2]],
    items: &[u32],
    lo: [f32; 3],
    hi: [f32; 3],
    depth: usize,
) -> Option<(usize, f32)> {
    let n = items.len();
    let node_area = area(lo, hi);
    let limit = ((8.0 + 1.3 * (n as f32).log2()) as usize).min(DEPTH);
    // The best plane: cost, axis, position.
    let mut best: Option<(f32, usize, f32)> = None;
    if n > LEAF && depth < limit && node_area > 0.0 {
        for a in 0..3 {
            let mut los: Vec<f32> = items.iter().map(|&i| boxes[i as usize][0][a]).collect();
            let mut his: Vec<f32> = items.iter().map(|&i| boxes[i as usize][1][a]).collect();
            los.sort_unstable_by(f32::total_cmp);
            his.sort_unstable_by(f32::total_cmp);
            let mut cands: Vec<f32> = los.iter().chain(&his).copied().filter(|&v| lo[a] < v && v < hi[a]).collect();
            cands.sort_unstable_by(f32::total_cmp);
            cands.dedup();
            for s in cands {
                let nl = los.partition_point(|&x| x < s);
                let nr = n - his.partition_point(|&x| x <= s);
                let (mut hl, mut lr) = (hi, lo);
                (hl[a], lr[a]) = (s, s);
                let mut cost = 1.0
                    + 1.5 * (area(lo, hl) * nl as f32 + area(lr, hi) * nr as f32) / node_area;
                if nl == 0 || nr == 0 {
                    cost *= 0.8;
                }
                if best.is_none_or(|b| cost < b.0) {
                    best = Some((cost, a, s));
                }
            }
        }
    }
    best.filter(|b| b.0 < 1.5 * n as f32).map(|(_, a, s)| (a, s))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::box_tree::widen;
    use crate::kd_tree::{DEPTH, INNER};

    /// Every item is in a leaf of each cell its (widened) box overlaps, and in no other; no
    /// leaf is deeper than the stack allows.
    #[test]
    fn leaves_list_the_items_of_their_cells() {
        let mut s = 3u64;
        for n in [0usize, 1, 4, 5, 17, 300, 1000] {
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
            let tree = build(&boxes);
            let wide: Vec<_> = boxes.iter().map(|b| widen(b[0], b[1])).collect();
            let mut seen = vec![0; n];
            let mut todo = vec![(0usize, tree.lo, tree.hi, 0usize)];
            while let Some((k, lo, hi, depth)) = todo.pop() {
                assert!(depth <= DEPTH);
                let b = tree.nodes[k];
                if b.count == INNER {
                    let a = b.axis as usize;
                    let (mut hl, mut lr) = (hi, lo);
                    (hl[a], lr[a]) = (b.s, b.s);
                    todo.extend([(b.first as usize, lo, hl, depth + 1), (b.first as usize + 1, lr, hi, depth + 1)]);
                    continue;
                }
                let held = &tree.order[b.first as usize..(b.first + b.count) as usize];
                for (i, w) in wide.iter().enumerate() {
                    let overlaps = (0..3).all(|a| w.0[a] < hi[a] && w.1[a] > lo[a]);
                    assert_eq!(held.contains(&(i as u32)), overlaps, "item {i} in leaf {k}");
                    seen[i] += overlaps as u32;
                }
            }
            assert!(seen.iter().all(|&c| c >= 1));
        }
    }
}
