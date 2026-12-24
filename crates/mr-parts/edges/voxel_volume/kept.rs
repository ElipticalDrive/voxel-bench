//! What every storage kept by a batch of changes shares, written once: its node (the layout
//! shared with built code, and a count of the updates that changed it), the update over the
//! batch, the words its code holds and when they change, and its two functions' declarations.
//! A storage states only its layout ([`Layout`]): how one change applies, what it needs to
//! grow first and to finish a batch, its words, what each output gives of it and, if its code
//! updates on the GPU, how it grows and is made from its words there.
use std::{any::Any, collections::BTreeMap, sync::Arc};

use super::VoxelVolume;
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Port, Read, Write};

/// A batch of changes as a storage takes it: each cell with its new material (0: cleared). A
/// frame's changes are a set: no cell twice.
pub trait Changes: Any + Send + Sync {
    fn each(&self) -> impl Iterator<Item = ([i32; 3], u16)> + '_;
}

/// A storage's layout: the volume it answers and how a batch of changes keeps it.
pub trait Layout: VoxelVolume + Clone + Default + Send + Sync + 'static {
    /// The changes it is kept by (the value at its input).
    type By: Changes;
    /// Before a batch with a non-empty change: grows to hold every cell from `lo` to `hi`
    /// (both included), the non-empty changes' extremes, at once rather than per new extreme.
    fn reach(&mut self, lo: [i32; 3], hi: [i32; 3]) {
        let _ = (lo, hi);
    }
    /// One change applied: `cell` holds `material` (0: empty) from now on.
    fn apply(&mut self, cell: [i32; 3], material: u16);
    /// After a batch, given it: what its changes left to do (a layout made afresh from its
    /// cells, or what the batch as a whole decides: whether it fits, which parts to write
    /// again).
    fn settle(&mut self, changes: &Self::By) {
        let _ = changes;
    }
    /// The contents of its code's bindings ([`DynNode::words`]).
    fn words(&self) -> Vec<Vec<u32>>;
    /// Its code updating on the GPU: the layout grown to hold what the update needed, if it
    /// asked for more room (`read(K)`: binding K as the update left it); `false`: nothing to
    /// grow ([`DynNode::grow`]).
    fn grow(&mut self, read: &mut dyn FnMut(usize) -> Vec<u32>) -> bool {
        let _ = read;
        false
    }
    /// The bindings [`Layout::grow`] reads to decide ([`DynNode::grow_reads`]).
    fn grow_reads() -> Vec<usize> {
        vec![]
    }
    /// Its value at output `port`, a view of the layout (one output by default: the volume).
    fn give(io: &mut Io, port: usize, layout: Arc<Self>) {
        super::give(io, port, layout)
    }
    /// Whether it is made from its code's words ([`Layout::of_words`]).
    const TAKES_WORDS: bool = false;
    /// The layout its code's words say, where [`Layout::TAKES_WORDS`] ([`DynNode::take_words`]).
    fn of_words(words: Vec<Vec<u32>>) -> Self {
        let _ = words;
        unreachable!("a layout not made from its words")
    }
}

/// The bounds of a set of cells kept by the changes: per axis, the cells at each coordinate.
#[derive(Clone, Default)]
pub struct Extent([BTreeMap<i32, u32>; 3]);

impl Extent {
    /// The extent of `cells`.
    pub fn of(cells: impl Iterator<Item = [i32; 3]>) -> Self {
        let mut e = Extent::default();
        cells.for_each(|c| e.count(c, true));
        e
    }
    /// `cell` gained (`true`) or lost by the set.
    pub fn count(&mut self, cell: [i32; 3], gained: bool) {
        for (a, at) in self.0.iter_mut().enumerate() {
            let n = at.entry(cell[a]).or_insert(0);
            if gained {
                *n += 1;
            } else {
                *n -= 1;
                if *n == 0 {
                    at.remove(&cell[a]);
                }
            }
        }
    }
    /// The lowest and the highest cell (none: no cells).
    pub fn ends(&self) -> Option<([i32; 3], [i32; 3])> {
        let ends = self.0.each_ref().map(|c| c.first_key_value().zip(c.last_key_value()));
        if ends.iter().any(|e| e.is_none()) {
            return None;
        }
        let ends = ends.map(|e| e.map(|(lo, hi)| (*lo.0, *hi.0)).unwrap());
        Some((ends.map(|e| e.0), ends.map(|e| e.1)))
    }
    /// The lowest cell and the cells a side (none: zeros).
    pub fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        self.ends().map_or(([0; 3], [0; 3]), |(lo, hi)| (lo, [0, 1, 2].map(|a| hi[a] - lo[a] + 1)))
    }
}

/// A storage's node: its layout, shared with the values it gives, and a count of the updates
/// that changed it.
#[derive(Default)]
pub struct Kept<T>(Arc<T>, u64);

