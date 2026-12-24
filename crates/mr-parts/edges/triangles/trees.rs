//! The trees a ray walks over a mesh's triangles ([`crate::tree_mesh`]), by family: the
//! triangles as the items a walk meets ([`Items`]), and per family of trees (one node layout
//! and walk) its walk in WGSL and its query for scalar code, as [`Family`] a component built by
//! the shared body is given.
use super::{Triangle, Value, meet::meet};
use crate::tree_mesh::{Corners, Items, Mesh, Node};
use crate::{box_tree, kd_tree};
use mr_core::Element;

/// A family's code: its walk in WGSL, and the path of its scalar query.
pub type Family = (&'static str, &'static str);

impl Items for Value {
    const LOSS: mr_core::Loss = super::LOSS;
    fn corners(&self) -> Vec<Corners> {
        self.iter().map(|t| t.corners).collect()
    }
    fn meet(&self, i: u32, o: [f32; 3], d: [f32; 3], tmax: f32) -> Option<(f32, bool)> {
        meet(&self[i as usize], o, d, tmax)
    }
    fn input(io: &mr_core::Io, i: usize) -> Self {
        super::input(io, i)
    }
    fn material(&self, i: u32) -> u16 {
        self[i as usize].material
    }
    fn orientation(&self, i: u32, facing: bool) -> [f32; 3] {
        self[i as usize].orientation(facing)
    }
    fn weights(&self, i: u32, o: [f32; 3], d: [f32; 3]) -> ([f32; 2], u32) {
        (super::weights(self[i as usize].corners, o, d), i + 1)
    }
    fn same(&self, other: &Self) -> bool {
        let bits = |t: &Triangle| (t.corners.map(|c| c.map(f32::to_bits)), t.material);
        self.len() == other.len() && self.iter().zip(other.iter()).all(|(a, b)| bits(a) == bits(b))
    }
    fn words(&self) -> Vec<u32> {
        let mut words = vec![];
        for t in self.iter() {
            Triangle::write(t, &mut words);
        }
        words
    }
    fn read(words: &[u32]) -> Self {
        let tris = words.as_chunks::<{ <Triangle>::WORDS }>().0.iter().map(|w| <Triangle>::read(w));
        tris.collect::<Vec<_>>().into()
    }
    /// Up to 60 triangles on a coarse grid (shared edges, corners in planes), some listed twice.
    #[cfg(test)]
    fn random(r: &mut dyn FnMut(u32) -> u32) -> Self {
        let point = |r: &mut dyn FnMut(u32) -> u32| [0, 1, 2].map(|_| r(17) as f32 * 0.5 - 4.0);
        let mut tris: Vec<Triangle> = (0..r(60) + 1)
            .map(|_| {
                let corners = [point(r), point(r), point(r)];
                Triangle { corners, material: 1 + r(5) as u16, parts: crate::edges::triangles::none() }
            })
            .collect();
        for _ in 0..r(4) {
            let k = r(tris.len() as u32) as usize;
            tris.push(Triangle { material: 9, ..tris[k] });
        }
        tris.into()
    }
}

/// The scalar query of the family of bounding volume hierarchies.
pub mod box_family {
    use super::{Mesh, Node, Value, box_tree::Tree};

    /// The query of a node over a bounding volume hierarchy, its element function.
    #[inline]
    pub fn query(node: &Node<Value, Tree>) -> Mesh<Value, Tree> {
        node.query()
    }
}

/// The scalar query of the family of kd-trees.
pub mod kd_family {
    use super::{Mesh, Node, Value, kd_tree::Tree};

    /// The query of a node over a kd-tree, its element function.
    #[inline]
    pub fn query(node: &Node<Value, Tree>) -> Mesh<Value, Tree> {
        node.query()
    }
}

/// The family of bounding volume hierarchies ([`box_tree`]).
pub(crate) const BOX_TREE: Family = (BOX_WGSL, concat!(module_path!(), "::box_family::{query}"));

/// The family of kd-trees ([`kd_tree`]).
pub(crate) const KD_TREE: Family = (KD_WGSL, concat!(module_path!(), "::kd_family::{query}"));

