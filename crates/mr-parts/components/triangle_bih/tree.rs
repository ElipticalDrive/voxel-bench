//! A bounding interval hierarchy (Wächter and Keller, EGSR 2006) over items given by their
//! boxes: an inner node holds one axis and two planes, the left items' greatest upper bound
//! `l` and the right items' least lower bound `r` along it. Built by splitting the box of the
//! items' centres at its middle (a side left empty: the box halved towards the full side and
//! tried again, 64 times at most, then a leaf), down to leaves of at most [`LEAF`] items. The
//! bounds are widened by a margin far above their rounding (2^-18 of their size, and 2^-18),
//! so a ray meeting an item is found to pass every plane that bounds it.

/// The most items a leaf holds (more where the centres coincide).
const LEAF: usize = 4;
/// The deepest a node lies (the walk's stack holds a few more).
pub const DEPTH: usize = 60;
/// A node's `count` where it is an inner node.
pub const INNER: u32 = u32::MAX;

/// One node. A leaf: `first` its first item in [`Tree::order`], `count` how many.
/// An inner node: `count` is [`INNER`], `first` its left child (the right follows it), `axis`
/// the axis, `l` and `r` the planes.
#[derive(Clone, Copy, Debug, Default)]
pub struct Node {
    pub l: f32,
    pub r: f32,
    pub axis: u32,
    pub first: u32,
    pub count: u32,
}

/// The nodes, the root first (a leaf of no items where there are none), the items' indices in
/// the order the leaves hold them, and the box of all items (widened).
#[derive(Clone, Debug, Default)]
pub struct Tree {
    pub nodes: Vec<Node>,
    pub order: Vec<u32>,
    pub lo: [f32; 3],
    pub hi: [f32; 3],
}

/// The margin a bound is widened by.
#[inline]
fn margin(x: f32) -> f32 {
    x.abs() * (1.0 / 262144.0) + 1.0 / 262144.0
}

#[inline]
fn centre(b: &[[f32; 3]; 2], a: usize) -> f32 {
    (b[0][a] + b[1][a]) * 0.5
}

