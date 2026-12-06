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

// Where the ray meets block k within [0, tmax] (ray_query_block_meet on the block's cell and extent).
fn $self.enter(k: u32, o: vec3<f32>, d: vec3<f32>, tmax: f32, cell: ptr<function, vec3<i32>>) -> vec2<f32> {
    return ray_query_block_meet($self.blocks[2u * k].xyz, $self.blocks[2u * k + 1u].xyz, o, d, tmax, cell);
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
            if (e.x >= 0.0 && (best < 0 || e.x < bt || (e.x == bt && ray_query_before(cell, bcell)))) {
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
