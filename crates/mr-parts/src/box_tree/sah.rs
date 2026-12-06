//! The tree of [`super`] over items given by their boxes, built by the surface area
//! heuristic over binned centroids (Wald, IRT 2007): each node bounds its items; an inner node's
//! items split at the cheapest of the planes between [`BINS`] bins of their centres per axis
//! (cost 1 + 1.5 (A_L N_L + A_R N_R) / A), a leaf where at most [`LEAF`] items remain or no plane
//! costs less than 1.5 per item (and from depth [`DEEP`] on at the median, to bound the
//! depth). The boxes are widened by a margin far above their rounding (2^-18 of their size, and
//! 2^-18), so a ray meeting an item is found to enter every box holding it.
//! Shared by the techniques building their trees so (or falling back to it).

pub use super::Tree;
use super::{Bound, EMPTY, INNER, LEAF, area, grow, widen};

/// The tree over `boxes` (each `[lo, hi]`).
pub fn build(boxes: &[[[f32; 3]; 2]]) -> Tree {
    let mut tree = Tree { nodes: vec![Bound::default()], order: (0..boxes.len() as u32).collect() };
    if !boxes.is_empty() {
        split(boxes, &mut tree, 0, boxes.len(), 0, 0);
    }
    tree
}

/// The bins per axis the build sorts centroids into.
const BINS: usize = 16;
/// The depth from which a node splits at the median (the walk's stack holds 64).
const DEEP: usize = 32;

fn split(boxes: &[[[f32; 3]; 2]], tree: &mut Tree, start: usize, end: usize, at: usize, depth: usize) {
    let items = &mut tree.order[start..end];
    let mut all = EMPTY;
    let (mut clo, mut chi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    let centre = |i: u32, a: usize| (boxes[i as usize][0][a] + boxes[i as usize][1][a]) * 0.5;
    for &i in items.iter() {
        grow(&mut all, &boxes[i as usize]);
        for a in 0..3 {
            clo[a] = clo[a].min(centre(i, a));
            chi[a] = chi[a].max(centre(i, a));
        }
    }
    let (lo, hi) = widen(all[0], all[1]);
    if items.len() <= LEAF {
        tree.nodes[at] = Bound { lo, hi, first: start as u32, count: items.len() as u32 };
        return;
    }
    let n = items.len();
    let bin = |c: f32, a: usize| ((BINS as f32 * (c - clo[a]) / (chi[a] - clo[a])) as usize).min(BINS - 1);
    // The best plane: cost, axis, the last bin on the left.
    let mut best: Option<(f32, usize, usize)> = None;
    let node_area = area(all[0], all[1]);
    if depth < DEEP && node_area > 0.0 {
        for a in (0..3).filter(|&a| chi[a] > clo[a]) {
            let mut count = [0usize; BINS];
            let mut bb = [EMPTY; BINS];
            for &i in items.iter() {
                let k = bin(centre(i, a), a);
                count[k] += 1;
                grow(&mut bb[k], &boxes[i as usize]);
            }
            // Right-hand areas and counts of the planes after bin k, then the left sweep.
            let mut right = [(0usize, 0.0f32); BINS];
            let (mut acc, mut m) = (EMPTY, 0);
            for k in (1..BINS).rev() {
                grow(&mut acc, &bb[k]);
                m += count[k];
                right[k - 1] = (m, if m > 0 { area(acc[0], acc[1]) } else { 0.0 });
            }
            let (mut acc, mut m) = (EMPTY, 0);
            for k in 0..BINS - 1 {
                grow(&mut acc, &bb[k]);
                m += count[k];
                let (nr, ar) = right[k];
                if m == 0 || nr == 0 {
                    continue;
                }
                let cost = 1.0 + (area(acc[0], acc[1]) * m as f32 + ar * nr as f32) / node_area * 1.5;
                if best.is_none_or(|b| cost < b.0) {
                    best = Some((cost, a, k));
                }
            }
        }
        if best.is_some_and(|b| b.0 >= 1.5 * n as f32) {
            tree.nodes[at] = Bound { lo, hi, first: start as u32, count: n as u32 };
            return;
        }
    }
    let mid;
    if let Some((_, a, k)) = best {
        // Stable partition: the left bins first.
        let mut left: Vec<u32> = items.iter().copied().filter(|&i| bin(centre(i, a), a) <= k).collect();
        mid = left.len();
        left.extend(items.iter().copied().filter(|&i| bin(centre(i, a), a) > k));
        items.copy_from_slice(&left);
    } else {
        let axis = (0..3).max_by(|&a, &b| (chi[a] - clo[a]).total_cmp(&(chi[b] - clo[b]))).unwrap_or(0);
        mid = n / 2;
        items.select_nth_unstable_by(mid, |&a, &b| centre(a, axis).total_cmp(&centre(b, axis)).then(a.cmp(&b)));
    }
    let first = tree.nodes.len();
    tree.nodes.extend([Bound::default(); 2]);
    tree.nodes[at] = Bound { lo, hi, first: first as u32, count: INNER };
    split(boxes, tree, start, start + mid, first, depth + 1);
    split(boxes, tree, start + mid, end, first + 1, depth + 1);
}

#[cfg(test)]
mod tests {
    use super::*;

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