/// The tree over `boxes` (each `[lo, hi]`).
pub fn build(boxes: &[[[f32; 3]; 2]]) -> Tree {
    let mut tree = Tree { nodes: vec![Node::default()], order: (0..boxes.len() as u32).collect(), ..Tree::default() };
    if boxes.is_empty() {
        return tree;
    }
    let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    let (mut clo, mut chi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for b in boxes {
        for a in 0..3 {
            lo[a] = lo[a].min(b[0][a]);
            hi[a] = hi[a].max(b[1][a]);
            clo[a] = clo[a].min(centre(b, a));
            chi[a] = chi[a].max(centre(b, a));
        }
    }
    tree.lo = lo.map(|x| x - margin(x));
    tree.hi = hi.map(|x| x + margin(x));
    split(boxes, &mut tree, (0, boxes.len()), 0, [clo, chi], 0);
    tree
}

/// Builds node `at` over the items `range` of the order, `cbox` the box its centres are split in.
fn split(boxes: &[[[f32; 3]; 2]], tree: &mut Tree, (start, end): (usize, usize), at: usize, mut cbox: [[f32; 3]; 2], depth: usize) {
    let leaf = |tree: &mut Tree| tree.nodes[at] = Node { first: start as u32, count: (end - start) as u32, ..Node::default() };
    if end - start <= LEAF || depth >= DEPTH {
        return leaf(tree);
    }
    for _ in 0..64 {
        let axis = (0..3).max_by(|&a, &b| (cbox[1][a] - cbox[0][a]).total_cmp(&(cbox[1][b] - cbox[0][b]))).unwrap_or(0);
        if cbox[1][axis] <= cbox[0][axis] {
            break;
        }
        let mid = (cbox[0][axis] + cbox[1][axis]) * 0.5;
        // Partition: the centres below `mid` first.
        let items = &mut tree.order[start..end];
        let mut k = 0;
        for j in 0..items.len() {
            if centre(&boxes[items[j] as usize], axis) < mid {
                items.swap(j, k);
                k += 1;
            }
        }
        if k == 0 {
            cbox[0][axis] = mid;
        } else if k == items.len() {
            cbox[1][axis] = mid;
        } else {
            let l = items[..k].iter().map(|&i| boxes[i as usize][1][axis]).fold(f32::NEG_INFINITY, f32::max);
            let r = items[k..].iter().map(|&i| boxes[i as usize][0][axis]).fold(f32::INFINITY, f32::min);
            let first = tree.nodes.len();
            tree.nodes.extend([Node::default(); 2]);
            tree.nodes[at] = Node { l: l + margin(l), r: r - margin(r), axis: axis as u32, first: first as u32, count: INNER };
            let (mut left, mut right) = (cbox, cbox);
            left[1][axis] = mid;
            right[0][axis] = mid;
            split(boxes, tree, (start, start + k), first, left, depth + 1);
            split(boxes, tree, (start + k, end), first + 1, right, depth + 1);
            return;
        }
    }
    leaf(tree)
}

/// The slack on a distance along the ray (its rounding, far over).
#[inline]
fn slack(t: f32) -> f32 {
    t.abs() * (1.0 / 65536.0) + f32::MIN_POSITIVE
}

impl Tree {
    /// The stored form, eight words per node: first a header (the box `lo`, `hi` as `f32`
    /// bits, two zeros), then per node `l`, `r` (bits), `axis`, three zeros, `first`, `count`;
    /// an inner node's `first` is its left child's place in this form (one after its index).
    pub fn node_words(&self) -> Vec<u32> {
        let [lx, ly, lz] = self.lo.map(f32::to_bits);
        let [hx, hy, hz] = self.hi.map(f32::to_bits);
        let mut w = vec![lx, ly, lz, hx, hy, hz, 0, 0];
        for n in &self.nodes {
            let first = if n.count == INNER { n.first + 1 } else { n.first };
            w.extend([n.l.to_bits(), n.r.to_bits(), n.axis, 0, 0, 0, first, n.count]);
        }
        w
    }

    /// Calls `visit` with the items of every leaf the ray from `o` along `d` passes through
    /// within the limit `visit` returns (the nearest hit so far), the nearer child first, with
    /// a stack of (node, entry, exit).
    #[inline]
    pub fn walk(&self, o: [f32; 3], d: [f32; 3], tmax: f32, mut visit: impl FnMut(u32) -> f32) {
        // Through the box of all items.
        let (mut near, mut far) = (0.0f32, tmax * (1.0 + 1.0 / 65536.0) + f32::MIN_POSITIVE);
        for a in 0..3 {
            if d[a] == 0.0 {
                if o[a] < self.lo[a] || o[a] > self.hi[a] {
                    return;
                }
                continue;
            }
            let (t1, t2) = ((self.lo[a] - o[a]) / d[a], (self.hi[a] - o[a]) / d[a]);
            near = near.max(t1.min(t2));
            far = far.min(t1.max(t2));
        }
        if near > far {
            return;
        }
        let mut limit = tmax;
        let mut stack = [(0u32, 0.0f32, 0.0f32); DEPTH + 4];
        stack[0] = (0, near - slack(near), far + slack(far));
        let mut top = 1;
        while top > 0 {
            top -= 1;
            let (n, tmin, tmax) = stack[top];
            if tmin > limit + slack(limit) {
                continue;
            }
            let b = &self.nodes[n as usize];
            if b.count != INNER {
                for &i in &self.order[b.first as usize..(b.first + b.count) as usize] {
                    limit = limit.min(visit(i));
                }
                continue;
            }
            let a = b.axis as usize;
            // The intervals of the left child and of the right child (empty: entry past exit).
            let (mut li, mut ri) = ((tmin, tmax), (tmin, tmax));
            let mut left_first = true;
            if d[a] == 0.0 {
                if o[a] > b.l {
                    li = (1.0, 0.0);
                }
                if o[a] < b.r {
                    ri = (1.0, 0.0);
                }
            } else {
                let (tl, tr) = ((b.l - o[a]) / d[a], (b.r - o[a]) / d[a]);
                if d[a] > 0.0 {
                    li.1 = tmax.min(tl + slack(tl));
                    ri.0 = tmin.max(tr - slack(tr));
                } else {
                    left_first = false;
                    li.0 = tmin.max(tl - slack(tl));
                    ri.1 = tmax.min(tr + slack(tr));
                }
            }
            let (l, r) = (b.first, b.first + 1);
            let (near, far) = if left_first { ((l, li), (r, ri)) } else { ((r, ri), (l, li)) };
            for (c, (t0, t1)) in [far, near] {
                if t0 <= t1 {
                    stack[top] = (c, t0, t1);
                    top += 1;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every item is in exactly one leaf, on the side of every plane above it; the depth stays
    /// below the stack.
    #[test]
    fn leaves_hold_each_item_once_within_their_planes() {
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
            let mut todo = vec![(0usize, vec![] as Vec<(usize, bool, f32)>)];
            while let Some((k, bounds)) = todo.pop() {
                assert!(bounds.len() <= DEPTH);
                let b = tree.nodes[k];
                if b.count == INNER {
                    let a = b.axis as usize;
                    let mut lb = bounds.clone();
                    lb.push((a, true, b.l));
                    let mut rb = bounds;
                    rb.push((a, false, b.r));
                    todo.extend([(b.first as usize, lb), (b.first as usize + 1, rb)]);
                    continue;
                }
                for &i in &tree.order[b.first as usize..(b.first + b.count) as usize] {
                    seen[i as usize] += 1;
                    let bx = boxes[i as usize];
                    for &(a, below, p) in &bounds {
                        assert!(if below { bx[1][a] <= p } else { bx[0][a] >= p });
                    }
                    assert!((0..3).all(|a| tree.lo[a] <= bx[0][a] && bx[1][a] <= tree.hi[a]));
                }
            }
            assert!(seen.iter().all(|&c| c == 1));
        }
    }
}
