//! A bounding volume hierarchy over items given by their boxes: each node bounds its items, an
//! inner node's items split in two at the median of their boxes' centres along the axis the
//! centres spread most over, down to leaves of at most [`LEAF`] items. The boxes are widened by
//! a margin far above their rounding (2^-18 of their size, and 2^-18), so a ray meeting an item
//! is found to enter every box holding it. Shared by the techniques over items of any kind
//! (blocks, faces, points, triangles): a leaf holds the items' indices. The node layout, the
//! margin, the walk and the flattening are shared too by the trees built by other rules ([`sah`],
//! and the techniques' own: Morton codes, clustering, spatial splits), each keeping only its rule.

pub(crate) mod sah;

/// The most items a leaf holds.
pub(crate) const LEAF: usize = 4;
/// A node's `count` where it is an inner node.
pub(crate) const INNER: u32 = u32::MAX;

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

/// The margin a bound at `x` is widened by: 2^-18 of its size, and 2^-18.
#[inline]
pub(crate) fn margin(x: f32) -> f32 {
    x.abs() * (1.0 / 262144.0) + 1.0 / 262144.0
}

/// The box `lo` .. `hi` widened by the [`margin`].
pub(crate) fn widen(lo: [f32; 3], hi: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    (lo.map(|x| x - margin(x)), hi.map(|x| x + margin(x)))
}

/// The surface area of the box `lo` .. `hi` (an empty extent counts 0).
pub(crate) fn area(lo: [f32; 3], hi: [f32; 3]) -> f32 {
    let e = [0, 1, 2].map(|a| (hi[a] - lo[a]).max(0.0));
    2.0 * (e[0] * e[1] + e[1] * e[2] + e[2] * e[0])
}

/// The box `b` grown by one more, `x` (an empty one is `lo > hi`, as [`EMPTY`]).
pub fn grow(b: &mut [[f32; 3]; 2], x: &[[f32; 3]; 2]) {
    for a in 0..3 {
        b[0][a] = b[0][a].min(x[0][a]);
        b[1][a] = b[1][a].max(x[1][a]);
    }
}

/// The box holding nothing.
pub(crate) const EMPTY: [[f32; 3]; 2] = [[f32::INFINITY; 3], [f32::NEG_INFINITY; 3]];

