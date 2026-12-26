//! The query over triangles through a bounding volume hierarchy ([`box_tree`]), the one body of
//! every component whose rule builds one: over the mesh in place or, given instances, over its
//! copies in two levels, a tree over the copies' boxes and in each copy reached the mesh's own
//! tree, each node's box placed in the world as the walk comes to it ([`instances::placed_box`]).
//! The triangles met are the placed ones a list of the copies holds, so whatever a triangle query
//! decides (edges, ties, the side met, weights) is decided by the same code as there; no placing
//! is inverted, so a copy of no extent along an axis is one like any other. Moving a copy builds
//! the tree over the copies alone.
use std::sync::Arc;

use crate::box_tree::{self, Tree};
use crate::edges::{
    instances::{self, Instance},
    ray_query::{self, Finds, Hit, Members, trees},
    triangles::{self, Triangle, Value},
};
use crate::tree_mesh::{self, Items, Meets, Mesh, Nearest, Rule, never_empty};
use mr_core::{Component, DynNode, Element, Io, Ray};

/// The copies of a mesh: where each stands, and the tree over their boxes.
#[derive(Clone)]
struct Copies {
    list: instances::Value,
    tree: Arc<Tree>,
}

impl Copies {
    /// Those `list` places of the mesh `tree` is over, a copy's box its root's placed.
    fn of(list: instances::Value, tree: &Tree) -> Copies {
        let root = tree.nodes[0];
        let boxes: Vec<_> = list.iter().map(|i| instances::placed_box(i, root.lo, root.hi).into()).collect();
        Copies { list, tree: Arc::new(box_tree::build(&boxes)) }
    }
}

/// The triangles of a mesh's copies, by the index a list of them gives each
/// ([`instances::each`]), placed as they are met.
struct Placed<'a> {
    mesh: &'a [Triangle],
    list: &'a [Instance],
}

impl Placed<'_> {
    #[inline]
    fn at(&self, i: u32) -> Triangle {
        let (i, n) = (i as usize, self.mesh.len());
        self.mesh[i % n].moved(|p| instances::placed(&self.list[i / n], p))
    }
}

impl Meets for Placed<'_> {
    fn meet(&self, i: u32, o: [f32; 3], d: [f32; 3], tmax: f32) -> Option<(f32, bool)> {
        triangles::meet::meet(&self.at(i), o, d, tmax)
    }
    fn material(&self, i: u32) -> u16 {
        self.mesh[i as usize % self.mesh.len()].material
    }
    fn orientation(&self, i: u32, facing: bool) -> [f32; 3] {
        self.at(i).orientation(facing)
    }
    fn weights(&self, i: u32, o: [f32; 3], d: [f32; 3]) -> ([f32; 2], u32) {
        (triangles::weights(self.at(i).corners, o, d), i + 1)
    }
}

/// The mesh and its tree, and its copies (none given: the mesh once, in place).
pub struct Query {
    mesh: Mesh<Value, Tree>,
    copies: Option<Copies>,
}

/// The nearest triangle of `mesh`'s `copies` along the ray before `tmax`: the copies' tree walked
/// and, in each copy reached, the mesh's, its boxes placed.
fn nearest(mesh: &Mesh<Value, Tree>, copies: &Copies, placed: &Placed, ray: &Ray, tmax: f32) -> Option<(f32, u32, bool)> {
    let (o, d, n) = (ray.origin, ray.dir, placed.mesh.len() as u32);
    let mut best = Nearest::default();
    copies.tree.walk(o, d, tmax, |c| {
        let by = &placed.list[c as usize];
        let bounds = |b: &box_tree::Bound| instances::placed_box(by, b.lo, b.hi);
        mesh.tree.walk_as(bounds, o, d, tmax.min(best.t()), |k| best.offer(placed, c * n + k, o, d, tmax));
        best.t()
    });
    best.0
}

