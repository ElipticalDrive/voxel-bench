//! Ray queries over blocks answered by the GPU's hardware ray queries: every block is one box of
//! an acceleration structure the device traverses; each box the ray reaches is met by the slab
//! method as the blocks' reference meets its cells (`block_walk`: closed along the axes the ray
//! moves on, half-open along one it does not; a ray starting inside hits at 0), to the device's
//! rounding: of the block's cells next to the point where the ray meets it, each met on its own,
//! the nearest, of equally near ones the least by (z, y, x), its t and face; the nearest is
//! kept, of equally near ones the first in (z, y, x) order of the cells. The blocks are kept on
//! the host, the state set anew whenever they change, and given to the device as boxes. WGSL alone: the query is the device's.
use crate::edges::{blocks, ray_query};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

/// The query in WGSL. Bindings: 0 the boxes (six floats per block: its least and greatest
/// corner), 1 the blocks (two `vec4<i32>` each: cell and material, extent and 0), and the
/// structure over the boxes.
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.boxes: array<f32>;
@group(0) @binding($bind.1) var<storage, read_write> $self.blocks: array<vec4<i32>>;
@group(0) @binding($boxes.0) var $self.scene: acceleration_structure;

// The ray's span inside the box lo .. hi within [0, tmax] (slab in the scalar code): where it
// starts and the axis entered across there (-1: none); t < 0: it does not meet it.
fn $self.slab(lo: vec3<f32>, hi: vec3<f32>, o: vec3<f32>, d: vec3<f32>, tmax: f32) -> vec2<f32> {
    var t0 = 0.0;
    var t1 = tmax;
    var axis = -1;
    for (var a = 0; a < 3; a++) {
        if (d[a] == 0.0) {
            if (o[a] < lo[a] || o[a] >= hi[a]) { return vec2<f32>(-1.0, 0.0); }
            continue;
        }
        let ta = (lo[a] - o[a]) / d[a];
        let tb = (hi[a] - o[a]) / d[a];
        let near = min(ta, tb);
        if (near > t0) { t0 = near; axis = a; }
        t1 = min(t1, max(ta, tb));
    }
    if (!(t0 <= t1)) { return vec2<f32>(-1.0, 0.0); }
    return vec2<f32>(t0, f32(axis));
}

// Where the ray meets block k within [0, tmax]: t and the axis entered across (-1: none, it
// starts inside) as the cell met (into *cell) is met on its own; t < 0: it does not meet it.
// The cell: of the block's cells within one of the point where the ray meets the block along
// each axis the ray moves on but the one entered across, the nearest, of equally near ones the
// least by (z, y, x).
fn $self.enter(k: u32, o: vec3<f32>, d: vec3<f32>, tmax: f32, cell: ptr<function, vec3<i32>>) -> vec2<f32> {
    let base = $self.blocks[2u * k].xyz;
    let ext = $self.blocks[2u * k + 1u].xyz;
    let top = base + ext - vec3<i32>(1);
    let lo = vec3<f32>(base);
    let e = $self.slab(lo, lo + vec3<f32>(ext), o, d, tmax);
    if (e.x < 0.0) { return e; }
    let axis = i32(e.y);
    var near = base;
    for (var a = 0; a < 3; a++) {
        if (a == axis) {
            if (d[a] < 0.0) { near[a] = top[a]; }
            continue;
        }
        var v = o[a];
        if (d[a] != 0.0) { v = o[a] + e.x * d[a]; }
        near[a] = clamp(i32(floor(v)), base[a], top[a]);
    }
    var best = vec2<f32>(-1.0, 0.0);
    var bc = near;
    for (var j = 0; j < 27; j++) {
        let step = vec3<i32>(j % 3, j / 3 % 3, j / 9) - vec3<i32>(1);
        let c = near + step;
        var skip = any(c < base) || any(c > top);
        for (var a = 0; a < 3; a++) {
            if (step[a] != 0 && (a == axis || d[a] == 0.0)) { skip = true; }
        }
        if (skip) { continue; }
        let m = $self.slab(vec3<f32>(c), vec3<f32>(c) + vec3<f32>(1.0), o, d, tmax);
        if (m.x >= 0.0 && (best.x < 0.0 || m.x < best.x || (m.x == best.x && $self.before(c, bc)))) {
            best = m;
            bc = c;
        }
    }
    if (best.x < 0.0) {
        *cell = near;
        return e;
    }
    *cell = bc;
    return best;
}

