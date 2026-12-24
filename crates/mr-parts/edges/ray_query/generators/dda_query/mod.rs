//! A walk: steps a ray cell by cell through a voxel volume's bounds (Amanatides and Woo) and
//! stops at the first non-empty cell. Where its volume offers `empty` (is this whole box
//! empty?), its code asks it of each aligned cube the walk enters, of the side the knob `side`
//! gives (rounded down to a power of two; 0, the default: the side the volume states, its
//! `empty_side`, read once when the walk is made), and
//! jumps over an empty one to where the stepping would leave it, crossing the same faces at the
//! same distances (so it hits exactly what the plain walk hits); else its plain code is built.
//! Where its volume offers a cursor, the walk keeps it from one lookup to the next along the
//! ray (each lookup resuming where the last left off); else its code holds none.
use crate::edges::{
    ray_query::{self, Finds, Hit, Members, Rules},
    voxel_volume::{self, VoxelVolume, stepping::{self, Dda}},
};
use mr_core::{
    Access, Choices, Component, Cursor, Domain, DynNode, FnDecl, Io, KnobDecl, No, Off, Out, Pick,
    Ray, Read, Write, is_on,
};
use std::marker::PhantomData;

/// The optional functions of its volume its code chooses by, in the order of its choices
/// ([`Choices`]): choice [`EMPTY`] the code asking `empty`, [`CURSOR`] the code keeping a cursor.
const CHOICES: [&str; 2] = ["empty", "cursor"];
const EMPTY: u32 = 0;
const CURSOR: u32 = 1;

/// The walk over volume `V`, its code chosen by `C` (when its node is made), with the volume's
/// bounds and, where it skips, the side of the cubes it asks `empty` of (as a shift: the side
/// is a power of two) asked once when it is made (once a frame), not per ray.
pub struct Walk<V, C>(V, ([i32; 3], [i32; 3]), u32, PhantomData<C>);

impl<V: VoxelVolume, C: Choices> Walk<V, C> {
    /// Asking `empty` of cubes of side `side` ([`Node`]'s).
    fn over(volume: V, side: i32) -> Walk<V, C> {
        let bounds = volume.bounds();
        let side = || if side > 0 { side } else { volume.empty_side() };
        let shift = if is_on::<C>(EMPTY) { side().ilog2() } else { 0 };
        Walk(volume, bounds, shift, PhantomData)
    }
}

impl<V: VoxelVolume, C: Choices> Finds for Walk<V, C> {
    fn find<O: Members>(&self, ray: &Ray, tmax: f32, none: O) -> Option<Hit<O>> {
        let (skip, cursor) = const { (is_on::<C>(EMPTY), is_on::<C>(CURSOR)) };
        let ((lo, hi), shift) = (self.1, self.2);
        let mut w = Dda::enter(ray, lo, hi, tmax)?;
        // The cube last asked.
        let mut asked = [i32::MIN; 3];
        let mut at = Cursor::default();
        for _ in 0..w.limit() {
            if skip && w.cell.map(|v| v >> shift) != asked {
                asked = w.cell.map(|v| v >> shift);
                let clo = asked.map(|v| v << shift);
                let chi = clo.map(|v| v + (1 << shift));
                if if cursor { self.0.empty_at(clo, chi, &mut at) } else { self.0.empty(clo, chi) } {
                    if !w.jump(clo, chi) {
                        return None;
                    }
                    continue;
                }
            }
            let cell = w.cell;
            let material = if cursor { self.0.material_at(cell, &mut at) } else { self.0.material(cell) };
            if material != 0 {
                return Some(Hit::of(none, w.t, cell, material).orientation(|| w.normal().map(f32::from)));
            }
            if !w.step() {
                return None;
            }
        }
        None
    }
}

