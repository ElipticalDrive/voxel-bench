//! A kd-tree over items given by their boxes: space split by planes, an item reaching across a
//! plane listed on both sides; a leaf holds a range of a shared list of items. The boxes are
//! widened by a margin far above their rounding ([`widen`]), so a ray meeting an item passes
//! through every leaf region listing it. The walk goes front to back with a stack of (node, tmin,
//! tmax). Shared by the techniques building kd-trees: each gives only its rule for a node's plane.

use crate::box_tree::widen;

/// The deepest a tree grows (the walk's stack holds one more).
pub(crate) const DEPTH: usize = 30;
/// A node's `count` where it is an inner node.
pub(crate) const INNER: u32 = u32::MAX;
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

/// The tree over `boxes` (each `[lo, hi]`, widened first): from the root, `plane` gives the cut of
/// a node's cell `lo` .. `hi` at depth `depth` holding `items` (the widened boxes' indices) as
/// its axis and position, or none for a leaf; the items below the plane go to the first child,
/// those above to the second (one reaching across to both).
pub fn build(
    boxes: &[[[f32; 3]; 2]],
    plane: impl Fn(&[[[f32; 3]; 2]], &[u32], [f32; 3], [f32; 3], usize) -> Option<(usize, f32)>,
) -> Tree {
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
    split(&boxes, &plane, &mut tree, (0..boxes.len() as u32).collect(), [lo, hi], 0, 0);
    tree
}

type Plane<'a> =
    &'a dyn Fn(&[[[f32; 3]; 2]], &[u32], [f32; 3], [f32; 3], usize) -> Option<(usize, f32)>;

fn split(
    boxes: &[[[f32; 3]; 2]],
    plane: Plane,
    tree: &mut Tree,
    items: Vec<u32>,
    [lo, hi]: [[f32; 3]; 2],
    at: usize,
    depth: usize,
) {
    let Some((a, s)) = plane(boxes, &items, lo, hi, depth) else {
        let (first, count) = (tree.order.len() as u32, items.len() as u32);
        tree.nodes[at] = Node { first, count, ..Node::default() };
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
    split(boxes, plane, tree, below, [lo, hl], first, depth + 1);
    split(boxes, plane, tree, above, [lr, hi], first + 1, depth + 1);
}

impl Tree {
    /// The stored form: per node four words, `s` (as `f32` bits), `axis`, `first`, `count`.
    pub(crate) fn node_words(&self) -> Vec<u32> {
        self.nodes.iter().flat_map(|n| [n.s.to_bits(), n.axis, n.first, n.count]).collect()
    }

    /// The root box's six words, `lo` then `hi` (as `f32` bits).
    pub(crate) fn root_words(&self) -> Vec<u32> {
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
            let (mut ts_lo, mut ts_hi) = (-crate::FAR, crate::FAR);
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

/// In the tree `build` makes, every item is in a leaf of each cell its (widened) box overlaps, and in no other; no
/// leaf is deeper than the stack allows.
#[cfg(test)]
pub(crate) fn leaves_list_the_items_of_their_cells(build: impl Fn(&[[[f32; 3]; 2]]) -> Tree) {
    let mut s = 3u64;
    for n in [0usize, 1, 4, 5, 17, 300, 1000] {
        let boxes: Vec<[[f32; 3]; 2]> = (0..n)
            .map(|_| mr_seeded::made_box(&mut s))
            .collect();
        let tree = build(&boxes);
        let wide: Vec<_> = boxes.iter().map(|b| crate::box_tree::widen(b[0], b[1])).collect();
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