// Whether cell `a` comes before cell `b` in (z, y, x) order.
fn $self.before(a: vec3<i32>, b: vec3<i32>) -> bool {
    return a.z < b.z || (a.z == b.z && (a.y < b.y || (a.y == b.y && a.x < b.x)));
}

fn $self.query.cast(ray: Ray, tmax: f32) -> $type.query {
    var miss: $type.query;
    var q: ray_query;
    // The nearest met so far: block, t, axis, cell.
    var best = -1;
    var bt = tmax;
    var baxis = -1;
    var bcell = vec3<i32>(0);
    rayQueryInitialize(&q, $self.scene, RayDesc(0u, 0xFFu, 0.0, tmax, ray.origin, ray.dir));
    while (rayQueryProceed(&q)) {
        let c = rayQueryGetCandidateIntersection(&q);
        if (c.kind == RAY_QUERY_INTERSECTION_AABB) {
            let k = c.primitive_index;
            var cell = vec3<i32>(0);
            let e = $self.enter(k, ray.origin, ray.dir, tmax, &cell);
            if (e.x >= 0.0 && (best < 0 || e.x < bt || (e.x == bt && $self.before(cell, bcell)))) {
                best = i32(k);
                bt = e.x;
                baxis = i32(e.y);
                bcell = cell;
                rayQueryGenerateIntersection(&q, e.x);
            }
        }
    }
    if (best < 0) { return miss; }
    var h: $type.query;
    h.t = bt; h.cx = bcell.x; h.cy = bcell.y; h.cz = bcell.z;
    h.material = u32($self.blocks[2u * u32(best)].w);
$holds query.orientation
    var normal = vec3<f32>(0.0);
    if (baxis >= 0) { normal[baxis] = select(1.0, -1.0, ray.dir[baxis] > 0.0); }
    h.nx = normal.x; h.ny = normal.y; h.nz = normal.z;
$end
    return h;
}
";

/// The blocks as words: per block its box (six `f32`) and its cell, material and extent (eight
/// words), at one place in both, made anew whenever the blocks change.
#[derive(Default)]
struct Node {
    /// The blocks the words were made of.
    blocks: Option<blocks::Value>,
    boxes: Vec<u32>,
    cells: Vec<u32>,
    /// How many times the blocks changed.
    version: u64,
}

impl Node {
    /// The words of `set`, made anew where it differs from the blocks kept.
    fn keep(&mut self, set: &blocks::Value) {
        if self.blocks.as_ref().is_some_and(|b| **b == **set) {
            return;
        }
        self.boxes = set
            .iter()
            .flat_map(|b| {
                let lo = b.cell.map(|v| v as f32);
                let hi: [f32; 3] = [0, 1, 2].map(|a| lo[a] + b.extent[a] as f32);
                [lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]].map(f32::to_bits)
            })
            .collect();
        self.cells = set
            .iter()
            .flat_map(|b| {
                let [x, y, z] = b.cell.map(|v| v as u32);
                let [ex, ey, ez] = b.extent;
                [x, y, z, b.material as u32, ex, ey, ez, 0]
            })
            .collect();
        self.blocks = Some(set.clone());
        self.version += 1;
    }
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        assert_eq!(f, 0, "its query's only API is wgsl");
        let set: blocks::Value = io.input::<blocks::Value>(0).clone();
        self.keep(&set);
    }
    fn words_version(&self) -> u64 {
        self.version
    }
    fn words(&self) -> Vec<Vec<u32>> {
        vec![self.boxes.clone(), self.cells.clone()]
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![blocks::port("blocks")],
        outputs: vec![ray_query::port("query").gives(ray_query::ORIENTATION)],
        functions: vec![
            FnDecl {
                reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::State],
                writes: vec![Write::State],
                pure: true,
                apis: vec!["scalar"],
                ..FnDecl::new("update", Domain::Once)
            },
            FnDecl {
                reads: vec![Read::State],
                writes: vec![Write::Output { port: 0, how: Out::Callable }],
                pure: true,
                apis: vec!["wgsl"],
                ..FnDecl::new("query", Domain::Open)
            },
        ],
        code: vec![("wgsl", WGSL)],
        meta: &[("is", "technique")],
        // It meets blocks as closed boxes by distances the device's division rounds, so a cell
        // only touched is met or not, and of faces met at once any is crossed first.
        cases: mr_core::Cases {
            keeps: ["contact", "crossing"].map(|case| mr_core::Keeps { case, mode: "any", ..Default::default() }).to_vec(),
            ..Default::default()
        },
        ..Component::new(
            "Ray queries over blocks answered by the GPU's hardware over one box per block.",
            mr_core::node_maker(|_| Box::new(Node::default())),
        )
    }
}