/// The same walk in WGSL.
const WGSL: &str = concat!(
    crate::edges::voxel_volume::stepping::hit_wgsl!(),
    "
fn $self.query.cast(ray: Ray, tmax: f32) -> $type.query {
    var miss: $type.query;
    var w = volume_dda_enter(ray, $volume.bounds_min(), $volume.bounds_max(), tmax);
    if (!w.inside) { return miss; }
    let limit = volume_dda_limit(w);
$if volume.empty
    var asked = vec3<i32>(-2147483647 - 1);
    let given = i32($knob.side);
    let shift = vec3<u32>(firstLeadingBit(u32(select($volume.empty_side(), given, given > 0))));
    let side = vec3<i32>(1) << shift;
$end
$if volume.cursor
    var at: $volume.cursor;
$end
    for (var i = 0; i < limit; i++) {
$if volume.empty
        if (any((w.cell >> shift) != asked)) {
            asked = w.cell >> shift;
            let clo = asked << shift;
$if volume.cursor
            if ($volume.empty_at(clo, clo + side, &at)) {
$else
            if ($volume.empty(clo, clo + side)) {
$end
                w = volume_dda_jump(w, ray, clo, clo + side);
                if (!w.inside) { return miss; }
                continue;
            }
        }
$end
$if volume.cursor
        let m = $volume.material_at(w.cell, &at);
$else
        let m = $volume.material(w.cell);
$end
        if (m != 0u) {
            return $self.hit(w, m);
        }
        w = volume_dda_step(w, ray);
        if (!w.inside) { return miss; }
    }
    return miss;
}
"
);

/// The node, of the choices `C`; its field: the knob `side` (0: the volume's own).
pub struct Node<C>(i32, PhantomData<C>);

/// Its query, for scalar code built together (the volume compiled in where the build gives it
/// as its provider's own value, the choices its volume's offers make given first) and its
/// node's own `call` alike: the walk over the volume.
#[inline]
pub fn cast<C: Choices, V: VoxelVolume>(_: C, node: &Node<C>, volume: V) -> Walk<V, C> {
    Walk::over(volume, node.0)
}

/// Its scalar code: its element function.
const SCALAR: &str = concat!(module_path!(), "::{cast}");

impl<C: Choices> DynNode for Node<C> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let volume: &voxel_volume::Value = io.input(0);
        ray_query::put(io, 0, cast(C::VALUE, self, volume.clone()));
    }
}

/// Makes its node, of the knob's side, with the choices it is given.
struct Make(i32);

impl Pick for Make {
    type Out = Box<dyn DynNode>;
    fn make<C: Choices>(self) -> Box<dyn DynNode> {
        Box::new(Node::<C>(self.0, PhantomData))
    }
}

/// The declaration of the technique `dda` (a component of its own, in `components/`), made here
/// once for it and for this type's generator [`component`].
pub fn technique() -> Component {
    Component {
        inputs: vec![CHOICES.iter().fold(stepping::port("volume"), |p, c| p.chooses(c))],
        outputs: vec![ray_query::port("query").gives(ray_query::ORIENTATION)],
        knobs: vec![KnobDecl {
            name: "side",
            default: 0.0,
            doc: "the side of the cubes `empty` is asked of, in cells, rounded down to a power of two (0: the side the volume states)",
            step: 1.0,
            ..Default::default()
        }],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("cast", Domain::Open)
        }],
        code: vec![("wgsl", WGSL), ("scalar", SCALAR)],
        meta: &[("is", "technique")],
        // It visits exactly the cells of a walk stepping face by face, from outside the bounds
        // too; in wgsl, of faces met at once, the one the device's division rounds nearer.
        cases: Rules::stepping(),
        loss: crate::edges::ray_query::DIVIDED,
        ..Component::new(
            "Steps cell by cell through the volume's bounds to the first non-empty cell.",
            mr_core::node_maker(|k| {
                let made = Make(k.get("side") as i32);
                mr_core::pick::<Off<Off<No>>, _, 2>(CHOICES.map(|c| k.offered(0, c)), made)
            }),
        )
    }
}


/// The generator of ray queries with code on every device the technique has, for the checks where no
/// reference of a node type giving the type has code where the input is read (a GPU): the
/// technique `dda` itself, its one declaration ([`technique`]), as a generator. It may be
/// trusted because it is that technique: its own check against its reference vouches for it.
pub fn component() -> Component {
    Component { meta: &[("is", "generator")], ..technique() }
}

#[cfg(test)]
mod tests {
    use crate::edges::ray_query::{RayQuery, Set};
    use super::*;
    use crate::edges::ray_query::{Contact, Full, Orientation, axis_hit, nearest_cell_in};
    use std::sync::Arc;

    const CELLS: [[i32; 3]; 2] = [[0, 0, 1], [1, 1, 0]];

