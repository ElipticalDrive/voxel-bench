//! Rays against a mesh through a uniform grid ([`crate::grid`]): the triangles binned by their boxes
//! into about `density` cells per triangle whenever they change; each ray walks the grid's cells
//! in order (a 3D DDA) and tries the triangles of each, a hit counting only where the ray is
//! still inside the cell visited (up to where it leaves it, a little past its rounding), so the
//! first cell with a hit ends the walk. Each triangle is met as the brute force query meets it
//! (Möller and Trumbore: the ray's barycentric coordinates, edges included, decided before any
//! division; where one is within its rounding of an edge, decided exactly by
//! [`triangles::sides`]); the nearest kept by the computed t, of equal ones the first listed, so
//! it answers as trying every triangle does. A hit names the cell just behind its point along
//! the ray (how far, the knob `behind`), and where asked the triangle's orientation. The
//! triangles and the grid are kept as the node's state, given to the device as words.
use crate::edges::{ray_query::trees, triangles::{self, Value}};
use crate::grid::{self, Grid};
use crate::tree_mesh::{Mesh, Node, Rule, boxes};

/// Its walk in WGSL. Bindings: 0 the triangles, ten words each (their stored form); 1 the
/// grid's shape (`lo`, `size`, `res`, as [`Grid::shape_words`]); 2 where each cell's
/// triangles start, 3 the cells' triangles.
const WGSL: &str = concat!(
    "
@group(0) @binding($bind.0) var<storage, read_write> $self.tris: array<u32>;
@group(0) @binding($bind.1) var<storage, read_write> $self.shape: array<u32>;
@group(0) @binding($bind.2) var<storage, read_write> $self.starts: array<u32>;
@group(0) @binding($bind.3) var<storage, read_write> $self.items: array<u32>;

",
    crate::edges::triangles::corner_wgsl!(),
    "
",
    crate::edges::triangles::meet_wgsl!(),
    "
",
    crate::edges::triangles::hit_wgsl!(),
    "

fn $self.query.cast(ray: Ray, tmax: f32) -> $type.query {
    let o = ray.origin;
    let d = ray.dir;
    var best = -1;
    var bt = 0.0;
    var facing = false;
    let res = vec3<u32>($self.shape[6], $self.shape[7], $self.shape[8]);
    if (res.x == 0u) { var none: $type.query; return none; }
    let lo = vec3<f32>(bitcast<f32>($self.shape[0]), bitcast<f32>($self.shape[1]), bitcast<f32>($self.shape[2]));
    let size = vec3<f32>(bitcast<f32>($self.shape[3]), bitcast<f32>($self.shape[4]), bitcast<f32>($self.shape[5]));
    let hi = lo + size * vec3<f32>(res);
    // The grid's span along the ray (grid::Grid::walk).
    var near = 0.0;
    var far = tmax;
    for (var a = 0u; a < 3u; a++) {
        if (d[a] == 0.0) {
            if (o[a] < lo[a] || o[a] > hi[a]) { var none: $type.query; return none; }
            continue;
        }
        let t1 = (lo[a] - o[a]) / d[a];
        let t2 = (hi[a] - o[a]) / d[a];
        near = max(near, min(t1, t2));
        far = min(far, max(t1, t2));
    }
    if (near > far) { var none: $type.query; return none; }
    var here = clamp(vec3<i32>(floor((o + d * near - lo) / size)), vec3<i32>(0), vec3<i32>(res) - vec3<i32>(1));
    loop {
        var next = vec3<f32>(FAR);
        for (var a = 0u; a < 3u; a++) {
            if (d[a] != 0.0) {
                let edge = lo[a] + f32(here[a] + select(0, 1, d[a] > 0.0)) * size[a];
                next[a] = (edge - o[a]) / d[a];
            }
        }
        var a = 0u;
        if (next.y < next[a]) { a = 1u; }
        if (next.z < next[a]) { a = 2u; }
        let leave = min(next[a], far);
        let k = (u32(here.z) * res.y + u32(here.y)) * res.x + u32(here.x);
        let limit = min(tmax, leave * (1.0 + 1.0 / 65536.0) + 1.1754944e-38);
        for (var j = $self.starts[k]; j < $self.starts[k + 1u]; j++) {
            let i = $self.items[j];
            let m = $self.meet(i, o, d, limit);
            _ = triangle_offer(i, m, &best, &bt, &facing);
        }
        if ((best >= 0 && bt <= leave) || leave >= far) { break; }
        here[a] += select(-1, 1, d[a] > 0.0);
        if (here[a] < 0 || here[a] >= i32(res[a])) { break; }
    }
    var miss: $type.query;
    if (best < 0) { return miss; }
    return $self.hit(u32(best), ray, bt, facing, f32($knob.behind));
}
"
);

/// Its query, the element function of its scalar code.
#[inline]
pub fn query(node: &Node<Value, Grid>) -> Mesh<Value, Grid> {
    node.query()
}

pub type Is<'s> = crate::nodes::triangles_query::TrianglesQuery<'s>;

pub fn component() -> mr_core::Component {
    trees::component::<Value, _>(
        "The nearest of a mesh's triangles along the ray, walking a uniform grid of binned triangles.",
        triangles::port("triangles"),
        (WGSL, concat!(module_path!(), "::{query}")),
        rule(),
    )
}

fn rule() -> Rule<Grid> {
    Rule {
        knobs: vec![
            mr_core::KnobDecl {
                name: "density",
                default: Some(2.0),
                doc: "about how many grid cells per triangle (at most 64 along an axis)",
                ..Default::default()
            },
        ],
        build: |c, k| grid::build(&boxes(c), k.get("density") as f32),
    }
}

#[cfg(test)]
#[test]
fn the_grid_answers_as_every_triangle_tried() {
    for density in [0.5, 2.0, 8.0] {
        let mut rule = rule();
        rule.knobs[0].default = Some(density);
        trees::answers_as_every_item_tried::<Value, _>(rule);
    }
}
