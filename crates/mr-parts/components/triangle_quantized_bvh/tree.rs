//! A bounding volume hierarchy over items given by their boxes: each node bounds its items, an
//! inner node's items split in two at the median of their boxes' centres along the axis the
//! centres spread most over, down to leaves of at most [`LEAF`] items. The boxes are widened by
//! a margin far above their rounding (2^-18 of their size, and 2^-18), so a ray meeting an item
//! is found to enter every box holding it. The nodes are stored reduced (Mahovsky and Wyvill,
//! 2006): the root's box in full, every other box as eight-bit steps of 1/255 of its parent's
//! decoded box on each axis, rounded outward so the decoded box holds the true one; the walk
//! decodes the children of a node from the node's own decoded box.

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
    /// The stored form: per node five words, the quantised boxes of its two children (bytes 0 to
    /// 5 the first child's `lo` then `hi` steps per axis, bytes 6 to 11 the second's), `first`,
    /// `count`.
    pub packed: Vec<u32>,
    /// The root's box in full: `lo`, `hi`.
    pub root: [f32; 6],
}

fn widen(lo: [f32; 3], hi: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    let m = |x: f32| x.abs() * (1.0 / 262144.0) + 1.0 / 262144.0;
    (lo.map(|x| x - m(x)), hi.map(|x| x + m(x)))
}

/// The tree over `boxes` (each `[lo, hi]`).
pub fn build(boxes: &[[[f32; 3]; 2]]) -> Tree {
    let mut tree = Tree { nodes: vec![Bound::default()], order: (0..boxes.len() as u32).collect(), ..Tree::default() };
    if !boxes.is_empty() {
        split(boxes, &mut tree, 0, boxes.len(), 0);
    }
    tree.quantise();
    tree
}

/// The box a step `q` of a parent box `lo`, `hi` decodes to on one axis (255: the parent's `hi`).
#[inline]
pub fn decode(q: u32, lo: f32, hi: f32) -> f32 {
    if q >= 255 { hi } else { lo + q as f32 * ((hi - lo) * (1.0 / 255.0)) }
}

/// The steps of a child's true `[lo, hi]` on one axis in a parent's decoded `[plo, phi]`, rounded
/// outward.
fn steps(lo: f32, hi: f32, plo: f32, phi: f32) -> (u32, u32) {
    let ext = phi - plo;
    if ext <= 0.0 {
        return (0, 255);
    }
    let mut ql = (((lo - plo) / ext * 255.0).floor().clamp(0.0, 255.0)) as u32;
    let mut qh = (((hi - plo) / ext * 255.0).ceil().clamp(0.0, 255.0)) as u32;
    while ql > 0 && decode(ql, plo, phi) > lo {
        ql -= 1;
    }
    while qh < 255 && decode(qh, plo, phi) < hi {
        qh += 1;
    }
    (ql, qh)
}

impl Tree {
    /// Fills [`Tree::packed`] and [`Tree::root`] from the true boxes, top down.
    fn quantise(&mut self) {
        let root = &self.nodes[0];
        self.root = [root.lo[0], root.lo[1], root.lo[2], root.hi[0], root.hi[1], root.hi[2]];
        self.packed = vec![0; 5 * self.nodes.len()];
        let mut todo = vec![(0usize, [root.lo, root.hi])];
        while let Some((k, [plo, phi])) = todo.pop() {
            let b = self.nodes[k];
            self.packed[5 * k + 3] = b.first;
            self.packed[5 * k + 4] = b.count;
            if b.count != INNER {
                continue;
            }
            let mut bytes = [0u8; 12];
            for c in 0..2 {
                let child = &self.nodes[b.first as usize + c];
                let (mut dlo, mut dhi) = ([0.0; 3], [0.0; 3]);
                for a in 0..3 {
                    let (ql, qh) = steps(child.lo[a], child.hi[a], plo[a], phi[a]);
                    bytes[6 * c + a] = ql as u8;
                    bytes[6 * c + 3 + a] = qh as u8;
                    dlo[a] = decode(ql, plo[a], phi[a]);
                    dhi[a] = decode(qh, plo[a], phi[a]);
                }
                todo.push((b.first as usize + c, [dlo, dhi]));
            }
            for w in 0..3 {
                self.packed[5 * k + w] = u32::from_le_bytes([bytes[4 * w], bytes[4 * w + 1], bytes[4 * w + 2], bytes[4 * w + 3]]);
            }
        }
    }
}