impl Finds for Query {
    fn find<O: Members>(&self, ray: &Ray, tmax: f32, none: O) -> Option<Hit<O>> {
        let Some(copies) = &self.copies else { return self.mesh.find(ray, tmax, none) };
        let placed = Placed { mesh: &self.mesh.items, list: &copies.list };
        trees::hit(&placed, ray, self.mesh.behind, nearest(&self.mesh, copies, &placed, ray, tmax), none).map(trees::thin)
    }
}

/// The node's state: the mesh and its tree, its copies and the tree over them.
pub struct Node {
    mesh: tree_mesh::Node<Value, Tree>,
    copies: Option<Copies>,
    /// How many times the mesh or the copies changed, and which of those times the mesh last did.
    version: u64,
    meshed: u64,
}

impl Node {
    fn new(rule: fn(&[tree_mesh::Corners], &mr_core::Knobs) -> Tree, k: &mr_core::Knobs) -> Node {
        Node { mesh: trees::node(rule, k), copies: None, version: 0, meshed: 0 }
    }

    /// Takes the mesh and its instances, a tree built anew only over what changed: the mesh's
    /// over the mesh, the copies' over either.
    fn update(&mut self, mesh: &Value, list: Option<&instances::Value>) {
        let was = self.mesh.version;
        self.mesh.update(mesh);
        let same = match (&self.copies, list) {
            (Some(c), Some(l)) => instances::same(&c.list, l),
            (None, None) => true,
            _ => false,
        };
        let meshed = self.mesh.version != was;
        if !same || meshed {
            self.place(list.cloned(), meshed);
        }
    }

    /// Takes the instances of the mesh held (`meshed`: held anew), the tree over the copies built
    /// anew. Refuses more triangles than the walk's signed indices name.
    fn place(&mut self, list: Option<instances::Value>, meshed: bool) {
        if let Some(why) = list.as_ref().and_then(|l| instances::unnamed(l.len(), self.mesh.items().len(), 1 << 31)) {
            mr_core::refuse(why);
        }
        self.copies = list.map(|l| Copies::of(l, self.mesh.tree()));
        self.version += 1;
        if meshed {
            self.meshed = self.version;
        }
    }

    /// The words of the copies' bindings, after the mesh's.
    fn copies_words(&self) -> Vec<Vec<u32>> {
        let Some(c) = &self.copies else {
            // No copies' tree has so few words: a node of it is eight.
            return vec![never_empty(&[]); 3];
        };
        let mut list = vec![];
        c.list.iter().for_each(|i| i.write(&mut list));
        std::iter::once(never_empty(&list)).chain(tree_mesh::Walk::words(&*c.tree)).collect()
    }
}

impl DynNode for Node {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            self.update(&triangles::input(io, 0), io.input_if::<instances::Value>(1));
        } else {
            ray_query::put(io, 0, query(self));
        }
    }
    fn words_version(&self) -> u64 {
        self.version
    }
    fn words(&self) -> Vec<Vec<u32>> {
        let mut words = self.mesh.words();
        words.extend(self.copies_words());
        words
    }
    /// The mesh's only where it changed: a copy moved, they are not made again.
    fn words_since(&self, since: u64) -> Vec<Option<Vec<u32>>> {
        if since < self.meshed {
            return self.words().into_iter().map(Some).collect();
        }
        const MESH: usize = 3;
        [const { None }; MESH].into_iter().chain(self.copies_words().into_iter().map(Some)).collect()
    }
    fn takes_words(&self) -> bool {
        true
    }
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        self.mesh.take(Items::read(&words[0]));
        let list = || Arc::new(words[3].as_chunks::<{ Instance::WORDS }>().0.iter().map(|w| Instance::read(w)).collect());
        self.place((words[4].len() > 1).then(list), true);
    }
}

/// Its query, the element function of scalar code built together.
#[inline]
pub fn query(node: &Node) -> Query {
    Query { mesh: node.mesh.query(), copies: node.copies.clone() }
}

