//! Rays against a mesh through a bounding interval hierarchy ([`tree`], Wächter and Keller
//! 2006): built over the triangles' boxes whenever the triangles change, each inner node one
//! axis and two planes, walked per ray with a stack of (node, entry, exit), the nearer child
//! first, children whose interval is empty or begins past the nearest hit so far passed by. Each
//! triangle a leaf holds is met as the brute force query meets it (Möller and Trumbore: the ray's barycentric coordinates, edges
//! included, decided before any division; where one is within its rounding of an edge, decided
//! exactly by [`triangles::sides`]); the nearest kept by the computed t, of equal ones the first
//! listed, so it answers as trying every triangle does. A hit names the cell just behind its
//! point along the ray (how far, the knob `behind`), and where asked the triangle's orientation.
//! The triangles, the tree's nodes and the leaves' order are kept as the node's state, given to
//! the device as words.
mod tree;
use crate::edges::{ray_query::trees, triangles::{self, Value}};
use crate::tree_mesh::{Mesh, Node, Rule, boxes};

/// Its walk in WGSL. Bindings: 0 the triangles, ten words each (their stored form); 1 the
/// tree's nodes, eight words each (a header of the box, then `l`, `r`, `axis`, `first`, `count`,
/// as [`tree::Tree::node_words`]);
/// 2 the triangles' indices in the leaves' order.
const WGSL: &str = concat!(
    "
@group(0) @binding($bind.0) var<storage, read_write> $self.tris: array<u32>;
@group(0) @binding($bind.1) var<storage, read_write> $self.nodes: array<u32>;
@group(0) @binding($bind.2) var<storage, read_write> $self.order: array<u32>;

",
    crate::edges::triangles::corner_wgsl!(),
    "
",
    crate::edges::triangles::meet_wgsl!(),
    "
",
    crate::edges::triangles::hit_wgsl!(),
    "

// The slack on a distance along the ray (tree::slack).
fn $self.slack(t: f32) -> f32 {
    return abs(t) * (1.0 / 65536.0) + 1.1754944e-38;
}

// A distance clamped to the finite range (WGSL has no infinity).
fn $self.fin(t: f32) -> f32 {
    return clamp(t, -FAR, FAR);
}

fn $self.query.cast(ray: Ray, tmax: f32) -> $type.query {
    let o = ray.origin;
    let d = ray.dir;
    var best = -1;
    var bt = 0.0;
    var facing = false;
    var limit = tmax;
    // Through the box of all items.
    let blo = vec3<f32>(bitcast<f32>($self.nodes[0]), bitcast<f32>($self.nodes[1]), bitcast<f32>($self.nodes[2]));
    let bhi = vec3<f32>(bitcast<f32>($self.nodes[3]), bitcast<f32>($self.nodes[4]), bitcast<f32>($self.nodes[5]));
    var near = 0.0;
    var far = tmax * (1.0 + 1.0 / 65536.0) + 1.1754944e-38;
    for (var a = 0u; a < 3u; a++) {
        if (d[a] == 0.0) {
            if (o[a] < blo[a] || o[a] > bhi[a]) { far = -1.0; }
            continue;
        }
        let t1 = $self.fin((blo[a] - o[a]) / d[a]);
        let t2 = $self.fin((bhi[a] - o[a]) / d[a]);
        near = max(near, min(t1, t2));
        far = min(far, max(t1, t2));
    }
    var stack: array<u32, 64>;
    var times: array<vec2<f32>, 64>;
    var top = 0u;
    if (near <= far) {
        stack[0] = 1u;
        times[0] = vec2<f32>(near - $self.slack(near), far + $self.slack(far));
        top = 1u;
    }
    while (top > 0u) {
        top -= 1u;
        let n = stack[top];
        let tm = times[top];
        if (tm.x > limit + $self.slack(limit)) { continue; }
        let first = $self.nodes[8u * n + 6u];
        let count = $self.nodes[8u * n + 7u];
        if (count == 0xFFFFFFFFu) {
            let l = bitcast<f32>($self.nodes[8u * n]);
            let r = bitcast<f32>($self.nodes[8u * n + 1u]);
            let a = $self.nodes[8u * n + 2u];
            var li = tm;
            var ri = tm;
            var left_first = true;
            if (d[a] == 0.0) {
                if (o[a] > l) { li = vec2<f32>(1.0, 0.0); }
                if (o[a] < r) { ri = vec2<f32>(1.0, 0.0); }
            } else {
                let tl = $self.fin((l - o[a]) / d[a]);
                let tr = $self.fin((r - o[a]) / d[a]);
                if (d[a] > 0.0) {
                    li.y = min(tm.y, tl + $self.slack(tl));
                    ri.x = max(tm.x, tr - $self.slack(tr));
                } else {
                    left_first = false;
                    li.x = max(tm.x, tl - $self.slack(tl));
                    ri.y = min(tm.y, tr + $self.slack(tr));
                }
            }
            // Far one first, so the near one is popped first.
            var c0 = first + 1u;
            var i0 = ri;
            var c1 = first;
            var i1 = li;
            if (!left_first) {
                c0 = first;
                i0 = li;
                c1 = first + 1u;
                i1 = ri;
            }
            if (i0.x <= i0.y) {
                stack[top] = c0;
                times[top] = i0;
                top += 1u;
            }
            if (i1.x <= i1.y) {
                stack[top] = c1;
                times[top] = i1;
                top += 1u;
            }
            continue;
        }
        for (var j = first; j < first + count; j++) {
            let k = $self.order[j];
            let m = $self.meet(k, o, d, tmax);
            if (triangle_offer(k, m, &best, &bt, &facing)) { limit = min(limit, bt); }
        }
    }
    var miss: $type.query;
    if (best < 0) { return miss; }
    return $self.hit(u32(best), ray, bt, facing, f32($knob.behind));
}
"
);

/// Its query, the element function of its scalar code.
#[inline]
pub fn query(node: &Node<Value, tree::Tree>) -> Mesh<Value, tree::Tree> {
    node.query()
}

pub type Is<'s> = crate::nodes::triangles_query::TrianglesQuery<'s>;

pub fn component() -> mr_core::Component {
    trees::component::<Value, _>(
        "The nearest of a mesh's triangles along the ray, through a bounding volume hierarchy.",
        triangles::port("triangles"),
        (WGSL, concat!(module_path!(), "::{query}")),
        rule(),
    )
}

fn rule() -> Rule<tree::Tree> {
    Rule {
        knobs: vec![],
        build: |c, _| tree::build(&boxes(c)),
    }
}

#[cfg(test)]
#[test]
fn the_bih_answers_as_every_triangle_tried() {
    trees::answers_as_every_item_tried::<Value, _>(rule());
}

/// The first of the two is hit, at t = 1.
#[cfg(test)]
#[test]
fn a_triangle_listed_twice_is_hit_as_the_first() {
    let ray = mr_core::Ray { origin: [0.5, 0.5, 1.0], dir: [0.0, 0.0, -1.0] };
    trees::hits_at(rule(), triangles::trees::listed_twice(), ray, 1.0, 1);
}