    /// The hit of a ray in the bounds `[0, 2)` per axis holding [`CELLS`], by each walk, which
    /// must be the bits of the reference's stepping.
    fn cast(origin: [f32; 3], dir: [f32; 3]) -> Option<Hit<Full>> {
        let cells = CELLS.map(|c| (c, 1)).to_vec();
        let ray = Ray { origin, dir };
        let want = nearest_cell_in(&cells, &ray, 1000.0, Rules { contact: Contact::Step, ..Rules::default() }, Full::NONE);
        let volume: voxel_volume::Value = Arc::new(voxel_volume::Given { bounds: ([0; 3], [2; 3]), cells });
        let plain = Walk::<_, Off<Off<No>>>::over(volume.clone(), 0);
        let got: Option<Hit<Full>> = plain.cast(&ray, 1000.0);
        let skipping = Walk::<_, mr_core::On<Off<No>>>::over(volume, 0);
        let skipping: Option<Hit<Full>> = skipping.cast(&ray, 1000.0);
        let bits = |h: Option<Hit<Full>>| h.map(|h| (h.t.to_bits(), h.cell, h.part::<Orientation>().map(f32::to_bits)));
        assert_eq!(bits(got), bits(want), "{ray:?}");
        assert_eq!(bits(skipping), bits(want), "{ray:?}, skipping");
        got
    }

    /// Each combination of what its volume offers makes a node of a type of its own, the walk
    /// built once per combination with each choice a constant in it.
    #[test]
    fn each_combination_of_offers_is_a_node_type_of_its_own() {
        let new = component().new;
        let mut types: Vec<_> = (0..1usize << CHOICES.len())
            .map(|bits| {
                let on = CHOICES.iter().enumerate().filter(|(i, _)| bits >> i & 1 == 1);
                let offered = on.map(|(_, &c)| (0, c)).collect();
                let knobs = mr_core::Knobs { offered, values: vec![("side", 0.0)], ..Default::default() };
                let node = new(&knobs);
                (*node).as_any().type_id()
            })
            .collect();
        types.sort();
        types.dedup();
        assert_eq!(types.len(), 1 << CHOICES.len());
    }

    /// A ray starting on the bounds' upper face z = 2: it is outside (each axis [lo, hi)), so
    /// going down it enters [0, 0, 1] across that face at t = (2 - 2) / -1 = -0; going up, or
    /// along the face, it never meets the bounds. On the lower face z = 0 it is inside.
    #[test]
    fn a_ray_starting_on_the_face_of_the_bounds() {
        assert_eq!(cast([0.5, 0.5, 2.0], [0.0, 0.0, -1.0]), Some(axis_hit(-0.0, [0, 0, 1], [0, 0, 1], 1)));
        assert_eq!(cast([0.5, 0.5, 2.0], [0.0, 0.0, 1.0]), None);
        assert_eq!(cast([0.5, 0.5, 2.0], [0.25, 0.0, 0.0]), None);
        assert_eq!(cast([1.5, 1.5, 0.0], [0.0, 0.0, 1.0]), Some(axis_hit(0.0, [1, 1, 0], [0, 0, 0], 1)));
    }

    /// Entering the bounds through an edge, x is crossed before y: from (3, 3, 0.5) along
    /// (-1, -1, 0) at t = 1 into [1, 1, 0], last across y. From (1, -1, 1.5) along (-1, 1, 0)
    /// at t = 1 the ray crosses x = 0, the bounds' own face, before it enters across y: a miss.
    #[test]
    fn a_ray_entering_the_bounds_through_an_edge() {
        assert_eq!(cast([3.0, 3.0, 0.5], [-1.0, -1.0, 0.0]), Some(axis_hit(1.0, [1, 1, 0], [0, 1, 0], 1)));
        assert_eq!(cast([1.0, -1.0, 1.5], [-1.0, 1.0, 0.0]), None);
    }

