//! A tree over items a ray meets by index, written once for every tree and every rule building
//! it: the tree is built by the component's [`Rule`] whenever the items change and walked per
//! ray, parts the ray does not reach before the nearest hit so far passed by; each item a leaf
//! holds is met by the items' own [`Items::meet`], the nearest kept by the computed t, of equal
//! ones the first listed, so it answers as trying every item does. The items, the tree's nodes
//! and the leaves' order are kept as the node's state, given to the device as words. The items
//! (their kind's edge type) implement [`Items`], a tree's family its [`Walk`]; the query made of
//! it, the node's calls and the component are the query's edge type's.
use std::sync::Arc;

use mr_core::Knobs;

/// The corners of an item, as a rule is given them.
pub(crate) type Corners = [[f32; 3]; 3];

/// Items a ray meets, by index.
pub trait Meets {
    /// Where a ray from `o` along `d` meets item `i` before `tmax`, and the side met.
    fn meet(&self, i: u32, o: [f32; 3], d: [f32; 3], tmax: f32) -> Option<(f32, bool)>;
    fn material(&self, i: u32) -> u16;
    /// The orientation of item `i`, met on the side `facing`.
    fn orientation(&self, i: u32, facing: bool) -> [f32; 3];
    /// What a hit on item `i` along the ray from `o` along `d` holds of the place met in it
    /// ([`crate::edges::ray_query::Weights`]): the weights of its corners and its id (its index
    /// plus one).
    fn weights(&self, i: u32, o: [f32; 3], d: [f32; 3]) -> ([f32; 2], u32);
}

/// Items a node holds, a tree built over them.
pub trait Items: Meets + Clone + Default + Send + Sync + 'static {
    /// What a query meeting them loses against the references of its type ([`mr_core::Loss`]).
    const LOSS: mr_core::Loss;
    fn corners(&self) -> Vec<Corners>;
    /// The items on input `i` of `io` (the type's own reading of it, where a value may hold
    /// parts the query does not read).
    fn input(io: &mr_core::Io, i: usize) -> Self {
        io.input::<Self>(i).clone()
    }
    /// Whether they are `other` word for word (-0 is not 0, a NaN is itself): what is made of
    /// the one is then made of the other.
    fn same(&self, other: &Self) -> bool;
    /// Their stored form, and back.
    fn words(&self) -> Vec<u32>;
    fn read(words: &[u32]) -> Self;
    /// Random items for the tests, `r(m)` a random number below `m`.
    #[cfg(test)]
    fn random(r: &mut dyn FnMut(u32) -> u32) -> Self;
}

/// A tree a ray walks over the items' indices.
pub trait Walk: Default + Send + Sync + 'static {
    /// Calls `visit` with each item a ray from `o` along `d` may meet before `tmax` and the
    /// distance up to which a hit on it counts there (infinity: wherever it is met; a grid: up
    /// to where the ray leaves the cell listing it), parts beyond the t `visit` returns (the
    /// nearest hit so far) passed by.
    fn walk(&self, o: [f32; 3], d: [f32; 3], tmax: f32, visit: impl FnMut(u32, f32) -> f32);
    /// The words its WGSL reads after the items', one list per binding, none empty.
    fn words(&self) -> Vec<Vec<u32>>;
}

impl Walk for crate::box_tree::Tree {
    fn walk(&self, o: [f32; 3], d: [f32; 3], tmax: f32, mut visit: impl FnMut(u32, f32) -> f32) {
        crate::box_tree::Tree::walk(self, o, d, tmax, |i| visit(i, f32::INFINITY));
    }
    fn words(&self) -> Vec<Vec<u32>> {
        vec![self.node_words(), never_empty(&self.order)]
    }
}

impl Walk for crate::kd_tree::Tree {
    fn walk(&self, o: [f32; 3], d: [f32; 3], tmax: f32, mut visit: impl FnMut(u32, f32) -> f32) {
        crate::kd_tree::Tree::walk(self, o, d, tmax, |i| visit(i, f32::INFINITY));
    }
    fn words(&self) -> Vec<Vec<u32>> {
        vec![self.node_words(), never_empty(&self.order), self.root_words()]
    }
}

impl Walk for crate::grid::Grid {
    fn walk(&self, o: [f32; 3], d: [f32; 3], tmax: f32, visit: impl FnMut(u32, f32) -> f32) {
        crate::grid::Grid::walk(self, o, d, tmax, visit);
    }
    fn words(&self) -> Vec<Vec<u32>> {
        vec![self.shape_words(), self.starts.clone(), never_empty(&self.items)]
    }
}

