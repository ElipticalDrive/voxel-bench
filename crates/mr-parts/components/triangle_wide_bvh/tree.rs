//! A bounding volume hierarchy over items given by their boxes: each node bounds its items, an
//! inner node's items split in two at the median of their boxes' centres along the axis the
//! centres spread most over, down to leaves of at most [`LEAF`] items. The boxes are widened by
//! a margin far above their rounding (2^-18 of their size, and 2^-18), so a ray meeting an item
//! is found to enter every box holding it. The binary tree is then collapsed into [`Wide`]
//! nodes of up to four children, as the walk meets them.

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
    /// The collapsed tree, the root first.
    pub wide: Vec<Wide>,
}

/// A child word of a [`Wide`] node: none.
pub const NONE: u32 = u32::MAX;
/// A child word of a leaf: this bit, the count of items in bits 28 to 30, the first item (in
/// [`Tree::order`]) below; of an inner child: the index of its wide node.
pub const LEAFBIT: u32 = 1 << 31;

/// A node of up to four children: their boxes and words (unused: [`NONE`]).
#[derive(Clone, Copy, Debug)]
pub struct Wide {
    pub lo: [[f32; 3]; 4],
    pub hi: [[f32; 3]; 4],
    pub kid: [u32; 4],
}

impl Default for Wide {
    fn default() -> Self {
        Wide { lo: [[0.0; 3]; 4], hi: [[0.0; 3]; 4], kid: [NONE; 4] }
    }
}
fn widen(lo: [f32; 3], hi: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    let m = |x: f32| x.abs() * (1.0 / 262144.0) + 1.0 / 262144.0;
    (lo.map(|x| x - m(x)), hi.map(|x| x + m(x)))
}

