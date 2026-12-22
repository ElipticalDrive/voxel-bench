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

    #[test]
    fn leaves_list_the_items_of_their_cells() {
        crate::kd_tree::leaves_list_the_items_of_their_cells(build);
    }
}
