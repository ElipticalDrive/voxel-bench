
//! A linear bounding volume hierarchy (Lauterbach et al. 2009; the hierarchy from sorted codes as
//! Karras 2012) over items given by their boxes: the items sorted by the Morton code of their
//! centres, the tree read off the codes' bits (a range splits where the highest bit differing
//! between its first and last code changes; equal codes in the middle), down to leaves of at
//! most [`LEAF`] items. The boxes are widened by
//! a margin far above their rounding (2^-18 of their size, and 2^-18), so a ray meeting an item
//! is found to enter every box holding it.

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
