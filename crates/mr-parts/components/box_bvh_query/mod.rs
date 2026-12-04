//! Ray queries over blocks through a bounding volume hierarchy ([`tree`]): built over the blocks
//! whenever they change, walked per ray with a stack, nodes the ray does not pass through before
//! the nearest hit so far passed by. Each block a leaf holds is met by the slab method as the
//! blocks' reference meets its cells (`block_walk`: closed along the axes the ray moves on,
//! half-open along one it does not; a ray starting inside hits at 0): of the block's cells next
//! to the point where the ray meets it, each met on its own, the nearest ([`meet`]); the nearest
//! wins, of equally near ones the first in (z, y, x) order of the cells. The tree and the blocks
//! are the node's state, given to the device as words; the walk in scalar code and WGSL alike.
mod tree;

use std::sync::Arc;

use crate::edges::{
    blocks::{self, Block},
    ray_query::{self, Hit, RayQuery, Set},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Write};

/// The ray's span inside the box `lo .. hi` within `[0, tmax]` by the slab method, closed along
/// the axes it moves on, half-open along one it does not: where it starts (0 where it starts
/// inside) and the axis entered across there (of axes entered at once the first; none: it
/// starts inside).
fn slab(lo: [f32; 3], hi: [f32; 3], o: [f32; 3], d: [f32; 3], tmax: f32) -> Option<(f32, Option<usize>)> {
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

/// Where the ray from `o` along `d` meets `b` within `[0, tmax]`: the cell of `b` it meets and
/// t and the axis entered across (none: it starts inside) as that cell is met on its own. The
/// cell is found near the point where the ray meets the block: of the block's cells within one
/// of it along each axis the ray moves on but the one entered across, each met on its own
/// ([`slab`]), the nearest, of equally near ones the least by (z, y, x), as the walk references
/// choose among cells.
pub fn meet(b: &Block, o: [f32; 3], d: [f32; 3], tmax: f32) -> Option<(f32, Option<usize>, [i32; 3])> {
    let lo = b.cell.map(|c| c as f32);
    let hi: [f32; 3] = [0, 1, 2].map(|a| lo[a] + b.extent[a] as f32);
    let (t0, axis) = slab(lo, hi, o, d, tmax)?;
    let last = |a: usize| b.cell[a] + b.extent[a] as i32 - 1;
    let near = [0, 1, 2].map(|a| {
        if Some(a) == axis {
            return if d[a] < 0.0 { last(a) } else { b.cell[a] };
        }
        let v = if d[a] == 0.0 { o[a] } else { o[a] + t0 * d[a] };
        (v.floor() as i32).clamp(b.cell[a], last(a))
    });
    let mut best: Option<(f32, Option<usize>, [i32; 3])> = None;
    for k in 0..27 {
        let step = [k % 3, k / 3 % 3, k / 9].map(|s| s - 1);
        let fixed = |a: usize| Some(a) == axis || d[a] == 0.0;
        if (0..3).any(|a| step[a] != 0 && fixed(a)) {
            continue;
        }
        let cell: [i32; 3] = [0, 1, 2].map(|a| near[a] + step[a]);
        if (0..3).any(|a| cell[a] < b.cell[a] || cell[a] > last(a)) {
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

/// The blocks and the tree over them.
pub struct Kept {
    blocks: blocks::Value,
    tree: tree::Tree,
}

impl Default for Kept {
    /// No blocks: a root leaf of none.
    fn default() -> Kept {
        Kept { blocks: blocks::Value::default(), tree: tree::build(&[]) }
    }
}

/// The query: the tree walked, every block of a leaf passed through met.
pub struct Bvh(Arc<Kept>);

impl<O: Set> RayQuery<O> for Bvh {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>> {
        let (o, d) = (ray.origin, ray.dir);
        let mut best: Option<(f32, Option<usize>, [i32; 3], u16)> = None;
        let key = |c: [i32; 3]| [c[2], c[1], c[0]];
        self.0.tree.walk(o, d, tmax, |i| {
            let b = &self.0.blocks[i as usize];
            if let Some((t, axis, cell)) = meet(b, o, d, tmax)
                && best.is_none_or(|(bt, _, bc, _)| t < bt || (t == bt && key(cell) < key(bc)))
            {
                best = Some((t, axis, cell, b.material));
            }
            best.map_or(tmax, |b| b.0)
        });
        best.map(|(t, axis, cell, m)| Hit::new(t, cell, m).orientation(|| ray_query::face(axis, d)))
    }
}

/// The walk in WGSL. Bindings: 0 the tree's nodes (eight words each: least and greatest corner
/// as `f32`, first, count), 1 the blocks' indices in the leaves' order, 2 the blocks (two
/// `vec4<i32>` each: cell and material, extent and 0).
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.nodes: array<u32>;
@group(0) @binding($bind.1) var<storage, read_write> $self.order: array<u32>;
@group(0) @binding($bind.2) var<storage, read_write> $self.blocks: array<vec4<i32>>;

fn $self.corner(n: u32, k: u32) -> vec3<f32> {
    let w = 8u * n + 3u * k;
    return vec3<f32>(bitcast<f32>($self.nodes[w]), bitcast<f32>($self.nodes[w + 1u]), bitcast<f32>($self.nodes[w + 2u]));
}

// Whether the ray passes through node n anywhere within [0, limit] (taken a little longer).
fn $self.enters(n: u32, o: vec3<f32>, d: vec3<f32>, limit: f32) -> bool {
    let lo = $self.corner(n, 0u);
    let hi = $self.corner(n, 1u);
    var near = 0.0;
    var far = limit * (1.0 + 1.0 / 65536.0) + 1.17549435e-38;
    for (var a = 0; a < 3; a++) {
        if (d[a] == 0.0) {
            if (o[a] < lo[a] || o[a] > hi[a]) { return false; }
            continue;
        }
        let t1 = (lo[a] - o[a]) / d[a];
        let t2 = (hi[a] - o[a]) / d[a];
        near = max(near, min(t1, t2));
        far = min(far, max(t1, t2));
    }
    return near <= far;
}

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
// least by (z, y, x) (meet in the scalar code).
fn $self.meet(k: u32, o: vec3<f32>, d: vec3<f32>, tmax: f32, cell: ptr<function, vec3<i32>>) -> vec2<f32> {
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
    let o = ray.origin;
    let d = ray.dir;
    // The nearest met so far: block, t, axis, cell.
    var best = -1;
    var bt = tmax;
    var baxis = -1;
    var bcell = vec3<i32>(0);
    var stack: array<u32, 64>;
    var top = 1u;
    stack[0] = 0u;
    while (top > 0u) {
        top -= 1u;
        let n = stack[top];
        if (!$self.enters(n, o, d, bt)) { continue; }
        let first = $self.nodes[8u * n + 6u];
        let count = $self.nodes[8u * n + 7u];
        if (count == 0xFFFFFFFFu) {
            stack[top] = first;
            stack[top + 1u] = first + 1u;
            top += 2u;
            continue;
        }
        for (var j = first; j < first + count; j++) {
            let k = $self.order[j];
            var cell = vec3<i32>(0);
            let e = $self.meet(k, o, d, tmax, &cell);
            if (e.x >= 0.0 && (best < 0 || e.x < bt || (e.x == bt && $self.before(cell, bcell)))) {
                best = i32(k);
                bt = e.x;
                baxis = i32(e.y);
                bcell = cell;
            }
        }
    }
    var miss: $type.query;
    if (best < 0) { return miss; }
    var h: $type.query;
    h.t = bt; h.cx = bcell.x; h.cy = bcell.y; h.cz = bcell.z;
    h.material = u32($self.blocks[2u * u32(best)].w);
$holds query.orientation
    var normal = vec3<f32>(0.0);
    if (baxis >= 0) { normal[baxis] = select(1.0, -1.0, d[baxis] > 0.0); }
    h.nx = normal.x; h.ny = normal.y; h.nz = normal.z;
$end
    return h;
}
";

/// Its query, for scalar code built together and its node's own `call` alike: over the blocks
/// it was given last.
#[inline]
pub fn query(node: &Node) -> Bvh {
    Bvh(node.kept.clone())
}

#[derive(Default)]
pub struct Node {
    kept: Arc<Kept>,
    /// How many times the blocks changed.
    version: u64,
    /// The parts its query's hits hold ([`ray_query::held_out`]).
    held: u32,
}

impl Node {
    /// The tree built anew over `set` where it differs from the blocks kept.
    fn keep(&mut self, set: &blocks::Value) {
        if *self.kept.blocks == **set {
            return;
        }
        let boxes: Vec<[[f32; 3]; 2]> = set
            .iter()
            .map(|b| {
                let lo = b.cell.map(|c| c as f32);
                [lo, [0, 1, 2].map(|a| lo[a] + b.extent[a] as f32)]
            })
            .collect();
        self.kept = Arc::new(Kept { blocks: set.clone(), tree: tree::build(&boxes) });
        self.version += 1;
    }
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            let set: blocks::Value = io.input::<blocks::Value>(0).clone();
            self.keep(&set);
        } else {
            ray_query::put(io, 0, self.held, query(self));
        }
    }
    fn words_version(&self) -> u64 {
        self.version
    }
    fn words(&self) -> Vec<Vec<u32>> {
        let t = &self.kept.tree;
        let nodes = t.nodes.iter().flat_map(|b| [b.lo.map(f32::to_bits), b.hi.map(f32::to_bits)].concat().into_iter().chain([b.first, b.count])).collect();
        let cells = self
            .kept
            .blocks
            .iter()
            .flat_map(|b| {
                let [x, y, z] = b.cell.map(|v| v as u32);
                let [ex, ey, ez] = b.extent;
                [x, y, z, b.material as u32, ex, ey, ez, 0]
            })
            .collect();
        vec![nodes, t.order.clone(), cells]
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
                apis: vec!["scalar", "wgsl"],
                ..FnDecl::new("query", Domain::Open)
            },
        ],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{query}"))],
        meta: &[("is", "technique")],
        // Blocks met as closed boxes, faces met at once crossed in the axes' order; which cell of
        // a block a ray through a line between them meets is decided by its rounded point.
        cases: mr_core::Cases {
            keeps: ["contact", "crossing"].map(|case| mr_core::Keeps { case, mode: "any", ..Default::default() }).to_vec(),
            ..Default::default()
        },
        ..Component::new(
            "Ray queries over blocks through a bounding volume hierarchy built over them.",
            mr_core::node_maker(|k| Box::new(Node { held: ray_query::held_out(k, 0), ..Node::default() })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn next(s: &mut u64) -> u32 {
        *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (*s >> 33) as u32
    }

    /// Over random blocks of several cells (touching ones included) and random rays (half from
    /// and towards points on a grid of quarter cells, some along an axis), the query answers as
    /// the walk references over the cells the blocks cover (`ray_query::nearest_cell`).
    #[test]
    fn the_tree_answers_as_the_cells_walked() {
        let mut s = 5u64;
        let mut met = 0;
        for round in 0..300 {
            let mut r = |m: u32| (next(&mut s) % m) as i32;
            // A cell is covered at most once: a block overlapping one kept is left out.
            let mut set: Vec<Block> = vec![];
            for _ in 0..r(60) + 1 {
                let b = Block {
                    cell: [r(9) - 4, r(9) - 4, r(9) - 4],
                    extent: [1 + r(3) as u32, 1 + r(3) as u32, 1 + r(3) as u32],
                    material: 1 + r(5) as u16,
                };
                let apart = |c: &Block| (0..3).any(|a| b.cell[a] >= c.cell[a] + c.extent[a] as i32 || c.cell[a] >= b.cell[a] + b.extent[a] as i32);
                if set.iter().all(apart) {
                    set.push(b);
                }
            }
            let mut cells: Vec<ray_query::Cell> = set.iter().flat_map(|b| b.covers()).collect();
            cells.sort_by_key(|&(c, _)| [c[2], c[1], c[0]]);
            let set: blocks::Value = Arc::new(set);
            let mut node = Node::default();
            node.keep(&set);
            let q = query(&node);
            for _ in 0..200 {
                let grid = r(2) == 0;
                let mut point = || -> [f32; 3] {
                    [0, 1, 2].map(|_| if grid { r(64) as f32 * 0.25 - 8.0 } else { (r(1 << 20) as f32 / (1 << 16) as f32) - 8.0 })
                };
                let (o, at) = (point(), point());
                let mut d: [f32; 3] = [0, 1, 2].map(|a| at[a] - o[a]);
                if r(4) == 0 {
                    d[r(3) as usize] = 0.0;
                }
                if d == [0.0; 3] {
                    continue;
                }
                let ray = Ray { origin: o, dir: d };
                let got: Option<Hit<ray_query::Full>> = q.cast(&ray, 1000.0);
                let want: Option<Hit<ray_query::Full>> = ray_query::nearest_cell(&cells, &ray, 1000.0);
                met += usize::from(want.is_some());
                assert_eq!(got, want, "round {round}: {ray:?}");
            }
        }
        assert!(met > 10000, "only {met} rays met");
    }
}
