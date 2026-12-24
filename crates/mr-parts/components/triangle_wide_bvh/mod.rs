//! Rays against a mesh through a four-wide bounding volume hierarchy ([`tree`], Dammertz et al.
//! 2008): the binary tree over the triangles' boxes collapsed so each node holds up to four
//! children, tested together whenever the triangles change, walked per ray with a stack, the
//! entered children pushed far to near, those entered past the nearest hit so far passed by. Each triangle a leaf holds is met as the brute
//! force query meets it (Möller and Trumbore: the ray's barycentric coordinates, edges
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
/// tree's wide nodes, 28 words each (four boxes, four child words, as [`tree::Tree::node_words`]);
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

fn $self.child_box(w: u32, c: u32, hi: bool) -> vec3<f32> {
    let b = w + 6u * c + select(0u, 3u, hi);
    return vec3<f32>(bitcast<f32>($self.nodes[b]), bitcast<f32>($self.nodes[b + 1u]), bitcast<f32>($self.nodes[b + 2u]));
}

fn $self.query.cast(ray: Ray, tmax: f32) -> $type.query {
    let o = ray.origin;
    let d = ray.dir;
    var best = -1;
    var bt = 0.0;
    var facing = false;
    var limit = tmax;
    var stack: array<u32, 128>;
    var times: array<f32, 128>;
    stack[0] = 0u;
    times[0] = 0.0;
    var top = 1u;
    var root = true;
    while (top > 0u) {
        top -= 1u;
        let kid = stack[top];
        if (!root && times[top] > limit * (1.0 + 1.0 / 65536.0) + 1.1754944e-38) { continue; }
        if ((kid & 0x80000000u) != 0u) {
            let first = kid & 0x0FFFFFFFu;
            let count = (kid >> 28u) & 7u;
            for (var j = first; j < first + count; j++) {
                let k = $self.order[j];
                let m = $self.meet(k, o, d, tmax);
                if (triangle_offer(k, m, &best, &bt, &facing)) { limit = min(limit, bt); }
            }
            continue;
        }
        root = false;
        let w = 28u * kid;
        var gt: array<f32, 4>;
        var gk: array<u32, 4>;
        var n = 0u;
        for (var c = 0u; c < 4u; c++) {
            let cw = $self.nodes[w + 24u + c];
            if (cw == 0xFFFFFFFFu) { continue; }
            let t = ray_query_box_enter($self.child_box(w, c, false), $self.child_box(w, c, true), o, d, limit);
            if (t < 0.0) { continue; }
            // Insertion keeping the nearest last.
            var j = n;
            while (j > 0u && gt[j - 1u] < t) {
                gt[j] = gt[j - 1u];
                gk[j] = gk[j - 1u];
                j -= 1u;
            }
            gt[j] = t;
            gk[j] = cw;
            n += 1u;
        }
        for (var j = 0u; j < n; j++) {
            stack[top] = gk[j];
            times[top] = gt[j];
            top += 1u;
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
        "The nearest of a mesh's triangles along the ray, through a four-wide bounding volume hierarchy.",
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
fn the_wide_tree_answers_as_every_triangle_tried() {
    trees::answers_as_every_item_tried::<Value, _>(rule());
}

/// The first of the two is hit, at t = 1.
#[cfg(test)]
#[test]
fn a_triangle_listed_twice_is_hit_as_the_first() {
    let ray = mr_core::Ray { origin: [0.5, 0.5, 1.0], dir: [0.0, 0.0, -1.0] };
    trees::hits_at(rule(), triangles::trees::listed_twice(), ray, 1.0, 1);
}
