//! A bounding volume hierarchy over triangles, built with spatial splits (Stich, Friedrich and
//! Dietrich, "Spatial Splits in Bounding Volume Hierarchies", HPG 2009): the binned surface area
//! heuristic over the references' centres, but where the two children's boxes would overlap by
//! more than 1e-5 of the root's area a node may instead cut space at one of [`BINS`] planes per
//! axis, the triangles across the plane becoming two references with the boxes of their clipped
//! parts, so a triangle may sit in several leaves (listed once per leaf in [`Tree::order`]). The
//! boxes are widened by a margin far above their rounding (2^-18 of their size, and 2^-18), so a
//! ray meeting a triangle is found to enter every box holding its parts.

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

fn area(lo: [f32; 3], hi: [f32; 3]) -> f32 {
    let e = [0, 1, 2].map(|a| (hi[a] - lo[a]).max(0.0));
    2.0 * (e[0] * e[1] + e[1] * e[2] + e[2] * e[0])
}

fn grow(b: &mut [[f32; 3]; 2], x: &[[f32; 3]; 2]) {
    for a in 0..3 {
        b[0][a] = b[0][a].min(x[0][a]);
        b[1][a] = b[1][a].max(x[1][a]);
    }
}

const EMPTY: [[f32; 3]; 2] = [[f32::INFINITY; 3], [f32::NEG_INFINITY; 3]];

/// A reference: a triangle's index and the box of the part of it a node holds.
type Reference = (u32, [[f32; 3]; 2]);

/// The tree over `tris` (each three corners).
pub fn build(tris: &[[[f32; 3]; 3]]) -> Tree {
    let mut tree = Tree { nodes: vec![Bound::default()], order: vec![] };
    if tris.is_empty() {
        return tree;
    }
    let refs: Vec<Reference> = (0..tris.len() as u32)
        .map(|i| {
            let c = tris[i as usize];
            (i, [[0, 1, 2].map(|k| c[0][k].min(c[1][k]).min(c[2][k])), [0, 1, 2].map(|k| c[0][k].max(c[1][k]).max(c[2][k]))])
        })
        .collect();
    let root = refs.iter().fold(EMPTY, |mut b, r| {
        grow(&mut b, &r.1);
        b
    });
    let cx = Cx { tris, root_area: area(root[0], root[1]) };
    cx.split(&mut tree, refs, 0, 0);
    tree
}

/// The bins per axis the build sorts centroids, and the spatial splits' planes, into.
const BINS: usize = 16;
/// The depth at which a node is a leaf whatever it holds (the walk's stack holds 64).
const DEEP: usize = 60;
/// The overlap of the object split's children, of the root's area, from which a spatial split
/// is tried.
const LAMBDA: f32 = 1e-5;

/// The part of the triangle `c` with `lo <= x[a] <= hi` (`keep_ge` of `v`: `x[a] >= v`, else
/// `x[a] <= v`), Sutherland-Hodgman against one plane.
fn halfspace(poly: Vec<[f32; 3]>, a: usize, v: f32, keep_ge: bool) -> Vec<[f32; 3]> {
    let inside = |p: &[f32; 3]| if keep_ge { p[a] >= v } else { p[a] <= v };
    let mut out = Vec::with_capacity(poly.len() + 1);
    for k in 0..poly.len() {
        let (p, q) = (poly[k], poly[(k + 1) % poly.len()]);
        if inside(&p) {
            out.push(p);
        }
        if inside(&p) != inside(&q) {
            let t = (v - p[a]) / (q[a] - p[a]);
            let mut x = [0, 1, 2].map(|j| p[j] + (q[j] - p[j]) * t);
            x[a] = v;
            out.push(x);
        }
    }
    out
}

/// The bounds of the part of the triangle `c` between the planes `lo` and `hi` of axis `a`.
fn clip(c: &[[f32; 3]; 3], a: usize, lo: f32, hi: f32) -> Option<[[f32; 3]; 2]> {
    let poly = halfspace(halfspace(c.to_vec(), a, lo, true), a, hi, false);
    if poly.is_empty() {
        return None;
    }
    let mut b = EMPTY;
    for p in &poly {
        grow(&mut b, &[*p, *p]);
    }
    Some(b)
}

