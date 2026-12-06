//! A linear bounding volume hierarchy (Lauterbach et al. 2009; the hierarchy from sorted codes as
//! Karras 2012) over items given by their boxes: the items sorted by the Morton code of their
//! centres, the tree read off the codes' bits (a range splits where the highest bit differing
//! between its first and last code changes; equal codes in the middle), down to leaves of at
//! most [`LEAF`] items. The boxes are widened by
//! a margin far above their rounding (2^-18 of their size, and 2^-18), so a ray meeting an item
//! is found to enter every box holding it.

use crate::box_tree::{Bound, INNER, LEAF, morton, widen};
pub use crate::box_tree::Tree;

/// The tree over `boxes` (each `[lo, hi]`).
pub fn build(boxes: &[[[f32; 3]; 2]]) -> Tree {
    let mut tree = Tree { nodes: vec![Bound::default()], order: (0..boxes.len() as u32).collect() };
    if boxes.is_empty() {
        return tree;
    }
    let centre = |i: usize| [0, 1, 2].map(|a| (boxes[i][0][a] + boxes[i][1][a]) * 0.5);
    let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for i in 0..boxes.len() {
        let c = centre(i);
        for a in 0..3 {
            lo[a] = lo[a].min(c[a]);
            hi[a] = hi[a].max(c[a]);
        }
    }
    let mut keyed: Vec<(u32, u32)> =
        (0..boxes.len()).map(|i| (morton(centre(i), lo, hi), i as u32)).collect();
    keyed.sort_unstable();
    let codes: Vec<u32> = keyed.iter().map(|k| k.0).collect();
    tree.order = keyed.iter().map(|k| k.1).collect();
    split(boxes, &codes, &mut tree, 0, boxes.len(), 0);
    tree
}


/// Where the range of sorted `codes` splits: the first index of the second part (the range is
/// longer than one). Equal first and last codes: the middle; else after the last code agreeing
/// with the first in the highest bit where first and last differ.
fn split_at(codes: &[u32]) -> usize {
    let (first, last) = (codes[0], codes[codes.len() - 1]);
    if first == last {
        return codes.len() / 2;
    }
    let bit = 31 - (first ^ last).leading_zeros();
    // The codes agreeing with the first above `bit` and having it clear come first.
    codes.partition_point(|&c| c >> bit & 1 == first >> bit & 1)
}

fn split(
    boxes: &[[[f32; 3]; 2]],
    codes: &[u32],
    tree: &mut Tree,
    start: usize,
    end: usize,
    at: usize,
) {
    let mut all = [[f32::INFINITY; 3], [f32::NEG_INFINITY; 3]];
    for &i in &tree.order[start..end] {
        for a in 0..3 {
            all[0][a] = all[0][a].min(boxes[i as usize][0][a]);
            all[1][a] = all[1][a].max(boxes[i as usize][1][a]);
        }
    }
    let (lo, hi) = widen(all[0], all[1]);
    if end - start <= LEAF {
        tree.nodes[at] = Bound { lo, hi, first: start as u32, count: (end - start) as u32 };
        return;
    }
    let mid = split_at(&codes[start..end]);
    let first = tree.nodes.len();
    tree.nodes.extend([Bound::default(); 2]);
    tree.nodes[at] = Bound { lo, hi, first: first as u32, count: INNER };
    split(boxes, codes, tree, start, start + mid, first);
    split(boxes, codes, tree, start + mid, end, first + 1);
}


#[cfg(test)]
mod tests {
    use super::*;

    /// Codes 0b001, 0b010, 0b011, 0b100 split after the third.
    #[test]
    fn the_range_splits_at_the_highest_differing_bit() {
        assert_eq!(split_at(&[1, 2, 3, 4]), 3);
        assert_eq!(split_at(&[5, 5, 5, 5, 5]), 2);
    }

    /// Every item is in exactly one leaf, inside its box; the depth stays below the stack.
    #[test]
    fn leaves_hold_each_item_once_within_their_boxes() {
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
            let mut seen = vec![0; n];
            let mut todo = vec![(0usize, 0usize)];
            while let Some((k, depth)) = todo.pop() {
                assert!(depth < 60);
                let b = tree.nodes[k];
                if b.count == INNER {
                    todo.extend([(b.first as usize, depth + 1), (b.first as usize + 1, depth + 1)]);
                    continue;
                }
                for &i in &tree.order[b.first as usize..(b.first + b.count) as usize] {
                    seen[i as usize] += 1;
                    assert!((0..3).all(|a| b.lo[a] <= boxes[i as usize][0][a] && boxes[i as usize][1][a] <= b.hi[a]));
                }
            }
            assert!(seen.iter().all(|&c| c == 1));
        }
    }
}