/// The rounding of a query over a mesh's copies, as [`triangles::LOSS`]: more than in place, a copy
/// being up to four times as large. The largest seen, on a copy four times as large met 0.00005 cells
/// from the ray's start, is 0.0000001 cells, a rounding step of the coordinates it is worked from:
/// many of so short a distance's own, and the more the shorter it is, without limit. The triangles of a copy of no extent along an axis lie in one plane to
/// within the rounding of their corners, so there rounding decides which of them is nearest.
const LOSS: mr_core::Loss = mr_core::Loss::Rounding(&[("cpu", 27137), ("gpu", 33608)]);

/// The component `doc` whose tree over the mesh `rule` builds.
pub fn component(doc: &'static str, rule: Rule<Tree>) -> Component {
    let inputs = vec![triangles::port("triangles"), instances::port("instances").optional()];
    let build = rule.build;
    let scalar = concat!(module_path!(), "::{query}");
    trees::declared(doc, inputs, (WGSL, scalar), rule.knobs, LOSS, move |k| Box::new(Node::new(build, k)))
}

/// The same in WGSL. Bindings: 0 the triangles, ten words each (their stored form); 1 the
/// mesh's tree's nodes, eight words each (`lo`, `hi`, `first`, `count`, as
/// [`crate::box_tree::Tree::node_words`]); 2 the triangles' indices in the leaves' order; 3 the
/// instances, twelve words each (their stored form); 4 and 5 the tree over the copies, as 1 and 2
/// (without instances 3 to 5 hold a word each, read by nothing). A triangle is named by the
/// index a list of the copies gives it, its copy's first plus its own.
const WGSL: &str = concat!(
    "
@group(0) @binding($bind.0) var<storage, read_write> $self.tris: array<u32>;
@group(0) @binding($bind.1) var<storage, read_write> $self.nodes: array<u32>;
@group(0) @binding($bind.2) var<storage, read_write> $self.order: array<u32>;
@group(0) @binding($bind.3) var<storage, read_write> $self.copies: array<u32>;
@group(0) @binding($bind.4) var<storage, read_write> $self.top_nodes: array<u32>;
@group(0) @binding($bind.5) var<storage, read_write> $self.top_order: array<u32>;

",
    crate::edges::instances::placing_wgsl!(),
    "
// How many triangles the mesh has.
fn $self.each() -> u32 {
    return $len.0 / 10u;
}

// Which of the mesh's triangles triangle k is.
fn $self.own(k: u32) -> u32 {
    if ($bound.instances) { return k % $self.each(); }
    return k;
}

// Corner c of triangle k, placed where there are instances.
fn $self.corner(k: u32, c: u32) -> vec3<f32> {
    let p = $self.mesh_corner($self.own(k), c);
    if ($bound.instances) { return $self.placed(k / $self.each(), p); }
    return p;
}

",
    crate::edges::triangles::corner_wgsl!("mesh_corner"),
    "
",
    crate::edges::triangles::meet_wgsl!(),
    "
",
    crate::edges::triangles::hit_wgsl!("$self.own(k)"),
    "
",
    crate::box_tree::enters_wgsl!("enters_top", "top_nodes"),
    "
// Whether the ray passes through node n's box within [0, limit], in copy `copy` where there are
// instances.
fn $self.enters(n: u32, copy: u32, o: vec3<f32>, d: vec3<f32>, limit: f32) -> bool {
",
    crate::box_tree::node_box_wgsl!("nodes"),
    "    if ($bound.instances) {
        let b = $self.placed_box(copy, lo, hi);
        return ray_query_box_enter(b[0], b[1], o, d, limit) >= 0.0;
    }
    return ray_query_box_enter(lo, hi, o, d, limit) >= 0.0;
}

