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
    Typed, named,
};
use std::marker::PhantomData;

/// How a walk steps: its fields what its knobs say.
pub trait Stepping: Copy + Send + Sync + 'static {
    /// The optional functions of its volume its code chooses by, in the order of its choices:
    /// `empty` (skipping what is empty, [`Walk::skips`]), `cursor` (kept from one lookup to the
    /// next by [`Walk::empty`] and [`Walk::material`]).
    const CHOOSES: &'static [&'static str];
    /// A type of as many choices.
    type Shape: Typed;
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
    choices: C,
}

/// The choice by the volume's `function` among those of a walk stepping as `S`; none where it
/// does not choose by it.
const fn choice<S: Stepping>(function: &str) -> Option<u32> {
    let mut i = 0;
    while i < S::CHOOSES.len() {
        if named(S::CHOOSES[i], function) {
            return Some(i as u32);
        }
        i += 1;
    }
    None
}

impl<V: VoxelVolume, S: Stepping, C: Typed> Walk<V, S, C> {
    #[inline]
    pub fn over(volume: V, steps: S) -> Walk<V, S, C> {
        Walk { bounds: volume.bounds(), volume, steps, choices: C::VALUE }
    }
}

impl<V: VoxelVolume, S: Stepping, C: Choices> Walk<V, S, C> {
    /// Whether its code asks the volume's `empty`.
    #[inline]
    pub fn skips(&self) -> bool {
        const { choice::<S>("empty") }.is_some_and(|i| self.choices.on(i))
    }
    /// Whether it keeps a cursor.
    #[inline]
    fn keeps(&self) -> bool {
        const { choice::<S>("cursor") }.is_some_and(|i| self.choices.on(i))
    }
    /// Whether the box `lo..hi` is empty, asked with the cursor where the walk keeps one.
    #[inline]
    pub fn empty(&self, lo: [i32; 3], hi: [i32; 3], at: &mut Cursor) -> bool {
        if self.keeps() { self.volume.empty_at(lo, hi, at) } else { self.volume.empty(lo, hi) }
    }
    /// The material of `cell`, asked with the cursor where the walk keeps one.
    #[inline]
    pub fn material(&self, cell: [i32; 3], at: &mut Cursor) -> u16 {
        if self.keeps() { self.volume.material_at(cell, at) } else { self.volume.material(cell) }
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

impl<S: Stepping, C: Typed> Node<S, C> {
    /// Its query, for scalar code built together (the volume compiled in where the build gives
    /// it as its provider's own value, the choices its volume's offers make given first) and its
    /// node's own `call` alike: the walk over the volume.
    #[inline]
    pub fn cast<V: VoxelVolume>(_: C, node: &Self, volume: V) -> Walk<V, S, C> {
        Walk::over(volume, node.0)
    }
}

impl<S: Stepping, C: Typed> DynNode for Node<S, C> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let volume: &voxel_volume::Value = io.input(0);
        ray_query::put(io, 0, Node::cast(C::VALUE, self, volume.clone()));
    }
}

/// Makes the node stepping so with the choices it is given.
struct Make<S>(S);

impl<S: Stepping> Pick for Make<S> {
    type Out = Box<dyn DynNode>;
    fn make<C: Typed>(self) -> Box<dyn DynNode> {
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
        loss: ray_query::DIVIDED,
        ..Component::new(doc, mr_core::node_maker(make))
    }
}

#[cfg(test)]
mod tests {
    use crate::edges::{
        ray_query::{self, Contact, Full, Hit, Rules, Set, nearest_cell_in},
        voxel_volume,
    };
    use mr_core::{
        Ray,
        known::{self, Frame, Known},
    };
    use std::sync::Arc;

    type Asked = (Ray, f32, Option<Hit<Full>>);

    /// `v` moved `by` float steps.
    fn nudged(v: f32, by: i32) -> f32 {
        (0..by.abs()).fold(v, |v, _| if by > 0 { v.next_up() } else { v.next_down() })
    }

