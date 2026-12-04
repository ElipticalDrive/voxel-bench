//! A bounding volume hierarchy over items given by their boxes, built by parallel locally
//! ordered clustering (Meister and Bittner, TVCG 2018): the items sorted by the Morton code of
//! their centres, then rounds in which each cluster finds its nearest neighbour (the least
//! surface area of the union box) within a window of the list, and mutual nearest pairs merge,
//! until one cluster is left; ties go to the nearer in the list, then to the partner of
//! `i ^ 1` (identical boxes would otherwise chain). A tree deeper than the walk's stack allows
//! is built by the surface area heuristic over binned centroids instead. The boxes are widened
//! by a margin far above their rounding (2^-18 of their size, and 2^-18), so a ray meeting an
//! item is found to enter every box holding it.

/// The most items a leaf holds.
const LEAF: usize = 4;
/// A node's `count` where it is an inner node.
pub const INNER: u32 = u32::MAX;

#[derive(Clone, Copy, Debug, Default)]
pub struct Bound {
    pub lo: [f32; 3],
    pub hi: [f32; 3],
    /// A leaf: its first item in [`Tree::order`]; an inner node: its first child (the other
    /// follows it).
    pub first: u32,
    /// A leaf: how many items it holds; [`INNER`]: an inner node.
    pub count: u32,
}

/// The nodes, the root first (a leaf of no items where there are none), and the items' indices
/// in the order the leaves hold them.
#[derive(Clone, Debug, Default)]
pub struct Tree {
    pub nodes: Vec<Bound>,
    pub order: Vec<u32>,
}

fn widen(lo: [f32; 3], hi: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    let m = |x: f32| x.abs() * (1.0 / 262144.0) + 1.0 / 262144.0;
    (lo.map(|x| x - m(x)), hi.map(|x| x + m(x)))
}

/// The deepest tree the walk's stack holds.
const MAX_DEPTH: usize = 60;

/// The 30-bit Morton code of a centroid: 10 bits per axis of its place in the centroids' bounds
/// (size 0: 0), interleaved with x lowest of each triple.
fn morton(c: [f32; 3], lo: [f32; 3], hi: [f32; 3]) -> u32 {
    let spread = |mut v: u32| {
        v = (v | (v << 16)) & 0x0300_00FF;
        v = (v | (v << 8)) & 0x0300_F00F;
        v = (v | (v << 4)) & 0x030C_30C3;
        (v | (v << 2)) & 0x0924_9249
    };
    let q = |a: usize| {
        let size = hi[a] - lo[a];
        if size > 0.0 { ((1023.99 * (c[a] - lo[a]) / size) as u32).min(1023) } else { 0 }
    };
    spread(q(0)) | spread(q(1)) << 1 | spread(q(2)) << 2
}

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
        return build_sah(boxes);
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
        return build_sah(boxes);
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

/// The tree by the surface area heuristic over binned centroids (a node splits at the cheapest
/// of the planes between [`BINS`] bins of its items' centres per axis, cost
/// 1 + 1.5 (A_L N_L + A_R N_R) / A; a leaf where at most [`LEAF`] items remain or no plane costs
/// less than 1.5 per item).
fn build_sah(boxes: &[[[f32; 3]; 2]]) -> Tree {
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

fn area(lo: [f32; 3], hi: [f32; 3]) -> f32 {
    let e = [0, 1, 2].map(|a| (hi[a] - lo[a]).max(0.0));
    2.0 * (e[0] * e[1] + e[1] * e[2] + e[2] * e[0])
}

/// The box of a bin's items grown by one more (an empty one is `lo > hi`).
fn grow(b: &mut [[f32; 3]; 2], x: &[[f32; 3]; 2]) {
    for a in 0..3 {
        b[0][a] = b[0][a].min(x[0][a]);
        b[1][a] = b[1][a].max(x[1][a]);
    }
}

const EMPTY: [[f32; 3]; 2] = [[f32::INFINITY; 3], [f32::NEG_INFINITY; 3]];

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

/// Whether the ray from `o` along `d` passes through `b` anywhere within `[0, limit]`, `limit`
/// taken a little longer than given (so an item met at `limit` is not passed by).
#[inline]
pub fn enters(b: &Bound, o: [f32; 3], d: [f32; 3], limit: f32) -> bool {
    let (mut near, mut far) = (0.0f32, limit * (1.0 + 1.0 / 65536.0) + f32::MIN_POSITIVE);
    for a in 0..3 {
        if d[a] == 0.0 {
            if o[a] < b.lo[a] || o[a] > b.hi[a] {
                return false;
            }
            continue;
        }
        let (t1, t2) = ((b.lo[a] - o[a]) / d[a], (b.hi[a] - o[a]) / d[a]);
        near = near.max(t1.min(t2));
        far = far.min(t1.max(t2));
    }
    near <= far
}

impl Tree {
    /// The stored form: per node eight words, `lo`, `hi` (as `f32` bits), `first`, `count`.
    pub fn node_words(&self) -> Vec<u32> {
        self.nodes
            .iter()
            .flat_map(|b| {
                let [lx, ly, lz] = b.lo.map(f32::to_bits);
                let [hx, hy, hz] = b.hi.map(f32::to_bits);
                [lx, ly, lz, hx, hy, hz, b.first, b.count]
            })
            .collect()
    }

    /// Calls `visit` with the items of every leaf the ray from `o` along `d` passes through
    /// within the limit `visit` returns (the nearest hit so far), with a stack of nodes to visit.
    #[inline]
    pub fn walk(&self, o: [f32; 3], d: [f32; 3], tmax: f32, mut visit: impl FnMut(u32) -> f32) {
        let mut limit = tmax;
        let mut stack = [0u32; 64];
        let mut top = 1;
        while top > 0 {
            top -= 1;
            let b = &self.nodes[stack[top] as usize];
            if !enters(b, o, d, limit) {
                continue;
            }
            if b.count == INNER {
                stack[top] = b.first;
                stack[top + 1] = b.first + 1;
                top += 2;
            } else {
                for &i in &self.order[b.first as usize..(b.first + b.count) as usize] {
                    limit = limit.min(visit(i));
                }
            }
        }
    }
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