fn split(boxes: &[[[f32; 3]; 2]], tree: &mut Tree, start: usize, end: usize, at: usize) {
    let items = &mut tree.order[start..end];
    let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    let (mut clo, mut chi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    let centre = |i: u32, a: usize| (boxes[i as usize][0][a] + boxes[i as usize][1][a]) * 0.5;
    for &i in items.iter() {
        for a in 0..3 {
            lo[a] = lo[a].min(boxes[i as usize][0][a]);
            hi[a] = hi[a].max(boxes[i as usize][1][a]);
            clo[a] = clo[a].min(centre(i, a));
            chi[a] = chi[a].max(centre(i, a));
        }
    }
    let (lo, hi) = widen(lo, hi);
    if items.len() <= LEAF {
        tree.nodes[at] = Bound { lo, hi, first: start as u32, count: items.len() as u32 };
        return;
    }
    let axis = (0..3).max_by(|&a, &b| (chi[a] - clo[a]).total_cmp(&(chi[b] - clo[b]))).unwrap_or(0);
    let mid = items.len() / 2;
    items.select_nth_unstable_by(mid, |&a, &b| centre(a, axis).total_cmp(&centre(b, axis)).then(a.cmp(&b)));
    let first = tree.nodes.len();
    tree.nodes.extend([Bound::default(); 2]);
    tree.nodes[at] = Bound { lo, hi, first: first as u32, count: INNER };
    split(boxes, tree, start, start + mid, first);
    split(boxes, tree, start + mid, end, first + 1);
}

/// Whether the ray from `o` along `d` passes through `b` anywhere within `[0, limit]`, `limit`
/// taken a little longer than given (so an item met at `limit` is not passed by).
#[inline]
pub fn enters(blo: [f32; 3], bhi: [f32; 3], o: [f32; 3], d: [f32; 3], limit: f32) -> bool {
    let (mut near, mut far) = (0.0f32, limit * (1.0 + 1.0 / 65536.0) + f32::MIN_POSITIVE);
    for a in 0..3 {
        if d[a] == 0.0 {
            if o[a] < blo[a] || o[a] > bhi[a] {
                return false;
            }
            continue;
        }
        let (t1, t2) = ((blo[a] - o[a]) / d[a], (bhi[a] - o[a]) / d[a]);
        near = near.max(t1.min(t2));
        far = far.min(t1.max(t2));
    }
    near <= far
}

impl Tree {
    /// The stored form: [`Tree::packed`].
    pub fn node_words(&self) -> Vec<u32> {
        self.packed.clone()
    }

    /// The root's box as words (`f32` bits).
    pub fn root_words(&self) -> Vec<u32> {
        self.root.map(f32::to_bits).to_vec()
    }

    /// Calls `visit` with the items of every leaf the ray from `o` along `d` passes through
    /// within the limit `visit` returns (the nearest hit so far), with a stack of nodes to visit
    /// each with its decoded box.
    #[inline]
    pub fn walk(&self, o: [f32; 3], d: [f32; 3], tmax: f32, mut visit: impl FnMut(u32) -> f32) {
        let mut limit = tmax;
        let mut stack = [(0u32, [[0.0f32; 3]; 2]); 64];
        stack[0] = (0, [[self.root[0], self.root[1], self.root[2]], [self.root[3], self.root[4], self.root[5]]]);
        let mut top = 1;
        while top > 0 {
            top -= 1;
            let (n, [lo, hi]) = stack[top];
            if !enters(lo, hi, o, d, limit) {
                continue;
            }
            let w = &self.packed[5 * n as usize..5 * n as usize + 5];
            let (first, count) = (w[3], w[4]);
            if count == INNER {
                for c in 0..2 {
                    let byte = |k: usize| (w[(6 * c + k) / 4] >> (8 * ((6 * c + k) % 4)) & 255) as u32;
                    let (mut clo, mut chi) = ([0.0; 3], [0.0; 3]);
                    for a in 0..3 {
                        clo[a] = decode(byte(a), lo[a], hi[a]);
                        chi[a] = decode(byte(3 + a), lo[a], hi[a]);
                    }
                    stack[top] = (first + c as u32, [clo, chi]);
                    top += 1;
                }
            } else {
                for &i in &self.order[first as usize..(first + count) as usize] {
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

    /// A child's step in its parent's box: the hand case, and over random boxes the decoded box
    /// holds the true one.
    #[test]
    fn decoded_boxes_hold_the_true_ones() {
        let (ql, qh) = steps(2.5, 7.5, 0.0, 10.0);
        assert_eq!((ql, qh), (63, 192));
        assert_eq!((decode(ql, 0.0, 10.0), decode(qh, 0.0, 10.0)), (2.4705882, 7.5294123));
        let mut s = 5u64;
        let mut r = || {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((s >> 40) as f32 / 16777216.0 - 0.5) * 600.0
        };
        for round in 0..20000 {
            let (a, b) = (r(), r());
            let (plo, phi) = (a.min(b), a.max(b));
            let (c, e) = if round % 7 == 0 { (plo, phi) } else { (plo + (phi - plo) * (r() / 600.0 + 0.5), plo + (phi - plo) * (r() / 600.0 + 0.5)) };
            let (lo, hi) = (c.min(e), c.max(e));
            let (ql, qh) = steps(lo, hi, plo, phi);
            assert!(decode(ql, plo, phi) <= lo && decode(qh, plo, phi) >= hi, "{plo} {phi} {lo} {hi}");
        }
    }

    /// The walk decodes boxes holding every leaf's items.
    #[test]
    fn the_walk_reaches_every_item_by_its_own_ray() {
        let mut s = 9u64;
        let mut r = || {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((s >> 40) % 64) as f32 * 0.5 - 16.0
        };
        let boxes: Vec<[[f32; 3]; 2]> = (0..500)
            .map(|_| {
                let lo = [r(), r(), r()];
                [lo, lo.map(|x| x + 0.5 + (x.abs() % 3.0))]
            })
            .collect();
        let tree = build(&boxes);
        for (i, b) in boxes.iter().enumerate() {
            let c = [0, 1, 2].map(|a| (b[0][a] + b[1][a]) * 0.5);
            let mut met = false;
            tree.walk([c[0] - 30.0, c[1], c[2]], [1.0, 0.0, 0.0], 1000.0, |k| {
                met |= k as usize == i;
                1000.0
            });
            assert!(met, "item {i} not visited");
        }
    }
}