    /// Cells around the edge through `corner` along axis `c`, within bounds two cells each way,
    /// and rays passing that edge within a few float steps, each with the reference's hit. Half
    /// the rays run diagonally, at one speed on the axes they move on.
    fn at_an_edge(corner: [i32; 3], c: usize, seed: &mut u64) -> (voxel_volume::Given, Vec<Asked>) {
        let mut random = |n: u32| mr_seeded::below(seed, n) as i32;
        let (a, b) = ((c + 1) % 3, (c + 2) % 3);
        let mut cells = vec![];
        for k in 0..4 {
            let mut cell = corner;
            cell[a] -= k & 1;
            cell[b] -= k >> 1;
            cell[c] += random(3) - 1;
            if random(2) == 0 {
                cells.push((cell, 1 + k as u16));
            }
        }
        cells.sort_by_key(|&(c, _)| [c[2], c[1], c[0]]);
        let rules = Rules { contact: Contact::Step, ..Rules::default() };
        let asked = (0..64)
            .map(|k| {
                let mut target = corner.map(|v| v as f32);
                target[c] += random(1000) as f32 / 500.0 - 1.0;
                let diagonal = k % 2 == 0;
                let mut dir = [0; 3].map(|_| {
                    let size = if diagonal { 1.0 } else { 0.25 + random(1000) as f32 / 1000.0 };
                    if random(2) == 0 { size } else { -size }
                });
                if random(4) == 0 {
                    dir[c] = 0.0;
                }
                let back = if diagonal { [0.5, 1.0, 0.25][random(3) as usize] } else { 0.25 + random(1000) as f32 / 600.0 };
                let mut origin = [0, 1, 2].map(|i| target[i] - dir[i] * back);
                let moved = if random(2) == 0 { a } else { b };
                origin[moved] = nudged(origin[moved], random(9) - 4);
                if !diagonal {
                    dir = [0, 1, 2].map(|i| if dir[i] == 0.0 { 0.0 } else { target[i] - origin[i] });
                }
                let ray = Ray { origin, dir };
                (ray, 1000.0, nearest_cell_in(&cells, &ray, 1000.0, rules, Full::NONE))
            })
            .collect();
        (voxel_volume::Given { bounds: (corner.map(|v| v - 2), corner.map(|v| v + 2)), cells }, asked)
    }

    /// A ray through the empty cell (0, 0, 0) that leaves it across x at t = 0.5 - 2^-25, just
    /// before the y face (t = 0.5): the cell (-1, 0, 0) is next, though the y of the exit point
    /// rounds to 1.
    fn past_an_edge() -> (voxel_volume::Given, Vec<Asked>) {
        let cells = vec![([-1, 0, 0], 1)];
        let ray = Ray { origin: [0.5f32.next_down(), 0.5, 0.5], dir: [-1.0, 1.0, 0.0] };
        let rules = Rules { contact: Contact::Step, ..Rules::default() };
        let want = nearest_cell_in(&cells, &ray, 1000.0, rules, Full::NONE);
        assert!(want.is_some());
        (voxel_volume::Given { bounds: ([-1; 3], [5; 3]), cells }, vec![(ray, 1000.0, want)])
    }

    /// Every technique of the type not lossy by design, found by the type and run natively:
    /// its hits are the reference's stepping's for rays passing a cell's edge within a few float
    /// steps, near the origin and at coordinates around 1000.
    #[test]
    fn every_query_hits_what_the_references_stepping_hits_at_edges() {
        let lib = crate::library();
        let made = lib.made();
        let walks: Vec<_> = made
            .of_type("volume_query")
            .filter(|p| !p.component.meta.contains(&("is", "reference")))
            .filter(|p| p.component.loss != mr_core::Loss::Design)
            .collect();
        assert!(!walks.is_empty());
        let mut seed = 12345u64;
        let mut cases = vec![past_an_edge()];
        for k in 0..300 {
            let base = [0, 1000, -1000][k / 3 % 3];
            let corner = [0; 3].map(|_| base + mr_seeded::below(&mut seed, 3) as i32 - 1);
            cases.push(at_an_edge(corner, k % 3, &mut seed));
        }
        let cases: Vec<Known> = cases
            .into_iter()
            .map(|(volume, asked)| {
                let volume: voxel_volume::Value = Arc::new(volume);
                let frame = Frame { inputs: vec![known::given(volume)], expect: vec![Some(ray_query::answers(asked))] };
                Known { name: "rays at a cell's edge", frames: vec![frame] }
            })
            .collect();
        let wrong: Vec<String> = walks
            .iter()
            .filter_map(|p| cases.iter().find_map(|k| known::run(&p.component, k).err()).map(|e| format!("{}: {e}", p.name)))
            .collect();
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
}