/// The 30-bit Morton code of a centroid: 10 bits per axis of its place in the centroids' bounds
/// (size 0: 0), interleaved with x lowest of each triple.
pub(crate) fn morton(c: [f32; 3], lo: [f32; 3], hi: [f32; 3]) -> u32 {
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

/// The tree over `boxes` (each `[lo, hi]`).
pub fn build(boxes: &[[[f32; 3]; 2]]) -> Tree {
    let mut tree = Tree { nodes: vec![Bound::default()], order: (0..boxes.len() as u32).collect() };
    if !boxes.is_empty() {
        split(boxes, &mut tree, 0, boxes.len(), 0);
    }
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

/// The ray's span inside the box `lo .. hi` within `[0, tmax]` by the slab method, closed along
/// the axes it moves on, half-open along one it does not: where it starts (0 where it starts
/// inside) and the axis entered across there (of axes entered at once the first; none: it
/// starts inside).
pub(crate) fn slab(lo: [f32; 3], hi: [f32; 3], o: [f32; 3], d: [f32; 3], tmax: f32) -> Option<(f32, Option<usize>)> {
    let (mut t0, mut t1, mut axis) = (0.0f32, tmax, None);
    for a in 0..3 {
        if d[a] == 0.0 {
            if o[a] < lo[a] || o[a] >= hi[a] {
                return None;
            }
            continue;
        }
        let (ta, tb) = ((lo[a] - o[a]) / d[a], (hi[a] - o[a]) / d[a]);
        let near = ta.min(tb);
        if near > t0 {
            (t0, axis) = (near, Some(a));
        }
        t1 = t1.min(ta.max(tb));
    }
    (t0 <= t1).then_some((t0, axis))
}

/// Where the ray from `o` along `d` meets the block of least cell `base` and `extent` cells
/// within `[0, tmax]`: the cell of it the ray meets and
/// t and the axis entered across (none: it starts inside) as that cell is met on its own. The
/// cell is found near the point where the ray meets the block: of the block's cells within one
/// of it along each axis the ray moves on but the one entered across, each met on its own
/// ([`slab`]), the nearest, of equally near ones the least by (z, y, x), as the walk references
/// choose among cells.
pub(crate) fn meet(base: [i32; 3], extent: [u32; 3], o: [f32; 3], d: [f32; 3], tmax: f32) -> Option<(f32, Option<usize>, [i32; 3])> {
    let lo = base.map(|c| c as f32);
    let hi: [f32; 3] = [0, 1, 2].map(|a| lo[a] + extent[a] as f32);
    let (t0, axis) = slab(lo, hi, o, d, tmax)?;
    let last = |a: usize| base[a] + extent[a] as i32 - 1;
    let near = [0, 1, 2].map(|a| {
        if Some(a) == axis {
            return if d[a] < 0.0 { last(a) } else { base[a] };
        }
        let v = if d[a] == 0.0 { o[a] } else { o[a] + t0 * d[a] };
        (v.floor() as i32).clamp(base[a], last(a))
    });
    let mut best: Option<(f32, Option<usize>, [i32; 3])> = None;
    for k in 0..27 {
        let step = [k % 3, k / 3 % 3, k / 9].map(|s| s - 1);
        let fixed = |a: usize| Some(a) == axis || d[a] == 0.0;
        if (0..3).any(|a| step[a] != 0 && fixed(a)) {
            continue;
        }
        let cell: [i32; 3] = [0, 1, 2].map(|a| near[a] + step[a]);
        if (0..3).any(|a| cell[a] < base[a] || cell[a] > last(a)) {
            continue;
        }
        let c = cell.map(|v| v as f32);
        let Some((t, entered)) = slab(c, c.map(|v| v + 1.0), o, d, tmax) else { continue };
        let key = |c: [i32; 3]| [c[2], c[1], c[0]];
        if best.is_none_or(|(bt, _, bc)| t < bt || (t == bt && key(cell) < key(bc))) {
            best = Some((t, entered, cell));
        }
    }
    best.or(Some((t0, axis, near)))
}

/// The WGSL reading the box `lo`, `hi` of node `n` of the nodes a component keeps in its storage
/// `$nodes`: statements of a function of `n`.
macro_rules! node_box_wgsl {
    ($nodes:literal) => {
        concat!(
            "    let w = 8u * n;\n",
            "    let lo = vec3<f32>(bitcast<f32>($self.", $nodes, "[w]), bitcast<f32>($self.", $nodes, "[w + 1u]), bitcast<f32>($self.", $nodes, "[w + 2u]));\n",
            "    let hi = vec3<f32>(bitcast<f32>($self.", $nodes, "[w + 3u]), bitcast<f32>($self.", $nodes, "[w + 4u]), bitcast<f32>($self.", $nodes, "[w + 5u]));\n",
        )
    };
}
pub(crate) use node_box_wgsl;

/// The WGSL of a tree's walk over the nodes a component keeps in its storage `$self.nodes` (eight
/// words each: `lo`, `hi` as `f32`, `first`, `count`): `fn $self.enters(n, o, d, limit) -> bool`,
/// whether the ray passes through node `n`'s box within `[0, limit]` ([`box_enter`]); under the
/// name `$enters` over the storage `$nodes` where given.
macro_rules! enters_wgsl {
    () => {
        crate::box_tree::enters_wgsl!("enters", "nodes")
    };
    ($enters:literal, $nodes:literal) => {
        concat!(
            "// Whether the ray passes through node n's box within [0, limit] (box_tree::box_enter).\n",
            "fn $self.", $enters, "(n: u32, o: vec3<f32>, d: vec3<f32>, limit: f32) -> bool {\n",
            crate::box_tree::node_box_wgsl!($nodes),
            "    return ray_query_box_enter(lo, hi, o, d, limit) >= 0.0;\n",
            "}\n"
        )
    };
}
pub(crate) use enters_wgsl;

/// Where the ray from `o` along `d` enters the box `lo` .. `hi` within `[0, limit]`, `limit`
/// taken a little longer than given (so an item met at `limit` is not passed by): the distance
/// (0 where it starts inside), or none. The box entry of the techniques walking trees of boxes;
/// in WGSL `ray_query_box_enter(lo, hi, o, d, limit)`, -1 for none, which every ray query
/// port declares.
#[inline]
pub fn box_enter(lo: [f32; 3], hi: [f32; 3], o: [f32; 3], d: [f32; 3], limit: f32) -> Option<f32> {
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
    /// The stored form: per node eight words, `lo`, `hi` (as `f32` bits), `first`, `count`.
    pub(crate) fn node_words(&self) -> Vec<u32> {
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
    pub fn walk(&self, o: [f32; 3], d: [f32; 3], tmax: f32, visit: impl FnMut(u32) -> f32) {
        self.walk_as(|b| (b.lo, b.hi), o, d, tmax, visit);
    }

    /// [`Tree::walk`], each node's box the one `bounds` gives of it (the nodes placed elsewhere).
    #[inline]
    pub fn walk_as(
        &self,
        bounds: impl Fn(&Bound) -> ([f32; 3], [f32; 3]),
        o: [f32; 3],
        d: [f32; 3],
        tmax: f32,
        mut visit: impl FnMut(u32) -> f32,
    ) {
        let mut limit = tmax;
        let mut stack = [0u32; 64];
        let mut top = 1;
        while top > 0 {
            top -= 1;
            let b = &self.nodes[stack[top] as usize];
            let (lo, hi) = bounds(b);
            if box_enter(lo, hi, o, d, limit).is_none() {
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

/// In the tree `build` makes, every item is in exactly one leaf, inside its box; the depth stays below the stack.
#[cfg(test)]
pub(crate) fn leaves_hold_each_item_once_within_their_boxes(build: impl Fn(&[[[f32; 3]; 2]]) -> Tree) {
    let mut s = 3u64;
    for n in [0usize, 1, 4, 5, 17, 300, 1000] {
        let boxes: Vec<[[f32; 3]; 2]> = (0..n)
            .map(|_| mr_seeded::made_box(&mut s))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_leaves_hold_each_item_once_within_their_boxes() {
        leaves_hold_each_item_once_within_their_boxes(build);
    }
}
