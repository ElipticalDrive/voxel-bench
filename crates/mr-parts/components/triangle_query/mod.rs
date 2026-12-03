//! Rays against every triangle of a mesh, brute force (Möller and Trumbore: the ray's
//! barycentric coordinates in each triangle, edges included, decided before any division), the nearest
//! kept by the computed t, of equal ones the first listed (so of triangles met at one distance
//! any, as t rounds). A hit names the cell just behind its point along the ray (how far, the knob
//! `behind`), and where asked the triangle's orientation as the edge type of triangles states it. The triangles are kept as the node's state, given to the
//! device as words.
use crate::edges::{
    ray_query::{self, Hit, Orient, RayQuery},
    triangles::{self, Triangle},
};
use mr_core::{Access, Component, Domain, DynNode, Element, FnDecl, Io, KnobDecl, Out, Ray, Read, Write};

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The triangles, and how far past a hit the point naming its cell is taken.
pub struct Mesh(triangles::Value, f32);

impl<O: Orient> RayQuery<O> for Mesh {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>> {
        let (o, d) = (ray.origin, ray.dir);
        // The nearest so far: t, the triangle, the determinant's sign.
        let mut best: Option<(f32, &Triangle, bool)> = None;
        for tri in self.0.iter() {
            let [a, b, c] = tri.corners;
            let (e1, e2) = (sub(b, a), sub(c, a));
            let p = cross(d, e2);
            let det = dot(e1, p);
            if det == 0.0 {
                continue;
            }
            let inv = 1.0 / det;
            let s = sub(o, a);
            // Inside by the coordinates times the determinant (no division's rounding), its sign
            // taken off.
            let side = det.signum();
            let u = dot(s, p) * side;
            if !(0.0..=det.abs()).contains(&u) {
                continue;
            }
            let q = cross(s, e1);
            let v = dot(d, q) * side;
            if v < 0.0 || u + v > det.abs() {
                continue;
            }
            let t = dot(e2, q) * inv;
            if !(t >= 0.0 && t <= tmax) || best.is_some_and(|(b, ..)| b <= t) {
                continue;
            }
            best = Some((t, tri, det > 0.0));
        }
        best.map(|(t, tri, facing)| {
            Hit::new(t, ray_query::cell_behind(ray, t, self.1), tri.material, || {
                let [a, b, c] = tri.corners;
                triangles::orientation32(cross(sub(b, a), sub(c, a)), facing)
            })
        })
    }
}

/// The same in WGSL. Binding 0: the triangles, ten words each (their stored form).
const WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.tris: array<u32>;

fn $self.corner(k: u32, c: u32) -> vec3<f32> {
    let w = 10u * k + 3u * c;
    return vec3<f32>(bitcast<f32>($self.tris[w]), bitcast<f32>($self.tris[w + 1u]), bitcast<f32>($self.tris[w + 2u]));
}

fn $self.cross(a: vec3<f32>, b: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x);
}

fn $self.dot(a: vec3<f32>, b: vec3<f32>) -> f32 {
    return a.x * b.x + a.y * b.y + a.z * b.z;
}

// The edge type's cell of a hit (ray_query::cell_behind): the point the knob `behind` past it.
fn $self.cell_behind(ray: Ray, t: f32) -> vec3<i32> {
    let d = ray.dir;
    let s = f32($knob.behind) / sqrt(d.x * d.x + d.y * d.y + d.z * d.z);
    return vec3<i32>(floor(ray.origin + d * t + d * s));
}

