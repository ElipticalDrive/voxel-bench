//! A kd-tree over items given by their boxes, built by the surface area heuristic (Wald and
//! Havran, IRT 2006): space split by planes at the ends of the items' boxes, an item reaching
//! across a plane listed on both sides; a leaf holds a range of a shared list of items. The boxes
//! are widened by a margin far above their rounding (2^-18 of their size, and 2^-18), so a ray
//! meeting an item passes through every leaf region listing it. The walk goes front to back with
//! a stack of (node, tmin, tmax).

/// The most items a leaf holds without a better plane being sought.
const LEAF: usize = 4;
/// The deepest a tree grows (the walk's stack holds one more).
const DEPTH: usize = 30;
/// A node's `count` where it is an inner node.
pub const INNER: u32 = u32::MAX;
/// The relative margin the ray's `t` at a plane and at a node's limit is given.
pub const MARGIN: f32 = 1.0 / 16384.0;

/// An inner node (`count` is [`INNER`]): the plane `s` on `axis`, its first child the one below
/// the plane, the other following; a leaf: `first` and `count` its range of [`Tree::order`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Node {
    pub s: f32,
    pub axis: u32,
    pub first: u32,
    pub count: u32,
}

/// The nodes, the root first, the root's box, and the leaves' items.
#[derive(Clone, Debug, Default)]
pub struct Tree {
    pub nodes: Vec<Node>,
    pub order: Vec<u32>,
    pub lo: [f32; 3],
    pub hi: [f32; 3],
}

fn widen(lo: [f32; 3], hi: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    let m = |x: f32| x.abs() * (1.0 / 262144.0) + 1.0 / 262144.0;
    (lo.map(|x| x - m(x)), hi.map(|x| x + m(x)))
}

fn area(lo: [f32; 3], hi: [f32; 3]) -> f32 {
    let e = [0, 1, 2].map(|a| (hi[a] - lo[a]).max(0.0));
    2.0 * (e[0] * e[1] + e[1] * e[2] + e[2] * e[0])
}

/// The tree over `boxes` (each `[lo, hi]`).
pub fn build(boxes: &[[[f32; 3]; 2]]) -> Tree {
    let mut tree = Tree { nodes: vec![Node::default()], ..Tree::default() };
    if boxes.is_empty() {
        return tree;
    }
    let boxes: Vec<[[f32; 3]; 2]> = boxes.iter().map(|b| widen(b[0], b[1])).map(|(l, h)| [l, h]).collect();
    let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for b in &boxes {
        for a in 0..3 {
            lo[a] = lo[a].min(b[0][a]);
            hi[a] = hi[a].max(b[1][a]);
        }
    }
    (tree.lo, tree.hi) = (lo, hi);
    split(&boxes, &mut tree, (0..boxes.len() as u32).collect(), lo, hi, 0, 0);
    tree
}

fn split(
    boxes: &[[[f32; 3]; 2]],
    tree: &mut Tree,
    items: Vec<u32>,
    lo: [f32; 3],
    hi: [f32; 3],
    at: usize,
    depth: usize,
) {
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
    let Some((_, a, s)) = best.filter(|b| b.0 < 1.5 * n as f32) else {
        tree.nodes[at] = Node { first: tree.order.len() as u32, count: n as u32, ..Node::default() };
        tree.order.extend(items);
        return;
    };
    let below: Vec<u32> = items.iter().copied().filter(|&i| boxes[i as usize][0][a] < s).collect();
    let above: Vec<u32> = items.iter().copied().filter(|&i| boxes[i as usize][1][a] > s).collect();
    let first = tree.nodes.len();
    tree.nodes.extend([Node::default(); 2]);
    tree.nodes[at] = Node { s, axis: a as u32, first: first as u32, count: INNER };
    let (mut hl, mut lr) = (hi, lo);
    (hl[a], lr[a]) = (s, s);
    split(boxes, tree, below, lo, hl, first, depth + 1);
    split(boxes, tree, above, lr, hi, first + 1, depth + 1);
}

impl Tree {
    /// The stored form: per node four words, `s` (as `f32` bits), `axis`, `first`, `count`.
    pub fn node_words(&self) -> Vec<u32> {
        self.nodes.iter().flat_map(|n| [n.s.to_bits(), n.axis, n.first, n.count]).collect()
    }

    /// The root box's six words, `lo` then `hi` (as `f32` bits).
    pub fn root_words(&self) -> Vec<u32> {
        self.lo.iter().chain(&self.hi).map(|x| x.to_bits()).collect()
    }

    /// Calls `visit` with the items of every leaf the ray from `o` along `d` passes through
    /// within the limit `visit` returns (the nearest hit so far), front to back.
    #[inline]
    pub fn walk(&self, o: [f32; 3], d: [f32; 3], tmax: f32, mut visit: impl FnMut(u32) -> f32) {
        let mut limit = tmax;
        let (mut t0, mut t1) = (0.0f32, limit * (1.0 + 1.0 / 65536.0) + f32::MIN_POSITIVE);
        for a in 0..3 {
            if d[a] == 0.0 {
                if o[a] < self.lo[a] || o[a] > self.hi[a] {
                    return;
                }
                continue;
            }
            let (a1, a2) = ((self.lo[a] - o[a]) / d[a], (self.hi[a] - o[a]) / d[a]);
            t0 = t0.max(a1.min(a2));
            t1 = t1.min(a1.max(a2));
        }
        if t0 > t1 {
            return;
        }
        let mut stack = [(0u32, 0.0f32, 0.0f32); DEPTH + 2];
        stack[0] = (0, t0, t1);
        let mut top = 1;
        while top > 0 {
            top -= 1;
            let (k, tmin, tfar) = stack[top];
            if tmin > limit * (1.0 + 1.0 / 65536.0) + f32::MIN_POSITIVE {
                continue;
            }
            let n = &self.nodes[k as usize];
            if n.count != INNER {
                for &i in &self.order[n.first as usize..(n.first + n.count) as usize] {
                    limit = limit.min(visit(i));
                }
                continue;
            }
            let (s, a) = (n.s, n.axis as usize);
            let (mut near, mut far) = (n.first, n.first + 1);
            let (mut do_near, mut do_far) = (true, true);
            let (mut ts_lo, mut ts_hi) = (-3.0e38f32, 3.0e38f32);
            if d[a] == 0.0 {
                do_near = o[a] <= s;
                do_far = o[a] >= s;
            } else {
                let ts = (s - o[a]) / d[a];
                let m = ts.abs() * MARGIN + f32::MIN_POSITIVE;
                (ts_lo, ts_hi) = (ts - m, ts + m);
                if d[a] < 0.0 {
                    (near, far) = (far, near);
                }
                if ts_lo > tfar {
                    do_far = false;
                } else if ts_hi < tmin {
                    do_near = false;
                }
            }
            if do_far {
                stack[top] = (far, ts_lo.max(tmin), tfar);
                top += 1;
            }
            if do_near {
                stack[top] = (near, tmin, ts_hi.min(tfar));
                top += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
