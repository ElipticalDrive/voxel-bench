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

    #[test]
    fn leaves_list_the_items_of_their_cells() {
        crate::kd_tree::leaves_list_the_items_of_their_cells(build);
    }

    /// Boxes on a half-cell grid are listed fewer than ten times each.
    #[test]
    fn few_references_per_item() {
        let mut s = 5u64;
        let mut r = || mr_seeded::below(&mut s, 64) as f32 * 0.5;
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