// The mesh's tree walked, in copy `copy` where there are instances: the nearest triangle so far,
// of index best at bt (none: best below 0), taken on.
fn $self.walk(copy: u32, o: vec3<f32>, d: vec3<f32>, tmax: f32, best: ptr<function, i32>, bt: ptr<function, f32>,
    facing: ptr<function, bool>) {
    var limit = tmax;
    if (*best >= 0) { limit = min(limit, *bt); }
    let before = copy * $self.each();
    var stack: array<u32, 64>;
    stack[0] = 0u;
    var top = 1u;
    while (top > 0u) {
        top -= 1u;
        let n = stack[top];
        if (!$self.enters(n, copy, o, d, limit)) { continue; }
        let first = $self.nodes[8u * n + 6u];
        let count = $self.nodes[8u * n + 7u];
        if (count == 0xFFFFFFFFu) {
            stack[top] = first;
            stack[top + 1u] = first + 1u;
            top += 2u;
            continue;
        }
        for (var j = first; j < first + count; j++) {
            let k = before + $self.order[j];
            let m = $self.meet(k, o, d, tmax);
            if (triangle_offer(k, m, best, bt, facing)) { limit = min(limit, *bt); }
        }
    }
}

// The tree over the copies walked, and the mesh's in each copy reached.
fn $self.walk_copies(o: vec3<f32>, d: vec3<f32>, tmax: f32, best: ptr<function, i32>, bt: ptr<function, f32>,
    facing: ptr<function, bool>) {
    var limit = tmax;
    var stack: array<u32, 64>;
    stack[0] = 0u;
    var top = 1u;
    while (top > 0u) {
        top -= 1u;
        let n = stack[top];
        if (!$self.enters_top(n, o, d, limit)) { continue; }
        let first = $self.top_nodes[8u * n + 6u];
        let count = $self.top_nodes[8u * n + 7u];
        if (count == 0xFFFFFFFFu) {
            stack[top] = first;
            stack[top + 1u] = first + 1u;
            top += 2u;
            continue;
        }
        for (var j = first; j < first + count; j++) {
            $self.walk($self.top_order[j], o, d, tmax, best, bt, facing);
            if (*best >= 0) { limit = min(limit, *bt); }
        }
    }
}

fn $self.query.cast(ray: Ray, tmax: f32) -> $type.query {
    var best = -1;
    var bt = 0.0;
    var facing = false;
    if ($bound.instances) {
        $self.walk_copies(ray.origin, ray.dir, tmax, &best, &bt, &facing);
    } else {
        $self.walk(0u, ray.origin, ray.dir, tmax, &best, &bt, &facing);
    }
    var miss: $type.query;
    if (best < 0) { return miss; }
    return $self.hit(u32(best), ray, bt, facing, f32($knob.behind));
}
"
);

/// Through the trees `rule` builds the query answers as trying every triangle in turn does: over
/// random meshes in place ([`trees::answers_as_every_item_tried`]), and over random copies of
/// them against the list of the copies: moved, turned, mirrored, of no extent along an axis, on
/// each other, or none.
#[cfg(test)]
pub(crate) fn answers_as_every_triangle_tried(rule: fn() -> Rule<Tree>) {
    use ray_query::{BEHIND, Full, RayQuery, Set};
    trees::answers_as_every_item_tried::<Value, _>(rule());
    let knobs = trees::defaults(&component("", rule()));
    let mut s = 29u64;
    let (mut met, mut flat) = (0, 0);
    for round in 0..300 {
        let mut r = |m: u32| mr_seeded::next(&mut s) % m;
        let mesh = <Value as Items>::random(&mut r);
        let list: instances::Value = Arc::new(random_copies(&mut r));
        flat += list.iter().filter(|i| i.m.iter().all(|row| row[0] == 0.0)).count();
        let listed: Value = instances::each(&mesh, Some(&list), |i, t| t.moved(|p| instances::placed(i, p))).collect::<Vec<_>>().into();
        let mut node = Node::new(rule().build, &knobs);
        node.update(&mesh, Some(&list));
        let q = query(&node);
        // The state carried as words answers alike.
        let mut carried = Node::new(rule().build, &knobs);
        carried.take_words(node.words());
        let carried = query(&carried);
        for _ in 0..200 {
            let Some(ray) = trees::random_ray(&mut r) else { continue };
            let got: Option<Hit<Full>> = q.cast(&ray, 1000.0);
            let want: Option<Hit<Full>> = trees::every_item_tried(&listed, listed.len(), &ray, 1000.0, BEHIND, Full::NONE).map(trees::thin);
            met += want.is_some() as u32;
            assert_eq!(got, want, "round {round}, ray {ray:?}, {list:?}");
            assert_eq!(carried.cast(&ray, 1000.0), want, "round {round}, ray {ray:?}, carried as words");
        }
    }
    assert!(met > 5000 && flat > 50, "only {met} rays met, {flat} copies of no extent");
}

