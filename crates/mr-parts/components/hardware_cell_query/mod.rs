//! The world's cells asked by the GPU's hardware ray queries: every non-empty cell is one box
//! of an acceleration structure the device traverses; each box the ray reaches is met exactly
//! (its entry, as a cell walk finds it, to the device's rounding), and the nearest is kept, of equally near ones the
//! first in (z, y, x) order. The cells are kept on the
//! host, changed by each change, and given to the device as boxes (all of them after any
//! change).
use std::collections::BTreeMap;

use crate::edges::{ray_query, world_changes};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

/// The query in WGSL. Bindings: the boxes (six floats per cell), the cells (x, y, z, material
/// per box) and the structure over the boxes.
const WGSL: &str = "
$holds query.orientation
alias $self.Hit = HitN;
$else
alias $self.Hit = Hit;
$end
@group(0) @binding($bind.0) var<storage, read_write> $self.boxes: array<f32>;
@group(0) @binding($bind.1) var<storage, read_write> $self.cells: array<vec4<i32>>;
@group(0) @binding($boxes.0) var $self.scene: acceleration_structure;

// Where the ray enters cell `c` within [0, tmax]: t and the axis entered across (-1: it starts
// inside), or t < 0 if it misses.
fn $self.enter(o: vec3<f32>, d: vec3<f32>, c: vec3<i32>, tmax: f32) -> vec2<f32> {
    let lo = vec3<f32>(c);
    let hi = lo + vec3<f32>(1.0);
    var t0 = 0.0;
    var t1 = tmax;
    var axis = -1.0;
    for (var a = 0; a < 3; a++) {
        if (d[a] == 0.0) {
            if (o[a] < lo[a] || o[a] >= hi[a]) { return vec2<f32>(-1.0, 0.0); }
            continue;
        }
        let ta = (lo[a] - o[a]) / d[a];
        let tb = (hi[a] - o[a]) / d[a];
        let near = select(tb, ta, ta < tb);
        let far = select(ta, tb, ta < tb);
        if (near > t0) { t0 = near; axis = f32(a); }
        t1 = min(t1, far);
    }
    if (!(t0 <= t1)) { return vec2<f32>(-1.0, 0.0); }
    return vec2<f32>(t0, axis);
}

fn $self.query.cast(ray: Ray, tmax: f32) -> $self.Hit {
    var miss: $self.Hit;
    var q: ray_query;
    // The nearest box met so far (index, t): of equally near ones the first in (z, y, x) order.
    var best = -1;
    var bt = tmax;
    rayQueryInitialize(&q, $self.scene, RayDesc(0u, 0xFFu, 0.0, tmax, ray.origin, ray.dir));
    while (rayQueryProceed(&q)) {
        let c = rayQueryGetCandidateIntersection(&q);
        if (c.kind == RAY_QUERY_INTERSECTION_AABB) {
            let k = i32(c.primitive_index);
            let e = $self.enter(ray.origin, ray.dir, $self.cells[k].xyz, tmax);
            if (e.x >= 0.0 && (best < 0 || e.x < bt || (e.x == bt && $self.before($self.cells[k].xyz, $self.cells[best].xyz)))) {
                best = k;
                bt = e.x;
                rayQueryGenerateIntersection(&q, e.x);
            }
        }
    }
    if (best < 0) { return miss; }
    let cell = $self.cells[best];
    let e = $self.enter(ray.origin, ray.dir, cell.xyz, tmax);
$holds query.orientation
    var normal = vec3<i32>(0);
$end
$holds query.orientation
    if (e.y >= 0.0) { normal[i32(e.y)] = select(1, -1, ray.dir[i32(e.y)] > 0.0); }
$end
$holds query.orientation
    return HitN(e.x, cell.x, cell.y, cell.z, f32(normal.x), f32(normal.y), f32(normal.z), u32(cell.w));
$else
    return Hit(e.x, cell.x, cell.y, cell.z, u32(cell.w));
$end
}

// Whether cell `a` comes before cell `b` in (z, y, x) order.
fn $self.before(a: vec3<i32>, b: vec3<i32>) -> bool {
    return a.z < b.z || (a.z == b.z && (a.y < b.y || (a.y == b.y && a.x < b.x)));
}
";

#[derive(Default)]
struct Node {
    /// The non-empty cells, their boxes given in this order.
    cells: BTreeMap<[i32; 3], u16>,
    /// How many times the cells changed.
    version: u64,
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        assert_eq!(f, 0, "its query's only API is wgsl");
        let changes: &world_changes::Value = io.input(0);
        for c in changes.iter() {
            if c.material == 0 {
                self.cells.remove(&c.cell);
            } else {
                self.cells.insert(c.cell, c.material);
            }
        }
        if !changes.is_empty() {
            self.version += 1;
        }
    }
    fn words_version(&self) -> u64 {
        self.version
    }
    fn words(&self) -> Vec<Vec<u32>> {
        let boxes = self
            .cells
            .keys()
            .flat_map(|c| {
                let lo = c.map(|v| v as f32);
                [lo[0], lo[1], lo[2], lo[0] + 1.0, lo[1] + 1.0, lo[2] + 1.0].map(f32::to_bits)
            })
            .collect();
        let cells = self
            .cells
            .iter()
            .flat_map(|(c, m)| [c[0] as u32, c[1] as u32, c[2] as u32, *m as u32])
            .collect();
        vec![boxes, cells]
    }
}

pub fn component() -> Component {
    Component {
        doc: "Ray queries answered by the GPU's hardware over one box per non-empty cell.",
        inputs: vec![world_changes::port("changes").asynchronous()],
        outputs: vec![ray_query::port("query")],
        knobs: vec![],
        functions: vec![
            FnDecl {
                name: "update",
                domain: Domain::Once,
                reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::State],
                writes: vec![Write::State],
                pure: true,
                apis: vec!["scalar"],
            },
            FnDecl {
                name: "query",
                domain: Domain::Open,
                reads: vec![Read::State],
                writes: vec![Write::Output { port: 0, how: Out::Callable }],
                pure: true,
                apis: vec!["wgsl"],
            },
        ],
        new: mr_core::node_maker(|_| Box::new(Node::default())),
        code: vec![("wgsl", WGSL)],
        meta: &[("is", "technique")],
        known: mr_core::known_maker(mr_core::known::none),
        // It meets cells as closed boxes by distances the device's division rounds, so a cell
        // only touched is hit or not, and of faces met at once any is crossed first.
        cases: mr_core::Cases {
            decides: vec![],
            rank: None,
            keeps: ["contact", "crossing"].map(|case| mr_core::Keeps { case, mode: "any", apis: &[] }).to_vec(),
        },
    }
}
