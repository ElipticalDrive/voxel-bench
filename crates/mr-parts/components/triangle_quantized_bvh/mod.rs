//! Rays against a mesh through a bounding volume hierarchy of reduced precision ([`tree`]): built over the triangles'
//! boxes whenever the triangles change, walked per ray with a stack, nodes the ray does not
//! enter before the nearest hit so far passed by. Each triangle a leaf holds is met as the brute
//! force query meets it (Möller and Trumbore: the ray's barycentric coordinates, edges
//! included, decided before any division; where one is within its rounding of an edge, decided
//! exactly by [`triangles::sides`]); the nearest kept by the computed t, of equal ones the first
//! listed, so it answers as trying every triangle does. A hit names the cell just behind its
//! point along the ray (how far, the knob `behind`), and where asked the triangle's orientation.
//! The nodes store their children's boxes as eight-bit steps inside their own decoded box
//! (rounded outward), the walk decoding them as it goes. The triangles, the tree's nodes and the leaves' order are kept as the node's state, given to
//! the device as words.
mod tree;
use crate::edges::{ray_query::trees, triangles::{self, Value}};
use crate::tree_mesh::{Mesh, Node, Rule, boxes};

/// Its walk in WGSL. Bindings: 0 the triangles, ten words each (their stored form); 1 the
/// tree's nodes, five words each (the children's quantised boxes, `first`, `count`, as
/// [`tree::Tree::node_words`]); 2 the triangles' indices in the leaves' order; 3 the root's box
/// (six `f32`).
const WGSL: &str = concat!(
    "
@group(0) @binding($bind.0) var<storage, read_write> $self.tris: array<u32>;
@group(0) @binding($bind.1) var<storage, read_write> $self.nodes: array<u32>;
@group(0) @binding($bind.2) var<storage, read_write> $self.order: array<u32>;
@group(0) @binding($bind.3) var<storage, read_write> $self.root: array<f32>;

",
    crate::edges::triangles::corner_wgsl!(),
    "
",
    crate::edges::triangles::meet_wgsl!(),
    "
",
    crate::edges::triangles::hit_wgsl!(),
    "

// The step q of the parent box plo, phi on axis a (tree::decode).
fn $self.decode(q: u32, plo: f32, phi: f32) -> f32 {
    if (q >= 255u) { return phi; }
    return plo + f32(q) * ((phi - plo) * (1.0 / 255.0));
}

// Byte k (0 to 11) of the five-word node n.
fn $self.byte(n: u32, k: u32) -> u32 {
    return ($self.nodes[5u * n + k / 4u] >> (8u * (k % 4u))) & 255u;
}

fn $self.query.cast(ray: Ray, tmax: f32) -> $type.query {
    let o = ray.origin;
    let d = ray.dir;
    var best = -1;
    var bt = 0.0;
    var facing = false;
    var limit = tmax;
    var stack: array<u32, 64>;
    var box: array<vec3<f32>, 128>;
    stack[0] = 0u;
    box[0] = vec3<f32>($self.root[0], $self.root[1], $self.root[2]);
    box[1] = vec3<f32>($self.root[3], $self.root[4], $self.root[5]);
    var top = 1u;
    while (top > 0u) {
        top -= 1u;
        let n = stack[top];
        let blo = box[2u * top];
        let bhi = box[2u * top + 1u];
        if (ray_query_box_enter(blo, bhi, o, d, limit) < 0.0) { continue; }
        let first = $self.nodes[5u * n + 3u];
        let count = $self.nodes[5u * n + 4u];
        if (count == 0xFFFFFFFFu) {
            for (var c = 0u; c < 2u; c++) {
                let b = 6u * c;
                let ql = vec3<u32>($self.byte(n, b), $self.byte(n, b + 1u), $self.byte(n, b + 2u));
                let qh = vec3<u32>($self.byte(n, b + 3u), $self.byte(n, b + 4u), $self.byte(n, b + 5u));
                stack[top] = first + c;
                box[2u * top] = vec3<f32>($self.decode(ql.x, blo.x, bhi.x), $self.decode(ql.y, blo.y, bhi.y), $self.decode(ql.z, blo.z, bhi.z));
                box[2u * top + 1u] = vec3<f32>($self.decode(qh.x, blo.x, bhi.x), $self.decode(qh.y, blo.y, bhi.y), $self.decode(qh.z, blo.z, bhi.z));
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
        "The nearest of a mesh's triangles along the ray, through a bounding volume hierarchy whose boxes are stored as eight-bit steps inside their parent's (Mahovsky and Wyvill).",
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
fn the_tree_answers_as_every_triangle_tried() {
    trees::answers_as_every_item_tried::<Value, _>(rule());
}
