//! An octree over items given by their boxes (Glassner, "Space Subdivision for Fast Ray
//! Tracing", 1984), built as a kd-tree: each cube is cut at its middle into eight by three
//! planes taken in turn (z, y, x), an item reaching across a plane listed on both sides; a leaf
//! holds a range of a shared list of items. A cut that does not pay (no item fewer on a side, or
//! over 1.5 references per item) makes a leaf. The boxes are widened by a margin far above their
//! rounding (2^-18 of their size, and 2^-18), so a ray meeting an item passes through every leaf
//! region listing it. The walk goes front to back with a stack of (node, tmin, tmax).

use crate::kd_tree;
pub use crate::kd_tree::Tree;

/// The most items a leaf holds without being cut.
const LEAF: usize = 4;
/// The deepest the octree grows: eight octree levels of three cuts each.
const OCTREE_DEPTH: usize = 24;

/// The tree over `boxes` (each `[lo, hi]`).
pub fn build(boxes: &[[[f32; 3]; 2]]) -> Tree {
    kd_tree::build(boxes, plane)
}

/// One level of the octree: the cube cut at its middle on the axis `[z, y, x][depth % 3]`, where
/// the cut pays (an item fewer on each side, at most 1.5 references per item).
fn plane(
    boxes: &[[[f32; 3]; 2]],
    items: &[u32],
    lo: [f32; 3],
    hi: [f32; 3],
    depth: usize,
) -> Option<(usize, f32)> {
    let n = items.len();
    let a = [2, 1, 0][depth % 3];
    let s = (lo[a] + hi[a]) / 2.0;
    let below = items.iter().filter(|&&i| boxes[i as usize][0][a] < s).count();
    let above = items.iter().filter(|&&i| boxes[i as usize][1][a] > s).count();
    let pays = below.max(above) < n && 2 * (below + above) <= 3 * n;
    (n > LEAF && depth < OCTREE_DEPTH && pays).then_some((a, s))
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

    /// Boxes on a half-cell grid are listed fewer than ten times each.
    #[test]
    fn few_references_per_item() {
        let mut s = 5u64;
        let mut r = || {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((s >> 40) % 64) as f32 * 0.5
        };
        let boxes: Vec<[[f32; 3]; 2]> = (0..2000)
            .map(|_| {
                let lo = [r(), r(), r()];
                [lo, lo.map(|x| x + (r() % 2.0))]
            })
            .collect();
        let tree = build(&boxes);
        assert!(tree.order.len() < 10 * boxes.len(), "{}", tree.order.len());
    }
}
