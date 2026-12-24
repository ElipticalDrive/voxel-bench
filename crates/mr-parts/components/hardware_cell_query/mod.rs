//! The world's cells asked by the GPU's hardware ray queries: every non-empty cell is one box
//! of an acceleration structure the device traverses; each box the ray reaches is met exactly
//! (its entry, as a cell walk finds it, to the device's rounding), and the nearest is kept, of equally near ones the
//! first in (z, y, x) order. The cells are kept on the
//! host as boxes, each change writing one cell's place (a cell gone has its place filled by
//! the last); the device's structure is built anew over all boxes after any change.
use std::collections::HashMap;

use crate::edges::{ray_query, the_world::geometry};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

/// The query in WGSL. Bindings: the boxes (six floats per cell), the cells (x, y, z, material
/// per box) and the structure over the boxes.
const WGSL: &str = "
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

fn $self.query.cast(ray: Ray, tmax: f32) -> $type.query {
    var miss: $type.query;
    var q: ray_query;
    // The nearest box met so far (index, t): of equally near ones the first in (z, y, x) order.
    var best = -1;
    var bt = tmax;
    // The device finds the boxes by distances of its own rounding, and may leave out one met at
    // exactly the end; which are within tmax is decided here.
    rayQueryInitialize(&q, $self.scene, RayDesc(0u, 0xFFu, 0.0, ray_query_past(tmax), ray.origin, ray.dir));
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
    var h: $type.query;
    h.t = e.x; h.cx = cell.x; h.cy = cell.y; h.cz = cell.z; h.material = u32(cell.w);
$holds query.orientation
    h.nx = f32(normal.x); h.ny = f32(normal.y); h.nz = f32(normal.z);
$end
    return h;
}

// Whether cell `a` comes before cell `b` in (z, y, x) order.
fn $self.before(a: vec3<i32>, b: vec3<i32>) -> bool {
    return a.z < b.z || (a.z == b.z && (a.y < b.y || (a.y == b.y && a.x < b.x)));
}
";

/// The cells as words kept by the changes: per cell a box (six `f32`) and its cell and
/// material (four words), at one place in both; a cell gone has its place filled by the last.
#[derive(Default)]
struct Node {
    /// Each solid cell's place.
    at: HashMap<[i32; 3], usize>,
    boxes: Vec<u32>,
    cells: Vec<u32>,
    /// Places written by changes.
    touched: u64,
    version: u64,
}

impl Node {
    /// One change applied: the cell's place written, taken at the end or freed.
    fn apply(&mut self, cell: [i32; 3], m: u16) {
        match (self.at.get(&cell).copied(), m) {
            (None, 0) => return,
            (Some(i), 0) => {
                self.at.remove(&cell);
                let last = self.at.len();
                if i != last {
                    self.boxes.copy_within(6 * last..6 * last + 6, 6 * i);
                    self.cells.copy_within(4 * last..4 * last + 4, 4 * i);
                    let moved = [0, 1, 2].map(|a| self.cells[4 * i + a] as i32);
                    self.at.insert(moved, i);
                }
                self.boxes.truncate(6 * last);
                self.cells.truncate(4 * last);
            }
            (Some(i), m) => self.cells[4 * i + 3] = m as u32,
            (None, m) => {
                self.at.insert(cell, self.at.len());
                let lo = cell.map(|v| v as f32);
                self.boxes.extend([lo[0], lo[1], lo[2], lo[0] + 1.0, lo[1] + 1.0, lo[2] + 1.0].map(f32::to_bits));
                self.cells.extend([cell[0] as u32, cell[1] as u32, cell[2] as u32, m as u32]);
            }
        }
        self.touched += 1;
    }
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        assert_eq!(f, 0, "its query's only API is wgsl");
        let changes: &geometry::Value = io.input(0);
        for c in changes.iter() {
            self.apply(c.cell, c.material);
        }
        if !changes.is_empty() {
            self.version += 1;
        }
    }
    fn words_version(&self) -> u64 {
        self.version
    }
    fn words(&self) -> Vec<Vec<u32>> {
        vec![self.boxes.clone(), self.cells.clone()]
    }
}

pub type Is<'s> = crate::nodes::changes_query::ChangesQuery<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![crate::edges::the_world::port("changes").reads("geometry").asynchronous()],
        outputs: vec![ray_query::port("query").gives(ray_query::ORIENTATION)],
        functions: vec![
            FnDecl {
                reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::State],
                writes: vec![Write::State],
                apis: vec!["scalar"],
                ..FnDecl::new("update", Domain::Once)
            },
            FnDecl {
                reads: vec![Read::State],
                writes: vec![Write::Output { port: 0, how: Out::Callable }],
                apis: vec!["wgsl"],
                ..FnDecl::new("query", Domain::Open)
            },
        ],
        code: vec![("wgsl", WGSL)],
        meta: &[("is", "technique")],
        // It meets cells as closed boxes by distances the device's division rounds, so a cell
        // only touched is hit or not, and of faces met at once any is crossed first.
        cases: mr_core::Cases {
            keeps: ["contact", "crossing"].map(|case| mr_core::Keeps { case, mode: "any", ..Default::default() }).to_vec(),
            ..Default::default()
        },
        loss: ray_query::DIVIDED,
        ..Component::new(
            "Ray queries answered by the GPU's hardware over one box per non-empty cell.",
            mr_core::node_maker(|_| Box::new(Node::default())),
        )
    }
}

#[cfg(test)]
mod tests {
    use mr_seeded::next;
    use super::*;
    use std::collections::BTreeMap;

    /// After random changes the kept words hold every solid cell once, its box and material
    /// at one place (as words made afresh from the cells, up to the order of places), and each
    /// change writes at most one place besides moving the last into a gap.
    #[test]
    fn kept_words_are_the_cells_made_afresh() {
        let mut s = 9u64;
        for round in 0..100 {
            let mut r = |m: u32| next(&mut s) % m;
            let mut node = Node::default();
            let mut cells = BTreeMap::new();
            for _ in 0..20 {
                let mut batch = BTreeMap::new();
                for _ in 0..r(30) {
                    batch.insert([r(5) as i32 - 2, r(5) as i32, -(r(5) as i32)], if r(3) == 0 { 0 } else { 1 + r(4) as u16 });
                }
                let before = node.touched;
                for (&c, &m) in &batch {
                    node.apply(c, m);
                    if m == 0 { cells.remove(&c) } else { cells.insert(c, m) };
                }
                assert!(node.touched - before <= batch.len() as u64, "round {round}");
                let mut kept: Vec<_> = (0..node.at.len()).map(|i| (node.boxes[6 * i..6 * i + 6].to_vec(), node.cells[4 * i..4 * i + 4].to_vec())).collect();
                kept.sort();
                let mut fresh: Vec<_> = cells
                    .iter()
                    .map(|(c, &m)| {
                        let lo = c.map(|v| v as f32);
                        let b = [lo[0], lo[1], lo[2], lo[0] + 1.0, lo[1] + 1.0, lo[2] + 1.0].map(f32::to_bits).to_vec();
                        (b, vec![c[0] as u32, c[1] as u32, c[2] as u32, m as u32])
                    })
                    .collect();
                fresh.sort();
                assert_eq!(kept, fresh, "round {round}");
                assert_eq!((node.boxes.len(), node.cells.len()), (6 * cells.len(), 4 * cells.len()));
                assert!(node.at.iter().all(|(c, &i)| node.cells[4 * i..4 * i + 3] == c.map(|v| v as u32)));
            }
        }
    }
}