/// Up to six copies on a coarse grid (so corners and edges of placed triangles lie on rays), one
/// list in eight empty.
#[cfg(test)]
fn random_copies(r: &mut dyn FnMut(u32) -> u32) -> Vec<Instance> {
    if r(8) == 0 {
        return vec![];
    }
    let mut list: Vec<Instance> = vec![];
    for _ in 0..1 + r(6) {
        let mut one = Instance::IDENTITY;
        (0..3).for_each(|a| one.m[a][3] = r(17) as f32 * 0.5 - 4.0);
        match r(6) {
            // Shifted alone; mirrored; any map; one of no extent along x; one listed again.
            0 => {}
            1 => one.m[0][0] = -1.0,
            2 | 3 => (0..9).for_each(|k| one.m[k / 3][k % 3] = r(9) as f32 * 0.25 - 1.0),
            4 => (0..3).for_each(|a| one.m[a][0] = 0.0),
            _ => one = list.last().copied().unwrap_or(one),
        }
        list.push(one);
    }
    list
}

/// A copy moved, the mesh's tree is the one there was and its words are not given again; the mesh
/// changed, all are.
#[cfg(test)]
#[test]
fn a_copy_moved_leaves_the_mesh_as_it_was() {
    let rule = || Rule { knobs: vec![], build: |c, _| box_tree::build(&tree_mesh::boxes(c)) };
    let mut node = Node::new(rule().build, &trees::defaults(&component("", rule())));
    let mut s = 5u64;
    let mut r = |m: u32| mr_seeded::next(&mut s) % m;
    let mesh = <Value as Items>::random(&mut r);
    let mut moved = [random_copies(&mut r), vec![Instance::IDENTITY]].concat();
    node.update(&mesh, Some(&Arc::new(moved.clone())));
    let (tree, at) = (node.mesh.query().tree, node.words_version());
    // The same again, in a list of its own: nothing changed.
    node.update(&mesh.iter().copied().collect::<Vec<_>>().into(), Some(&Arc::new(moved.clone())));
    assert_eq!(node.words_version(), at);
    moved[0].m[1][3] += 1.0;
    node.update(&mesh, Some(&Arc::new(moved.clone())));
    assert!(Arc::ptr_eq(&tree, &node.mesh.query().tree), "the mesh's tree was built again");
    assert_ne!(node.words_version(), at);
    let (since, all) = (node.words_since(at), node.words());
    assert_eq!(since.iter().map(Option::is_some).collect::<Vec<_>>(), [false, false, false, true, true, true]);
    assert!(since.iter().zip(&all).all(|(s, a)| s.as_ref().is_none_or(|s| s == a)) && since.len() == all.len());
    let more: Value = [&mesh[..], &mesh[..1]].concat().into();
    node.update(&more, Some(&Arc::new(moved)));
    assert_eq!(node.words_since(at), node.words().into_iter().map(Some).collect::<Vec<_>>());
}