/// The same in WGSL. Bindings: 0 the triangles, ten words each (their stored form); 1 the
/// tree's nodes, eight words each (`lo`, `hi`, `first`, `count`, as
/// [`crate::box_tree::Tree::node_words`]);
/// 2 the triangles' indices in the leaves' order.
const BOX_WGSL: &str = concat!(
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
",
    crate::box_tree::enters_wgsl!(),
    "
fn $self.query.cast(ray: Ray, tmax: f32) -> $type.query {
    let o = ray.origin;
    let d = ray.dir;
    var best = -1;
    var bt = 0.0;
    var facing = false;
    var limit = tmax;
    var stack: array<u32, 64>;
    stack[0] = 0u;
    var top = 1u;
    while (top > 0u) {
        top -= 1u;
        let n = stack[top];
        if (!$self.enters(n, o, d, limit)) { continue; }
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

/// The same in WGSL. Bindings: 0 the triangles, ten words each (their stored form); 1 the
/// tree's nodes, four words each (`s`, `axis`, `first`, `count`, as
/// [`crate::kd_tree::Tree::node_words`]);
/// 2 the triangles' indices in the leaves' order; 3 the root's box (six words).
const KD_WGSL: &str = concat!(
    "
@group(0) @binding($bind.0) var<storage, read_write> $self.tris: array<u32>;
@group(0) @binding($bind.1) var<storage, read_write> $self.nodes: array<u32>;
@group(0) @binding($bind.2) var<storage, read_write> $self.order: array<u32>;
@group(0) @binding($bind.3) var<storage, read_write> $self.root: array<u32>;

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
    var limit = tmax;
    let rlo = vec3<f32>(bitcast<f32>($self.root[0]), bitcast<f32>($self.root[1]), bitcast<f32>($self.root[2]));
    let rhi = vec3<f32>(bitcast<f32>($self.root[3]), bitcast<f32>($self.root[4]), bitcast<f32>($self.root[5]));
    var t0 = 0.0;
    var t1 = limit * (1.0 + 1.0 / 65536.0) + 1.1754944e-38;
    var inside = true;
    for (var a = 0u; a < 3u; a++) {
        if (d[a] == 0.0) {
            if (o[a] < rlo[a] || o[a] > rhi[a]) { inside = false; }
            continue;
        }
        let a1 = (rlo[a] - o[a]) / d[a];
        let a2 = (rhi[a] - o[a]) / d[a];
        t0 = max(t0, min(a1, a2));
        t1 = min(t1, max(a1, a2));
    }
    // Each entry: the node (as a float), tmin, tmax.
    var stack: array<vec3<f32>, 32>;
    stack[0] = vec3<f32>(0.0, t0, t1);
    var top = 1u;
    if (!inside || t0 > t1) { top = 0u; }
    while (top > 0u) {
        top -= 1u;
        let e = stack[top];
        let n = u32(e.x);
        let tmin = e.y;
        let tfar = e.z;
        if (tmin > limit * (1.0 + 1.0 / 65536.0) + 1.1754944e-38) { continue; }
        let first = $self.nodes[4u * n + 2u];
        let count = $self.nodes[4u * n + 3u];
        if (count != 0xFFFFFFFFu) {
            for (var j = first; j < first + count; j++) {
                let k = $self.order[j];
                let m = $self.meet(k, o, d, tmax);
                if (triangle_offer(k, m, &best, &bt, &facing)) { limit = min(limit, bt); }
            }
            continue;
        }
        let s = bitcast<f32>($self.nodes[4u * n]);
        let a = $self.nodes[4u * n + 1u];
        var near = first;
        var far = first + 1u;
        var do_near = true;
        var do_far = true;
        var ts_lo = -FAR;
        var ts_hi = FAR;
        if (d[a] == 0.0) {
            do_near = o[a] <= s;
            do_far = o[a] >= s;
        } else {
            let ts = (s - o[a]) / d[a];
            let mg = abs(ts) * (1.0 / 16384.0) + 1.1754944e-38;
            ts_lo = ts - mg;
            ts_hi = ts + mg;
            if (d[a] < 0.0) {
                near = first + 1u;
                far = first;
            }
            if (ts_lo > tfar) {
                do_far = false;
            } else if (ts_hi < tmin) {
                do_near = false;
            }
        }
        if (do_far) {
            stack[top] = vec3<f32>(f32(far), max(ts_lo, tmin), tfar);
            top += 1u;
        }
        if (do_near) {
            stack[top] = vec3<f32>(f32(near), tmin, min(ts_hi, tfar));
            top += 1u;
        }
    }
    var miss: $type.query;
    if (best < 0) { return miss; }
    return $self.hit(u32(best), ray, bt, facing, f32($knob.behind));
}
"
);

/// A triangle of material 1 in the plane z = 0 over (0.5, 0.5), listed again with material 9.
#[cfg(test)]
pub(crate) fn listed_twice() -> Value {
    let corners = [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 2.0, 0.0]];
    [1, 9].map(|material| Triangle { corners, material, parts: super::none() }).to_vec().into()
}
