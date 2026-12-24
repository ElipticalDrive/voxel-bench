//! The query of a walk through a voxel volume's cells, the one body of every component that
//! steps a ray through a volume's bounds: its hits, its node, its scalar code and the component.
//! A walk states only how it steps ([`Stepping`]): which optional functions of its volume its
//! code chooses by, and how it finds the first non-empty cell; it is handed the volume, the
//! volume's bounds and its own fields (made from its knobs) as [`Walk`].
use crate::edges::{
    ray_query::{self, Finds, Hit, Members, Rules},
    voxel_volume::{self, VoxelVolume, stepping},
};
use mr_core::{
    Access, Choices, Component, Cursor, Domain, DynNode, FnDecl, Io, Knobs, Out, Pick, Ray, Read, Write,
    is_on, named,
};
use std::marker::PhantomData;

/// How a walk steps: its fields what its knobs say.
pub trait Stepping: Copy + Send + Sync + 'static {
    /// The optional functions of its volume its code chooses by, in the order of its choices:
    /// `empty` (skipping what is empty, [`Walk::skips`]), `cursor` (kept from one lookup to the
    /// next by [`Walk::empty`] and [`Walk::material`]).
    const CHOOSES: &'static [&'static str];
    /// A type of as many choices.
    type Shape: Choices;
    /// The first non-empty cell `ray` steps to within `[0, tmax]` ([`Finds::find`]).
    fn find<V: VoxelVolume, C: Choices, O: Members>(
        walk: &Walk<V, Self, C>,
        ray: &Ray,
        tmax: f32,
        none: O,
    ) -> Option<Hit<O>>;
}

/// The walk stepping as `S` over volume `V`, its code chosen by `C` (when its node is made), with
/// the volume's bounds asked once when it is made (once a frame), not per ray.
pub struct Walk<V, S, C> {
    pub volume: V,
    pub bounds: ([i32; 3], [i32; 3]),
    pub steps: S,
    choices: PhantomData<C>,
}

/// Whether the choices `C` of a walk stepping as `S` have the volume's `function` on (off where
/// it does not choose by it).
const fn chosen<S: Stepping, C: Choices>(function: &str) -> bool {
    let mut i = 0;
    while i < S::CHOOSES.len() {
        if named(S::CHOOSES[i], function) {
            return is_on::<C>(i as u32);
        }
        i += 1;
    }
    false
}

impl<V: VoxelVolume, S: Stepping, C: Choices> Walk<V, S, C> {
    #[inline]
    pub fn over(volume: V, steps: S) -> Walk<V, S, C> {
        Walk { bounds: volume.bounds(), volume, steps, choices: PhantomData }
    }
    /// Whether its code asks the volume's `empty`: a constant of its type.
    #[inline]
    pub fn skips(&self) -> bool {
        const { chosen::<S, C>("empty") }
    }
    /// Whether the box `lo..hi` is empty, asked with the cursor where the walk keeps one.
    #[inline]
    pub fn empty(&self, lo: [i32; 3], hi: [i32; 3], at: &mut Cursor) -> bool {
        if const { chosen::<S, C>("cursor") } { self.volume.empty_at(lo, hi, at) } else { self.volume.empty(lo, hi) }
    }
    /// The material of `cell`, asked with the cursor where the walk keeps one.
    #[inline]
    pub fn material(&self, cell: [i32; 3], at: &mut Cursor) -> u16 {
        if const { chosen::<S, C>("cursor") } { self.volume.material_at(cell, at) } else { self.volume.material(cell) }
    }
}

impl<V: VoxelVolume, S: Stepping, C: Choices> Finds for Walk<V, S, C> {
    #[inline]
    fn find<O: Members>(&self, ray: &Ray, tmax: f32, none: O) -> Option<Hit<O>> {
        S::find(self, ray, tmax, none)
    }
}

/// The node of a walk stepping as `S`, of the choices `C`.
pub struct Node<S, C>(S, PhantomData<C>);

impl<S: Stepping, C: Choices> Node<S, C> {
    /// Its query, for scalar code built together (the volume compiled in where the build gives
    /// it as its provider's own value, the choices its volume's offers make given first) and its
    /// node's own `call` alike: the walk over the volume.
    #[inline]
    pub fn cast<V: VoxelVolume>(_: C, node: &Self, volume: V) -> Walk<V, S, C> {
        Walk::over(volume, node.0)
    }
}

impl<S: Stepping, C: Choices> DynNode for Node<S, C> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let volume: &voxel_volume::Value = io.input(0);
        ray_query::put(io, 0, Node::cast(C::VALUE, self, volume.clone()));
    }
}

/// Makes the node stepping so with the choices it is given.
struct Make<S>(S);

impl<S: Stepping> Pick for Make<S> {
    type Out = Box<dyn DynNode>;
    fn make<C: Choices>(self) -> Box<dyn DynNode> {
        Box::new(Node::<S, C>(self.0, PhantomData))
    }
}

/// The component `doc` of a walk: its code per API it runs in (the scalar its node's
/// [`Node::cast`]) and how it steps, made from its knobs (which it states itself).
pub fn component<S: Stepping>(
    doc: &'static str,
    code: Vec<(&'static str, &'static str)>,
    steps: fn(&Knobs) -> S,
) -> Component {
    let make = move |k: &Knobs| {
        let on: Vec<bool> = S::CHOOSES.iter().map(|c| k.offered(0, c)).collect();
        S::Shape::pick_from(&on, Make(steps(k)))
    };
    // In one order whatever the code's.
    let mut apis: Vec<&'static str> = code.iter().map(|(api, _)| *api).collect();
    apis.sort_unstable();
    Component {
        inputs: vec![S::CHOOSES.iter().fold(stepping::port("volume"), |p, c| p.chooses(c))],
        outputs: vec![ray_query::port("query").gives(ray_query::ORIENTATION)],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            apis,
            ..FnDecl::new("cast", Domain::Open)
        }],
        code,
        meta: &[("is", "technique")],
        // It visits exactly the cells of a walk stepping face by face, from outside the bounds
        // too; on a GPU, of faces met at once, the one the device's division rounds nearer.
        cases: Rules::stepping(),
        ..Component::new(doc, mr_core::node_maker(make))
    }
}