/// The box `a` cut down to `b` (where they do not meet: `lo > hi`).
fn meet_box(a: &[[f32; 3]; 2], b: &[[f32; 3]; 2]) -> [[f32; 3]; 2] {
    [[0, 1, 2].map(|k| a[0][k].max(b[0][k])), [0, 1, 2].map(|k| a[1][k].min(b[1][k]))]
}

fn union_of<'a>(boxes: impl Iterator<Item = &'a [[f32; 3]; 2]>) -> [[f32; 3]; 2] {
    boxes.fold(EMPTY, |mut b, x| {
        grow(&mut b, x);
        b
    })
}

/// A box's surface area, 0 for an empty one.
fn area_of(b: &[[f32; 3]; 2]) -> f32 {
    if (0..3).any(|k| b[1][k] < b[0][k]) { 0.0 } else { area(b[0], b[1]) }
}

struct Cx<'a> {
    tris: &'a [[[f32; 3]; 3]],
    root_area: f32,
}

/// A split: its cost, and the two sides' references.
struct Cut {
    cost: f32,
    left: Vec<Reference>,
    right: Vec<Reference>,
}

impl Cx<'_> {
    fn split(&self, tree: &mut Tree, refs: Vec<Reference>, at: usize, depth: usize) {
        let all = union_of(refs.iter().map(|r| &r.1));
        let (lo, hi) = widen(all[0], all[1]);
        let n = refs.len();
        let leaf = |tree: &mut Tree, refs: &[Reference]| {
            let first = tree.order.len() as u32;
            tree.order.extend(refs.iter().map(|r| r.0));
            tree.nodes[at] = Bound { lo, hi, first, count: refs.len() as u32 };
        };
        if n <= LEAF || depth >= DEEP {
            leaf(tree, &refs);
            return;
        }
        let node_area = area_of(&all);
        let object = self.object_cut(&refs, node_area);
        let mut cut = object;
        if let Some(o) = &cut {
            let overlap = area_of(&meet_box(
                &union_of(o.left.iter().map(|r| &r.1)),
                &union_of(o.right.iter().map(|r| &r.1)),
            ));
            if overlap / self.root_area > LAMBDA
                && let Some(s) = self.spatial_cut(&refs, &all, node_area)
                && s.cost < o.cost
                && s.left.len() < n
                && s.right.len() < n
            {
                cut = Some(s);
            }
        }
        let Some(cut) = cut else {
            // No plane separates the centres: halve the list.
            let mut refs = refs;
            let axis = (0..3)
                .max_by(|&a, &b| {
                    let w = |k: usize| refs.iter().map(|r| r.1[0][k] + r.1[1][k]).fold(0.0, f32::max);
                    w(a).total_cmp(&w(b))
                })
                .unwrap_or(0);
            refs.sort_by(|a, b| (a.1[0][axis] + a.1[1][axis]).total_cmp(&(b.1[0][axis] + b.1[1][axis])).then(a.0.cmp(&b.0)));
            let right = refs.split_off(n / 2);
            return self.emit(tree, at, lo, hi, refs, right, depth);
        };
        if cut.cost >= 1.5 * n as f32 {
            leaf(tree, &refs);
            return;
        }
        self.emit(tree, at, lo, hi, cut.left, cut.right, depth);
    }

    #[allow(clippy::too_many_arguments)]
    fn emit(&self, tree: &mut Tree, at: usize, lo: [f32; 3], hi: [f32; 3], left: Vec<Reference>, right: Vec<Reference>, depth: usize) {
        let first = tree.nodes.len();
        tree.nodes.extend([Bound::default(); 2]);
        tree.nodes[at] = Bound { lo, hi, first: first as u32, count: INNER };
        self.split(tree, left, first, depth + 1);
        self.split(tree, right, first + 1, depth + 1);
    }

    /// The binned surface area heuristic's cheapest plane over the references' centres.
    fn object_cut(&self, refs: &[Reference], node_area: f32) -> Option<Cut> {
        let centre = |r: &Reference, a: usize| (r.1[0][a] + r.1[1][a]) * 0.5;
        let (mut clo, mut chi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
        for r in refs {
            for a in 0..3 {
                clo[a] = clo[a].min(centre(r, a));
                chi[a] = chi[a].max(centre(r, a));
            }
        }
        if node_area <= 0.0 {
            return None;
        }
        let bin = |c: f32, a: usize| ((BINS as f32 * (c - clo[a]) / (chi[a] - clo[a])) as usize).min(BINS - 1);
        let mut best: Option<(f32, usize, usize)> = None;
        for a in (0..3).filter(|&a| chi[a] > clo[a]) {
            let mut count = [0usize; BINS];
            let mut bb = [EMPTY; BINS];
            for r in refs {
                let k = bin(centre(r, a), a);
                count[k] += 1;
                grow(&mut bb[k], &r.1);
            }
            let mut right = [(0usize, 0.0f32); BINS];
            let (mut acc, mut m) = (EMPTY, 0);
            for k in (1..BINS).rev() {
                grow(&mut acc, &bb[k]);
                m += count[k];
                right[k - 1] = (m, if m > 0 { area_of(&acc) } else { 0.0 });
            }
            let (mut acc, mut m) = (EMPTY, 0);
            for k in 0..BINS - 1 {
                grow(&mut acc, &bb[k]);
                m += count[k];
                let (nr, ar) = right[k];
                if m == 0 || nr == 0 {
                    continue;
                }
                let cost = 1.0 + (area_of(&acc) * m as f32 + ar * nr as f32) / node_area * 1.5;
                if best.is_none_or(|b| cost < b.0) {
                    best = Some((cost, a, k));
                }
            }
        }
        let (cost, a, k) = best?;
        let (left, right) = refs.iter().partition(|r| bin(centre(r, a), a) <= k);
        Some(Cut { cost, left, right })
    }

    /// The cheapest spatial split: the planes between [`BINS`] bins of the node's box per axis,
    /// each reference clipped to the bins it spans.
    fn spatial_cut(&self, refs: &[Reference], all: &[[f32; 3]; 2], node_area: f32) -> Option<Cut> {
        let mut best: Option<(f32, usize, usize)> = None;
        for a in (0..3).filter(|&a| all[1][a] > all[0][a]) {
            let (blo, ext) = (all[0][a], all[1][a] - all[0][a]);
            let bin = |x: f32| (((BINS as f32 * (x - blo) / ext).floor().max(0.0)) as usize).min(BINS - 1);
            let mut bb = [EMPTY; BINS];
            let (mut enter, mut exit) = ([0usize; BINS], [0usize; BINS]);
            for r in refs {
                let (b0, b1) = (bin(r.1[0][a]), bin(r.1[1][a]));
                enter[b0] += 1;
                exit[b1] += 1;
                for (b, held) in bb.iter_mut().enumerate().take(b1 + 1).skip(b0) {
                    let part = clip(&self.tris[r.0 as usize], a, plane(blo, ext, b), plane(blo, ext, b + 1));
                    if let Some(p) = part {
                        let p = meet_box(&p, &r.1);
                        if (0..3).all(|k| p[0][k] <= p[1][k]) {
                            grow(held, &p);
                        }
                    }
                }
            }
            let mut right = [(0usize, 0.0f32); BINS];
            let (mut acc, mut m) = (EMPTY, 0);
            for k in (1..BINS).rev() {
                grow(&mut acc, &bb[k]);
                m += exit[k];
                right[k] = (m, area_of(&acc));
            }
            let (mut acc, mut m) = (EMPTY, 0);
            for k in 1..BINS {
                grow(&mut acc, &bb[k - 1]);
                m += enter[k - 1];
                let (nr, ar) = right[k];
                if m == 0 || nr == 0 {
                    continue;
                }
                let cost = 1.0 + (area_of(&acc) * m as f32 + ar * nr as f32) / node_area * 1.5;
                if best.is_none_or(|b| cost < b.0) {
                    best = Some((cost, a, k));
                }
            }
        }
        let (cost, a, k) = best?;
        let (blo, ext) = (all[0][a], all[1][a] - all[0][a]);
        let bin = |x: f32| (((BINS as f32 * (x - blo) / ext).floor().max(0.0)) as usize).min(BINS - 1);
        let p = plane(blo, ext, k);
        let (mut left, mut right) = (vec![], vec![]);
        for r in refs {
            if bin(r.1[1][a]) < k {
                left.push(*r);
            } else if bin(r.1[0][a]) >= k {
                right.push(*r);
            } else {
                let c = &self.tris[r.0 as usize];
                let l = clip(c, a, f32::NEG_INFINITY, p).map(|b| meet_box(&b, &r.1));
                let h = clip(c, a, p, f32::INFINITY).map(|b| meet_box(&b, &r.1));
                // A part lost to rounding is the box cut at the plane.
                let (mut lb, mut hb) = (r.1, r.1);
                lb[1][a] = lb[1][a].min(p);
                hb[0][a] = hb[0][a].max(p);
                let ok = |b: Option<[[f32; 3]; 2]>, fallback| b.filter(|b| (0..3).all(|k| b[0][k] <= b[1][k])).unwrap_or(fallback);
                left.push((r.0, ok(l, lb)));
                right.push((r.0, ok(h, hb)));
            }
        }
        Some(Cut { cost, left, right })
    }
}

