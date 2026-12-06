//! A bounding volume hierarchy over items given by their boxes, built by parallel locally
//! ordered clustering (Meister and Bittner, TVCG 2018): the items sorted by the Morton code of
//! their centres, then rounds in which each cluster finds its nearest neighbour (the least
//! surface area of the union box) within a window of the list, and mutual nearest pairs merge,
//! until one cluster is left; ties go to the nearer in the list, then to the partner of
//! `i ^ 1` (identical boxes would otherwise chain). A tree deeper than the walk's stack allows
//! is built by the surface area heuristic over binned centroids instead. The boxes are widened
//! by a margin far above their rounding (2^-18 of their size, and 2^-18), so a ray meeting an
//! item is found to enter every box holding it.

use crate::box_tree::{Bound, INNER, area, grow, morton, sah, widen};
pub use crate::box_tree::Tree;

/// The deepest tree the walk's stack holds.
const MAX_DEPTH: usize = 60;


/// A cluster of the agglomeration: its box, its two children (`NONE` for a leaf, whose item is
/// `left`), and its depth.
#[derive(Clone, Copy)]
struct Cluster {
    b: [[f32; 3]; 2],
    left: usize,
    right: usize,
    depth: usize,
}

const NONE: usize = usize::MAX;

fn union_area(a: &[[f32; 3]; 2], b: &[[f32; 3]; 2]) -> f32 {
    let mut u = *a;
    grow(&mut u, b);
    area(u[0], u[1])
}

/// The tree over `boxes` (each `[lo, hi]`): clustered with a window of `radius` on each side.
pub fn build(boxes: &[[[f32; 3]; 2]], radius: usize) -> Tree {
    let n = boxes.len();
    if n <= 1 {
        return sah::build(boxes);
    }
    let (mut clo, mut chi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    let centre = |i: usize, a: usize| (boxes[i][0][a] + boxes[i][1][a]) * 0.5;
    for i in 0..n {
        for a in 0..3 {
            clo[a] = clo[a].min(centre(i, a));
            chi[a] = chi[a].max(centre(i, a));
        }
    }
    let mut sorted: Vec<(u32, usize)> =
        (0..n).map(|i| (morton([0, 1, 2].map(|a| centre(i, a)), clo, chi), i)).collect();
    sorted.sort_unstable();
    let mut arena: Vec<Cluster> =
        (0..n).map(|i| Cluster { b: boxes[i], left: i, right: NONE, depth: 0 }).collect();
    let mut list: Vec<usize> = sorted.iter().map(|&(_, i)| i).collect();
    while list.len() > 1 {
        let m = list.len();
        // Each cluster's nearest neighbour in the window, by (area, distance, parity, index).
        let mut nn = vec![0usize; m];
        for i in 0..m {
            let mut best: Option<(f32, usize, usize, usize)> = None;
            for j in i.saturating_sub(radius)..(i + radius + 1).min(m) {
                if j == i {
                    continue;
                }
                let key = (
                    union_area(&arena[list[i]].b, &arena[list[j]].b),
                    i.abs_diff(j),
                    usize::from(j != i ^ 1),
                    j,
                );
                let less = best.is_none_or(|b| {
                    key.0.total_cmp(&b.0).then((key.1, key.2, key.3).cmp(&(b.1, b.2, b.3))).is_lt()
                });
                if less {
                    best = Some(key);
                }
            }
            nn[i] = best.map_or(i, |b| b.3);
        }
        let mut next = Vec::with_capacity(m);
        let mut merged = false;
        let mut gone = vec![false; m];
        for i in 0..m {
            if gone[i] {
                continue;
            }
            let j = nn[i];
            if j > i && nn[j] == i {
                next.push(merge(&mut arena, list[i], list[j]));
                merged = true;
                gone[j] = true;
            } else {
                next.push(list[i]);
            }
        }
        if !merged {
            let i = (0..m - 1)
                .min_by(|&a, &b| {
                    let d = |k: usize| union_area(&arena[list[k]].b, &arena[list[k + 1]].b);
                    d(a).total_cmp(&d(b))
                })
                .unwrap_or(0);
            next.clear();
            for (k, &c) in list.iter().enumerate() {
                if k == i {
                    next.push(merge(&mut arena, c, list[i + 1]));
                } else if k != i + 1 {
                    next.push(c);
                }
            }
        }
        list = next;
    }
    let root = list[0];
    if arena[root].depth > MAX_DEPTH {
        return sah::build(boxes);
    }
    let mut tree = Tree { nodes: vec![Bound::default()], order: Vec::with_capacity(n) };
    emit(&arena, root, &mut tree, 0);
    tree
}

fn merge(arena: &mut Vec<Cluster>, a: usize, b: usize) -> usize {
    let mut u = arena[a].b;
    grow(&mut u, &arena[b].b);
    let depth = arena[a].depth.max(arena[b].depth) + 1;
    arena.push(Cluster { b: u, left: a, right: b, depth });
    arena.len() - 1
}

/// Writes the cluster `c` at node `at`, its children after it, the leaves' items to `order`.
fn emit(arena: &[Cluster], c: usize, tree: &mut Tree, at: usize) {
    let cl = arena[c];
    let (lo, hi) = widen(cl.b[0], cl.b[1]);
    if cl.right == NONE {
        tree.nodes[at] = Bound { lo, hi, first: tree.order.len() as u32, count: 1 };
        tree.order.push(cl.left as u32);
        return;
    }
    let first = tree.nodes.len();
    tree.nodes.extend([Bound::default(); 2]);
    tree.nodes[at] = Bound { lo, hi, first: first as u32, count: INNER };
    emit(arena, cl.left, tree, first);
    emit(arena, cl.right, tree, first + 1);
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
            let tree = build(&boxes, 8);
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

    fn depth(tree: &Tree, k: usize) -> usize {
        let b = tree.nodes[k];
        if b.count == INNER { 1 + depth(tree, b.first as usize).max(depth(tree, b.first as usize + 1)) } else { 0 }
    }

    /// Identical boxes do not chain, boxes in a row stay shallow.
    #[test]
    fn identical_and_lined_up_boxes_stay_shallow() {
        let same = vec![[[0.0; 3], [1.0; 3]]; 50];
        assert!(depth(&build(&same, 8), 0) <= 8);
        let row: Vec<[[f32; 3]; 2]> = (0..300).map(|i| [[i as f32, 0.0, 0.0], [i as f32 + 1.0, 1.0, 1.0]]).collect();
        assert!(depth(&build(&row, 8), 0) <= 12);
    }
}