impl<T: Layout> Kept<T> {
    /// The node holding `layout` (one made by its knobs), no update yet.
    pub fn new(layout: T) -> Kept<T> {
        Kept(Arc::new(layout), 0)
    }
    /// Its volume, for scalar code built together and its node's own `call` alike.
    #[inline]
    pub fn volume(&self) -> Arc<T> {
        self.0.clone()
    }
    /// The layout to change; the words change with it.
    pub fn layout(&mut self) -> &mut T {
        self.1 += 1;
        Arc::make_mut(&mut self.0)
    }
    /// A batch of changes applied: grown once to hold its non-empty cells, each change
    /// applied in turn, then settled. Nothing changes for an empty batch.
    pub fn update(&mut self, changes: &T::By) {
        if changes.each().next().is_none() {
            return;
        }
        let layout = self.layout();
        let solid = changes.each().filter(|c| c.1 != 0).map(|c| (c.0, c.0));
        let extremes = solid.reduce(|a, b| ([0, 1, 2].map(|i| a.0[i].min(b.0[i])), [0, 1, 2].map(|i| a.1[i].max(b.1[i]))));
        if let Some((lo, hi)) = extremes {
            layout.reach(lo, hi);
        }
        for (cell, material) in changes.each() {
            layout.apply(cell, material);
        }
        layout.settle(changes);
    }
}

impl<T: Layout> DynNode for Kept<T> {
    fn call(&mut self, f: usize, io: &mut Io) {
        match f {
            0 => self.update(io.input(0)),
            f => T::give(io, f - 1, self.volume()),
        }
    }
    fn words_version(&self) -> u64 {
        self.1
    }
    fn words(&self) -> Vec<Vec<u32>> {
        self.0.words()
    }
    fn grow(&mut self, read: &mut dyn FnMut(usize) -> Vec<u32>) -> Option<Vec<Vec<u32>>> {
        let mut grown = (*self.0).clone();
        grown.grow(read).then(|| {
            (self.0, self.1) = (Arc::new(grown), self.1 + 1);
            self.words()
        })
    }
    fn grow_reads(&self) -> Vec<usize> {
        T::grow_reads()
    }
    fn takes_words(&self) -> bool {
        T::TAKES_WORDS
    }
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        (self.0, self.1) = (Arc::new(T::of_words(words)), self.1 + 1);
    }
}

/// Where a storage's update runs.
#[derive(Clone, Copy)]
pub enum Update {
    /// Once a frame over the whole batch, on the host.
    Once,
    /// Once per change, on the host or in its WGSL code (`$self.update`).
    PerChange,
}

/// A storage's component: input `changes` (`changes`, a port of [`Layout::By`]), output
/// `volume` (`volume`, a port of this type with what it offers), functions `update` (where
/// [`Update`] says) and `volume`, in scalar code ([`Kept::volume`]) and in `wgsl` where it has
/// that.
pub fn component<T: Layout>(
    doc: &'static str,
    changes: Port,
    volume: Port,
    update: Update,
    wgsl: Option<&'static str>,
) -> Component {
    // The layout by its path, which a build names the function through.
    let layout = std::any::type_name::<T>();
    let scalar = format!("{}::{{Kept::<{layout}>::volume}}", module_path!()).leak();
    let code = wgsl.map(|w| ("wgsl", w)).into_iter().chain([("scalar", &*scalar)]).collect();
    component_of::<T>(doc, changes, vec![volume], update, code)
}

/// A storage's component of several outputs, each a view of its layout ([`Layout::give`]):
/// as [`component`], with per output a function of the output's name. Its functions run in the
/// APIs `code` has code for (an update over the whole batch by its node alone, in scalar).
pub(crate) fn component_of<T: Layout>(
    doc: &'static str,
    changes: Port,
    outputs: Vec<Port>,
    update: Update,
    code: Vec<(&'static str, &'static str)>,
) -> Component {
    // In one order whatever the code's.
    let mut stated: Vec<&'static str> = code.iter().map(|(api, _)| *api).collect();
    stated.sort_unstable();
    let open = outputs.iter().enumerate().map(|(port, o)| FnDecl {
        reads: vec![Read::State],
        writes: vec![Write::Output { port, how: Out::Callable }],
        apis: stated.clone(),
        ..FnDecl::new(o.name, Domain::Open)
    });
    let (domain, how, apis) = match update {
        Update::Once => (Domain::Once, Access::AtAny, vec!["scalar"]),
        Update::PerChange => (Domain::Items { input: 0 }, Access::AtOwn, stated.clone()),
    };
    Component {
        inputs: vec![changes],
        functions: [FnDecl {
            reads: vec![Read::Input { input: 0, how }, Read::State],
            writes: vec![Write::State],
            apis,
            ..FnDecl::new("update", domain)
        }]
        .into_iter()
        .chain(open)
        .collect(),
        outputs,
        code,
        meta: &[("is", "technique")],
        ..Component::new(doc, mr_core::node_maker(|_| Box::new(Kept::<T>::default())))
    }
}

/// `layout` kept by a batch of changes, as its node keeps it (for the storages' tests).
#[cfg(test)]
pub(crate) fn updated<T: Layout>(layout: &mut T, changes: &T::By) {
    let mut node = Kept::new(std::mem::take(layout));
    node.update(changes);
    let volume = node.volume();
    drop(node);
    *layout = Arc::unwrap_or_clone(volume);
}