/// The plane between bins `i - 1` and `i` of a box from `lo` of extent `ext`.
fn plane(lo: f32, ext: f32, i: usize) -> f32 {
    lo + ext * i as f32 / BINS as f32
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

    /// A triangle cut by planes keeps the bounds of the part between them, nothing where the
    /// planes miss it.
    #[test]
    fn a_triangle_clipped_by_slabs() {
        let c = [[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [0.0, 4.0, 0.0]];
        assert_eq!(clip(&c, 0, 1.0, 2.0), Some([[1.0, 0.0, 0.0], [2.0, 3.0, 0.0]]));
        assert_eq!(clip(&c, 0, 3.0, 5.0), Some([[3.0, 0.0, 0.0], [4.0, 1.0, 0.0]]));
        assert_eq!(clip(&c, 0, 5.0, 6.0), None);
        // Bins over [0, 4]: x = 1 is in bin 4, x = 4 in bin 15; plane 4 is at 1.0.
        assert_eq!(plane(0.0, 4.0, 4), 1.0);
        assert_eq!(plane(0.0, 4.0, BINS), 4.0);
    }

    /// Every triangle is in at least one leaf, and each point of it lies in the box of some leaf
    /// holding it; the depth stays below the stack.
    #[test]
    fn every_triangle_is_covered_by_its_leaves() {
        let mut s = 3u64;
        for n in [0usize, 1, 4, 5, 17, 300, 1000] {
            let mut r = || {
                s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                (s >> 40) as f32 / 16777216.0
            };
            // Long thin triangles overlap a lot, so spatial splits happen.
            let tris: Vec<[[f32; 3]; 3]> = (0..n)
                .map(|_| {
                    let o = [r() * 16.0, r() * 16.0, r() * 16.0];
                    let stretch = if r() < 0.5 { 8.0 } else { 1.0 };
                    [o, [o[0] + r() * stretch, o[1] + r(), o[2] + r()], [o[0] + r(), o[1] + r() * stretch, o[2] + r()]]
                })
                .collect();
            let tree = build(&tris);
            if n == 1000 {
                assert!(tree.order.len() > n, "no triangle was split");
            }
            let mut held: Vec<Vec<usize>> = vec![vec![]; n];
            let mut todo = vec![(0usize, 0usize)];
            while let Some((k, depth)) = todo.pop() {
                assert!(depth <= DEEP);
                let b = tree.nodes[k];
                if b.count == INNER {
                    todo.extend([(b.first as usize, depth + 1), (b.first as usize + 1, depth + 1)]);
                    continue;
                }
                for &i in &tree.order[b.first as usize..(b.first + b.count) as usize] {
                    held[i as usize].push(k);
                }
            }
            for (i, tri) in tris.iter().enumerate() {
                assert!(!held[i].is_empty(), "triangle {i} is in no leaf");
                for _ in 0..50 {
                    let (u, v) = (r(), r());
                    let (u, v) = if u + v > 1.0 { (1.0 - u, 1.0 - v) } else { (u, v) };
                    let p = [0, 1, 2].map(|k| tri[0][k] + u * (tri[1][k] - tri[0][k]) + v * (tri[2][k] - tri[0][k]));
                    assert!(
                        held[i].iter().any(|&k| (0..3).all(|a| tree.nodes[k].lo[a] <= p[a] && p[a] <= tree.nodes[k].hi[a])),
                        "a point of triangle {i} is in no box of its leaves"
                    );
                }
            }
        }
    }
}