/// The tree over `boxes` (each `[lo, hi]`).
pub fn build(boxes: &[[[f32; 3]; 2]]) -> Tree {
    let mut tree = Tree { nodes: vec![Bound::default()], order: (0..boxes.len() as u32).collect(), wide: vec![] };
    if !boxes.is_empty() {
        split(boxes, &mut tree, 0, boxes.len(), 0);
    }
    tree.collapse();
    tree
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

/// The distance at which the ray from `o` along `d` enters the box `lo`, `hi`, within `[0, limit]`,
/// `limit` taken a little longer than given (so an item met at `limit` is not passed by).
#[inline]
pub fn enters(lo: [f32; 3], hi: [f32; 3], o: [f32; 3], d: [f32; 3], limit: f32) -> Option<f32> {
    let (mut near, mut far) = (0.0f32, limit * (1.0 + 1.0 / 65536.0) + f32::MIN_POSITIVE);
    for a in 0..3 {
        if d[a] == 0.0 {
            if o[a] < lo[a] || o[a] > hi[a] {
                return None;
            }
            continue;
        }
        let (t1, t2) = ((lo[a] - o[a]) / d[a], (hi[a] - o[a]) / d[a]);
        near = near.max(t1.min(t2));
        far = far.min(t1.max(t2));
    }
    (near <= far).then_some(near)
}

impl Tree {
    /// Collapses the binary tree: a wide node starts with a binary node's two children; while
    /// fewer than four and one is inner, the inner child of the largest box area is replaced by
    /// its two children.
    fn collapse(&mut self) {
        self.wide.clear();
        let root = self.nodes[0];
        if root.count != INNER {
            let mut w = Wide::default();
            self.set_kid(&mut w, 0, 0);
            self.wide.push(w);
        } else {
            self.make(0);
        }
    }

    fn area(&self, k: u32) -> f32 {
        let b = &self.nodes[k as usize];
        let e = [0, 1, 2].map(|a| b.hi[a] - b.lo[a]);
        e[0] * e[1] + e[1] * e[2] + e[2] * e[0]
    }

    /// The child word of binary node `k` in slot `c` of `w` (its wide node made if inner).
    fn set_kid(&mut self, w: &mut Wide, c: usize, k: u32) {
        let b = self.nodes[k as usize];
        (w.lo[c], w.hi[c]) = (b.lo, b.hi);
        w.kid[c] = if b.count == INNER {
            self.make(k)
        } else if b.count == 0 {
            NONE
        } else {
            LEAFBIT | b.count << 28 | b.first
        };
    }

    /// The wide node of inner binary node `k`: its index.
    fn make(&mut self, k: u32) -> u32 {
        let at = self.wide.len() as u32;
        self.wide.push(Wide::default());
        let mut kids = vec![self.nodes[k as usize].first, self.nodes[k as usize].first + 1];
        while kids.len() < 4 {
            let pick = (0..kids.len())
                .filter(|&i| self.nodes[kids[i] as usize].count == INNER)
                .max_by(|&i, &j| self.area(kids[i]).total_cmp(&self.area(kids[j])));
            let Some(i) = pick else { break };
            let f = self.nodes[kids[i] as usize].first;
            kids[i] = f;
            kids.insert(i + 1, f + 1);
        }
        let mut w = Wide::default();
        for (c, &kid) in kids.iter().enumerate() {
            self.set_kid(&mut w, c, kid);
        }
        self.wide[at as usize] = w;
        at
    }

    /// The stored form: per wide node 28 words: the four boxes (`lo`, `hi` as `f32` bits), the
    /// four child words.
    pub fn node_words(&self) -> Vec<u32> {
        self.wide
            .iter()
            .flat_map(|w| {
                let mut x = [0u32; 28];
                for c in 0..4 {
                    for a in 0..3 {
                        x[6 * c + a] = w.lo[c][a].to_bits();
                        x[6 * c + 3 + a] = w.hi[c][a].to_bits();
                    }
                    x[24 + c] = w.kid[c];
                }
                x
            })
            .collect()
    }

    /// Calls `visit` with the items of every leaf the ray from `o` along `d` passes through
    /// within the limit `visit` returns (the nearest hit so far): of a wide node's children the
    /// entered ones pushed far to near, a popped child whose entry lies past the limit passed by.
    #[inline]
    pub fn walk(&self, o: [f32; 3], d: [f32; 3], tmax: f32, mut visit: impl FnMut(u32) -> f32) {
        let mut limit = tmax;
        let mut stack = [(0u32, 0.0f32); 128];
        // The root: a wide node (index 0) entered at 0.
        stack[0] = (0, 0.0);
        let mut top = 1;
        let mut root = true;
        while top > 0 {
            top -= 1;
            let (kid, t) = stack[top];
            if !root && t > limit * (1.0 + 1.0 / 65536.0) + f32::MIN_POSITIVE {
                continue;
            }
            if kid & LEAFBIT != 0 && kid != NONE {
                let (first, count) = (kid & 0x0FFF_FFFF, kid >> 28 & 7);
                for &i in &self.order[first as usize..(first + count) as usize] {
                    limit = limit.min(visit(i));
                }
                continue;
            }
            root = false;
            let w = &self.wide[kid as usize];
            let mut got = [(0.0f32, 0u32); 4];
            let mut n = 0;
            for c in 0..4 {
                if w.kid[c] == NONE {
                    continue;
                }
                if let Some(t) = enters(w.lo[c], w.hi[c], o, d, limit) {
                    // Insertion keeping the nearest last.
                    let mut j = n;
                    while j > 0 && got[j - 1].0 < t {
                        got[j] = got[j - 1];
                        j -= 1;
                    }
                    got[j] = (t, w.kid[c]);
                    n += 1;
                }
            }
            for &(t, k) in &got[..n] {
                stack[top] = (k, t);
                top += 1;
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

    /// Through the wide nodes every item is reached once, inside every box above it; a wide
    /// node holds four children unless the binary tree below it is too small.
    #[test]
    fn wide_nodes_hold_each_item_once_within_their_boxes() {
        let mut s = 5u64;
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
            let mut todo = vec![(0usize, vec![] as Vec<([f32; 3], [f32; 3])>)];
            while let Some((k, above)) = todo.pop() {
                let w = tree.wide[k];
                if n > 16 && k == 0 {
                    assert!(w.kid.iter().all(|&c| c != NONE));
                }
                for c in 0..4 {
                    if w.kid[c] == NONE {
                        continue;
                    }
                    let mut up = above.clone();
                    up.push((w.lo[c], w.hi[c]));
                    if w.kid[c] & LEAFBIT == 0 {
                        todo.push((w.kid[c] as usize, up));
                        continue;
                    }
                    let (first, count) = (w.kid[c] & 0x0FFF_FFFF, w.kid[c] >> 28 & 7);
                    for &i in &tree.order[first as usize..(first + count) as usize] {
                        seen[i as usize] += 1;
                        let b = boxes[i as usize];
                        assert!(up.iter().all(|(lo, hi)| (0..3).all(|a| lo[a] <= b[0][a] && b[1][a] <= hi[a])));
                    }
                }
            }
            assert!(seen.iter().all(|&c| c == 1), "n = {n}");
        }
    }
}