$holds query.orientation
fn $self.query.cast(ray: Ray, tmax: f32) -> HitN {
$else
fn $self.query.cast(ray: Ray, tmax: f32) -> Hit {
$end
    var best = -1;
    var bt = 0.0;
    var facing = false;
    let o = ray.origin;
    let d = ray.dir;
    let count = $len.0 / 10u;
    for (var k = 0u; k < count; k++) {
        let a = $self.corner(k, 0u);
        let e1 = $self.corner(k, 1u) - a;
        let e2 = $self.corner(k, 2u) - a;
        let p = $self.cross(d, e2);
        let det = $self.dot(e1, p);
        if (det == 0.0) { continue; }
        let inv = 1.0 / det;
        let s = o - a;
        let side = select(-1.0, 1.0, det > 0.0);
        let u = $self.dot(s, p) * side;
        if (u < 0.0 || u > abs(det)) { continue; }
        let q = $self.cross(s, e1);
        let v = $self.dot(d, q) * side;
        if (v < 0.0 || u + v > abs(det)) { continue; }
        let t = $self.dot(e2, q) * inv;
        if (!(t >= 0.0 && t <= tmax) || (best >= 0 && bt <= t)) { continue; }
        best = i32(k);
        bt = t;
        facing = det > 0.0;
    }
$holds query.orientation
    var miss: HitN;
$else
    var miss: Hit;
$end
    if (best < 0) { return miss; }
    let k = u32(best);
    let cell = $self.cell_behind(ray, bt);
    let material = $self.tris[10u * k + 9u];
$holds query.orientation
    let a = $self.corner(k, 0u);
    let n = $self.cross($self.corner(k, 1u) - a, $self.corner(k, 2u) - a);
    let m = n / select(-sqrt(n.x * n.x + n.y * n.y + n.z * n.z), sqrt(n.x * n.x + n.y * n.y + n.z * n.z), facing);
    return HitN(bt, cell.x, cell.y, cell.z, m.x, m.y, m.z, material);
$else
    return Hit(bt, cell.x, cell.y, cell.z, material);
$end
}

";

/// Its query, for scalar code built together and its node's own `call` alike: the triangles
/// it was given last.
#[inline]
pub fn query(node: &Node) -> Mesh {
    Mesh(node.tris.clone(), node.behind)
}

#[derive(Default)]
pub struct Node {
    tris: triangles::Value,
    /// How many times the triangles changed.
    version: u64,
    /// Whether its query's hits hold the orientation.
    oriented: bool,
    /// How far past a hit the point naming its cell is taken.
    behind: f32,
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            let tris: &triangles::Value = io.input(0);
            if **tris != *self.tris {
                self.tris = tris.clone();
                self.version += 1;
            }
        } else {
            ray_query::put(io, 0, self.oriented, query(self));
        }
    }
    fn words_version(&self) -> u64 {
        self.version
    }
    fn words(&self) -> Vec<Vec<u32>> {
        let mut out = vec![];
        for t in self.tris.iter() {
            Triangle::write(t, &mut out);
        }
        vec![out]
    }
    fn takes_words(&self) -> bool {
        true
    }
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        self.tris = words[0].as_chunks::<{ Triangle::WORDS }>().0.iter().map(|w| Triangle::read(w)).collect::<Vec<_>>().into();
        self.version += 1;
    }
}

pub fn component() -> Component {
    Component {
        doc: "The nearest of a mesh's triangles along the ray, every triangle tried.",
        inputs: vec![triangles::port("triangles")],
        outputs: vec![ray_query::port("query")],
        knobs: vec![KnobDecl {
            name: "behind",
            default: ray_query::BEHIND as f64,
            doc: "how far past a hit along the ray, in units of length, the point naming its cell is taken",
            modes: &[],
        }],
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
                apis: vec!["scalar", "wgsl"],
            },
        ],
        new: mr_core::node_maker(|k| Box::new(Node { oriented: k.output_holds(0, ray_query::ORIENTATION), behind: k.get("behind") as f32, ..Node::default() })),
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{query}"))],
        meta: &[("is", "technique")],
        known: mr_core::known_maker(mr_core::known::none),
        cases: mr_core::Cases {
            decides: vec![],
            rank: None,
            // Of triangles met at one distance the one whose computed t rounds lower is hit (of
            // equal ones the first listed).
            keeps: [("edge", "closed"), ("overlap", "any"), ("plane", "miss")].map(|(case, mode)| mr_core::Keeps { case, mode, apis: &[] }).to_vec(),
        },
    }
}