    /// Rays from a generator of fixed seed, a third of them on a grid of quarters (so that
    /// faces are met at once), from inside and outside the bounds `[-1, 5)` of random cells:
    /// the hits of the walk, plain and asking `empty` (of the volume's side and of the knob's),
    /// are the reference's, bit by bit.
    #[test]
    fn random_rays_hit_what_the_references_stepping_hits() {
        let mut seed = 12345u64;
        let mut random = move || mr_seeded::below(&mut seed, 1000) as f32 / 1000.0;
        let rules = Rules { contact: Contact::Step, ..Rules::default() };
        let bits = |h: Option<Hit<Full>>| h.map(|h| (h.t.to_bits(), h.cell, h.part::<Orientation>().map(f32::to_bits)));
        for k in 0..3000 {
            let mut cells: Vec<([i32; 3], u16)> = (0..40).map(|_| ([0; 3].map(|_| (random() * 6.0) as i32 - 1), 1)).collect();
            cells.sort_by_key(|c| (c.0[2], c.0[1], c.0[0]));
            cells.dedup_by_key(|c| c.0);
            let snap = |v: f32| if k % 3 == 0 { (v * 4.0).round() / 4.0 } else { v };
            let origin = [0; 3].map(|_| snap(random() * 12.0 - 3.0));
            let dir = [0; 3].map(|_| snap(random() * 2.0 - 1.0));
            let ray = Ray { origin, dir };
            let want = nearest_cell_in(&cells, &ray, 1000.0, rules, Full::NONE);
            let volume: voxel_volume::Value = Arc::new(voxel_volume::Given { bounds: ([-1; 3], [5; 3]), cells });
            let plain: Option<Hit<Full>> = Walk::<_, Off<Off<No>>>::over(volume.clone(), 0).cast(&ray, 1000.0);
            let skipping: Option<Hit<Full>> = Walk::<_, mr_core::On<Off<No>>>::over(volume.clone(), 0).cast(&ray, 1000.0);
            let sided: Option<Hit<Full>> = Walk::<_, mr_core::On<Off<No>>>::over(volume, 1 << (k % 3)).cast(&ray, 1000.0);
            assert_eq!(bits(sided), bits(want), "{ray:?}, side {}", 1 << (k % 3));
            assert_eq!(bits(plain), bits(want), "{ray:?}");
            assert_eq!(bits(skipping), bits(want), "{ray:?}, skipping");
        }
    }

    /// A volume stating its own side: every box asked `empty` (answering "cannot say").
    struct Sided(i32, std::sync::Mutex<Vec<([i32; 3], [i32; 3])>>);

    impl VoxelVolume for Sided {
        fn bounds(&self) -> ([i32; 3], [i32; 3]) {
            ([-20; 3], [20; 3])
        }
        fn material(&self, cell: [i32; 3]) -> u16 {
            (cell == [17, 3, -9]) as u16
        }
        fn empty(&self, lo: [i32; 3], hi: [i32; 3]) -> bool {
            self.1.lock().unwrap().push((lo, hi));
            false
        }
        fn empty_side(&self) -> i32 {
            self.0
        }
    }

    /// The skipping walk asks `empty` of aligned cubes of the side its volume states, or the
    /// knob gives (rounded down to a power of two), each once as the ray enters it, and hits what the plain walk hits.
    #[test]
    fn it_asks_empty_of_cubes_of_the_side_its_volume_states() {
        let ray = Ray { origin: [-30.0, -1.3, 2.2], dir: [47.0, 4.3, -11.2] };
        for (states, knob, side) in [(1, 0, 1), (2, 0, 2), (8, 0, 8), (16, 0, 16), (8, 2, 2), (2, 16, 16), (8, 7, 4)] {
            let volume = Sided(states, Default::default());
            let plain: Option<Hit<Full>> = Walk::<_, Off<Off<No>>>::over(&volume, knob).cast(&ray, 1000.0);
            let skipping: Option<Hit<Full>> = Walk::<_, mr_core::On<Off<No>>>::over(&volume, knob).cast(&ray, 1000.0);
            assert_eq!(skipping.map(|h| h.cell), Some([17, 3, -9]), "side {side}");
            assert_eq!(skipping.map(|h| h.cell), plain.map(|h| h.cell));
            let asked = volume.1.into_inner().unwrap();
            assert!(asked.len() > 1);
            for (lo, hi) in asked.iter() {
                assert!((0..3).all(|a| hi[a] - lo[a] == side && lo[a].rem_euclid(side) == 0), "{lo:?} {hi:?}");
            }
            let mut distinct = asked.clone();
            distinct.dedup();
            assert_eq!(distinct, asked, "each cube asked once");
        }
    }
}