/// A list (the leaves' order, the cells' items) as a binding, which is never empty.
pub(crate) fn never_empty(list: &[u32]) -> Vec<u32> {
    let mut words = list.to_vec();
    words.push(0);
    words
}

/// How a component builds its tree: its own knobs (after the query's), and the tree over the
/// items' corners given the knobs the node is made with.
pub struct Rule<T> {
    pub knobs: Vec<mr_core::KnobDecl>,
    pub build: fn(&[Corners], &Knobs) -> T,
}

/// The box of each item, `[lo, hi]`, for rules building over boxes.
pub fn boxes(corners: &[Corners]) -> Vec<[[f32; 3]; 2]> {
    let lo = |[a, b, c]: &Corners| [0, 1, 2].map(|k| a[k].min(b[k]).min(c[k]));
    let hi = |[a, b, c]: &Corners| [0, 1, 2].map(|k| a[k].max(b[k]).max(c[k]));
    corners.iter().map(|t| [lo(t), hi(t)]).collect()
}

/// The items, the tree over them, and how far past a hit the point naming its cell is taken.
pub struct Mesh<I, T> {
    pub items: I,
    pub tree: Arc<T>,
    pub behind: f32,
}

impl<I: Items, T: Walk> Mesh<I, T> {
    /// The nearest item a ray from `o` along `d` meets before `tmax`: t, its index, the side.
    pub fn nearest(&self, o: [f32; 3], d: [f32; 3], tmax: f32) -> Option<(f32, u32, bool)> {
        let mut best = Nearest::default();
        self.tree.walk(o, d, tmax, |i, until| best.offer(&self.items, i, o, d, tmax.min(until)));
        best.0
    }
}

/// The nearest of the items a walk offers a ray: t, the item's index, the side met; of equal t
/// the first listed, so it answers as trying every item does whatever order they are offered in.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Nearest(pub Option<(f32, u32, bool)>);

impl Nearest {
    /// Meets item `i` of `items` by a ray from `o` along `d` before `tmax`, kept if nearer than
    /// the nearest so far; the nearest t so far (infinity before any), past which a walk passes
    /// parts by.
    #[inline]
    pub fn offer<I: Meets>(&mut self, items: &I, i: u32, o: [f32; 3], d: [f32; 3], tmax: f32)
    -> f32 {
        if let Some((t, facing)) = items.meet(i, o, d, tmax)
            && self.0.is_none_or(|(bt, bi, _)| t < bt || (t == bt && i < bi))
        {
            self.0 = Some((t, i, facing));
        }
        self.t()
    }

    /// The nearest t so far, infinity before any.
    #[inline]
    pub fn t(&self) -> f32 {
        self.0.map_or(f32::INFINITY, |b| b.0)
    }
}

/// The node's state: the items it was given last and the tree over them.
pub struct Node<I, T> {
    items: I,
    tree: Arc<T>,
    /// How many times the items changed.
    pub version: u64,
    /// The parts its query's hits hold.
    pub held: u32,
    behind: f32,
    build: fn(&[Corners], &Knobs) -> T,
    /// The knobs it was made with, which its rule reads.
    knobs: Knobs,
}

impl<I: Items, T: Walk> Node<I, T> {
    pub fn new(build: fn(&[Corners], &Knobs) -> T, knobs: &Knobs, held: u32, behind: f32) -> Self {
        let (items, tree, version) = (I::default(), Arc::default(), 0);
        Node { items, tree, version, held, behind, build, knobs: knobs.clone() }
    }

    /// Takes `items`, the tree built anew if they changed (or none was built yet): what makes
    /// them may have run again and given the same.
    pub fn update(&mut self, items: &I) {
        if self.version == 0 || !items.same(&self.items) {
            self.take(items.clone());
        }
    }

    /// Takes `items`, the tree built anew.
    pub fn take(&mut self, items: I) {
        self.items = items;
        self.tree = Arc::new((self.build)(&self.items.corners(), &self.knobs));
        self.version += 1;
    }

    /// The items held.
    pub fn items(&self) -> &I {
        &self.items
    }

    /// The tree over them.
    pub fn tree(&self) -> &T {
        &self.tree
    }

    #[inline]
    pub fn query(&self) -> Mesh<I, T> {
        Mesh { items: self.items.clone(), tree: self.tree.clone(), behind: self.behind }
    }

    /// The items' words, then the tree's.
    pub fn words(&self) -> Vec<Vec<u32>> {
        let mut words = vec![self.items.words()];
        words.extend(self.tree.words());
        words
    }
}
