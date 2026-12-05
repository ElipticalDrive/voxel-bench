//! A walk: steps a ray cell by cell through a voxel volume's bounds (Amanatides and Woo) and
//! stops at the first non-empty cell. Over the bounds it lays an implicit octree (the smallest
//! cube from the lowest cell holding them, halved down to cubes of 2 cells). Where its volume
//! offers `empty` (is this whole box empty?), it keeps a short stack (Horn et al., 2007): a ring
//! of the last `stack` cubes found not empty (the knob, 1 to 8), deepest on top. After every cell
//! it stepped or jumped to, it pops the cubes not holding the cell and descends from the one
//! left, asking `empty` of each level below it; with none left (or none ever, the stack having
//! dropped its largest cubes when full) it restarts from the root. It jumps over the first empty
//! cube to where the stepping would leave it, crossing the same faces at the same distances (so
//! it hits exactly what the plain walk hits); else its plain code is built. Where its volume
//! offers a cursor, the walk keeps it from one lookup to the next.
use crate::edges::{
    ray_query::{self, Hit, Set, RayQuery, Rules},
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

/// Whether the box `lo..hi` is empty, asked with the cursor where the walk keeps one.
#[inline]
fn is_empty<V: VoxelVolume>(v: &V, cursor: bool, lo: [i32; 3], hi: [i32; 3], at: &mut Cursor) -> bool {
    if cursor { v.empty_at(lo, hi, at) } else { v.empty(lo, hi) }
}

/// The origin of the cube of level `l` holding `cell`, aligned from `lo`.
#[inline]
fn origin(lo: [i32; 3], cell: [i32; 3], l: u32) -> [i32; 3] {
    [0, 1, 2].map(|a| lo[a] + (((cell[a] - lo[a]) >> l) << l))
}
/// The most entries the short stack may have (the knob's upper bound).
const STACK_MAX: usize = 8;

/// The walk over volume `V`, its code chosen by `C` (when its node is made), with the volume's
/// bounds asked once when it is made (once a frame), not per ray.
pub struct Walk<V, C>(V, ([i32; 3], [i32; 3]), PhantomData<C>, usize);

impl<V: VoxelVolume, C> Walk<V, C> {
    fn over(volume: V, stack: usize) -> Walk<V, C> {
        let bounds = volume.bounds();
        Walk(volume, bounds, PhantomData, stack.clamp(1, STACK_MAX))
    }
}

impl<V: VoxelVolume, C: Choices, O: Set> RayQuery<O> for Walk<V, C> {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>> {
        let (skip, cursor) = const { (is_on::<C>(EMPTY), is_on::<C>(CURSOR)) };
        let (lo, hi) = self.1;
        let mut w = Dda::enter(ray, lo, hi, tmax)?;
        // The root's level: the smallest cube from the bounds' lowest cell holding them (a cube
        // of level `l` is `1 << l` cells a side, aligned from there).
        let extent = (0..3).map(|a| hi[a] - lo[a]).max().unwrap_or(1) as u32;
        let root = (1..30).find(|&l| 1u32 << l >= extent).unwrap_or(30);
        let mut at = Cursor::default();
        // The short stack: level and origin of cubes found not empty, deepest on top.
        let mut stack = [(0u32, [0i32; 3]); STACK_MAX];
        let mut depth = 0;
        for _ in 0..w.limit() {
            if skip {
                let mut found: Option<([i32; 3], [i32; 3])> = None;
                // Pop the cubes not holding the cell, then descend from the one left (the root,
                // implicitly non-empty, when none is).
                while depth > 0 && origin(lo, w.cell, stack[depth - 1].0) != stack[depth - 1].1 {
                    depth -= 1;
                }
                let from = if depth > 0 { stack[depth - 1].0 } else { root };
                for l in (2..from).rev() {
                    let o = origin(lo, w.cell, l);
                    let (clo, chi) = (o, o.map(|v| v + (1 << l)));
                    if is_empty(&self.0, cursor, clo, chi, &mut at) {
                        found = Some((clo, chi));
                        break;
                    }
                    if depth == self.3 {
                        // Full: the oldest, largest cube is dropped.
                        stack.copy_within(1..depth, 0);
                        depth -= 1;
                    }
                    stack[depth] = (l, o);
                    depth += 1;
                }
                if let Some((clo, chi)) = found {
                    if !w.jump(clo, chi) {
                        return None;
                    }
                    continue;
                }
            }
            let cell = w.cell;
            let material = if cursor { self.0.material_at(cell, &mut at) } else { self.0.material(cell) };
            if material != 0 {
                return Some(Hit::new(w.t, cell, material).orientation(|| w.normal().map(f32::from)));
            }
            if !w.step() {
                return None;
            }
        }
        None
    }
}

/// The same walk in WGSL.
const WGSL: &str = "
fn $self.query.cast(ray: Ray, tmax: f32) -> $type.query {
    var miss: $type.query;
    var w = volume_dda_enter(ray, $volume.bounds_min(), $volume.bounds_max(), tmax);
    if (!w.inside) { return miss; }
    let lo = w.lo;
    let hi = w.hi;
    let limit = (hi.x - lo.x) + (hi.y - lo.y) + (hi.z - lo.z) + 1;
$if volume.empty
    let extent = max(hi.x - lo.x, max(hi.y - lo.y, hi.z - lo.z));
    var root = 1u;
    for (; root < 30u && (1u << root) < u32(extent); root++) {}
    var stack: array<vec4<i32>, 8>;
    var depth = 0u;
    let cap = u32(clamp(i32($knob.stack), 1, 8));
$end
$if volume.cursor
    var at: $volume.cursor;
$end
    for (var i = 0; i < limit; i++) {
$if volume.empty
        var found = false;
        var clo = vec3<i32>(0);
        var chi = vec3<i32>(0);
        loop {
            if (depth == 0u) { break; }
            let e = stack[depth - 1u];
            let lv = u32(e.w);
            let org = lo + ((((w.cell - lo) >> vec3<u32>(lv)) << vec3<u32>(lv)));
            if (all(org == e.xyz)) { break; }
            depth--;
        }
        var l = root;
        if (depth > 0u) { l = u32(stack[depth - 1u].w); }
        loop {
            if (l <= 2u) { break; }
            l--;
            let o = lo + ((((w.cell - lo) >> vec3<u32>(l)) << vec3<u32>(l)));
            var is_empty = false;
$if volume.cursor
            is_empty = $volume.empty_at(o, o + vec3<i32>(1 << l), &at);
$else
            is_empty = $volume.empty(o, o + vec3<i32>(1 << l));
$end
            if (is_empty) {
                found = true;
                clo = o;
                chi = o + vec3<i32>(1 << l);
                break;
            }
            if (depth == cap) {
                for (var k = 1u; k < depth; k++) { stack[k - 1u] = stack[k]; }
                depth--;
            }
            stack[depth] = vec4<i32>(o, i32(l));
            depth++;
        }
        if (found) {
            w = volume_dda_jump(w, ray, clo, chi);
            if (!w.inside) { return miss; }
            continue;
        }
$end
$if volume.cursor
        let m = $volume.material_at(w.cell, &at);
$else
        let m = $volume.material(w.cell);
$end
        if (m != 0u) {
            var h: $type.query;
            h.t = w.t; h.cx = w.cell.x; h.cy = w.cell.y; h.cz = w.cell.z; h.material = m;
$holds query.orientation
            let normal = volume_dda_normal(w);
            h.nx = f32(normal.x); h.ny = f32(normal.y); h.nz = f32(normal.z);
$end
            return h;
        }
        w = volume_dda_step(w, ray);
        if (!w.inside) { return miss; }
    }
    return miss;
}
";

/// The node; its field: the parts its query's hits hold ([`ray_query::held_out`]).
pub struct Node<C>(u32, usize, PhantomData<C>);

/// Its query, for scalar code built together (the volume compiled in where the build gives it
/// as its provider's own value, the choices its volume's offers make given first) and its
/// node's own `call` alike: the walk over the volume.
#[inline]
pub fn cast<C: Choices, V: VoxelVolume>(_: C, node: &Node<C>, volume: V) -> Walk<V, C> {
    Walk::over(volume, node.1)
}

/// Its scalar code: its element function.
const SCALAR: &str = concat!(module_path!(), "::{cast}");

impl<C: Choices> DynNode for Node<C> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let volume: &voxel_volume::Value = io.input(0);
        ray_query::put(io, 0, self.0, cast(C::VALUE, self, volume.clone()));
    }
}

/// Makes its node with the choices it is given; its field: the parts its query's hits hold.
struct Make(u32, usize);

impl Pick for Make {
    type Out = Box<dyn DynNode>;
    fn make<C: Choices>(self) -> Box<dyn DynNode> {
        Box::new(Node::<C>(self.0, self.1, PhantomData))
    }
}

pub fn component() -> Component {
    Component {
        knobs: vec![KnobDecl {
            name: "stack",
            default: 3.0,
            doc: "entries of the short stack",
            ..Default::default()
        }],
        inputs: vec![CHOICES.iter().fold(stepping::port("volume"), |p, c| p.chooses(c))],
        outputs: vec![ray_query::port("query").gives(ray_query::ORIENTATION)],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("cast", Domain::Open)
        }],
        code: vec![("wgsl", WGSL), ("scalar", SCALAR)],
        meta: &[("is", "technique")],
        // It visits exactly the cells of a walk stepping face by face, from outside the bounds
        // too; in wgsl, of faces met at once, the one the device's division rounds nearer.
        cases: Rules::stepping(&["scalar"], &["wgsl"]),
        ..Component::new(
            "Steps through the volume's bounds to the first non-empty cell, descending an implicit octree by the volume's empty-cube function from a short stack of the cubes last found not empty, from the root when it runs dry.",
            mr_core::node_maker(|k| {
                let stack = k.get("stack").round().clamp(1.0, STACK_MAX as f64) as usize;
                let made = Make(ray_query::held_out(k, 0), stack);
                mr_core::pick::<Off<Off<No>>, _, 2>(CHOICES.map(|c| k.offered(0, c)), made)
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::ray_query::{Contact, Full, Orientation, axis_hit, nearest_cell_in};
    use mr_core::On;
    use mr_testing::same_bits::{Made, same_bits};

    const CELLS: [[i32; 3]; 2] = [[0, 0, 1], [1, 1, 0]];

    /// A volume whose `empty` is exact: asked of every cell of the box.
    struct Exact(voxel_volume::Given);

    impl VoxelVolume for Exact {
        fn bounds(&self) -> ([i32; 3], [i32; 3]) {
            self.0.bounds()
        }
        fn material(&self, cell: [i32; 3]) -> u16 {
            self.0.material(cell)
        }
        fn empty(&self, lo: [i32; 3], hi: [i32; 3]) -> bool {
            voxel_volume::empty_adapted(&self.0, lo, hi)
        }
    }

    type Bits = Option<(u32, [i32; 3], [u32; 3])>;

    fn bits(h: Option<Hit<Full>>) -> Bits {
        h.map(|h| (h.t.to_bits(), h.cell, h.part::<Orientation>().map(f32::to_bits)))
    }

    /// The hit of a ray in the bounds `[0, 2)` per axis holding [`CELLS`], by each walk, which
    /// must be the bits of the reference's stepping.
    fn cast(origin: [f32; 3], dir: [f32; 3]) -> Option<Hit<Full>> {
        let cells = CELLS.map(|c| (c, 1)).to_vec();
        let ray = Ray { origin, dir };
        let want = nearest_cell_in::<Full>(&cells, &ray, 1000.0, Rules { contact: Contact::Step, ..Rules::default() });
        let given = voxel_volume::Given { bounds: ([0; 3], [2; 3]), cells };
        let plain = Walk::<_, Off<Off<No>>>::over(Exact(given), 3);
        let got: Option<Hit<Full>> = plain.cast(&ray, 1000.0);
        assert_eq!(bits(got), bits(want), "{ray:?}");
        got
    }

    /// A ray starting on the bounds' upper face z = 2 enters [0, 0, 1] going down at t = -0;
    /// going up or along the face it never meets the bounds; on the lower face it is inside.
    #[test]
    fn a_ray_starting_on_the_face_of_the_bounds() {
        assert_eq!(cast([0.5, 0.5, 2.0], [0.0, 0.0, -1.0]), Some(axis_hit(-0.0, [0, 0, 1], [0, 0, 1], 1)));
        assert_eq!(cast([0.5, 0.5, 2.0], [0.0, 0.0, 1.0]), None);
        assert_eq!(cast([0.5, 0.5, 2.0], [0.25, 0.0, 0.0]), None);
        assert_eq!(cast([1.5, 1.5, 0.0], [0.0, 0.0, 1.0]), Some(axis_hit(0.0, [1, 1, 0], [0, 0, 0], 1)));
    }

    /// Entering the bounds through an edge, x is crossed before y.
    #[test]
    fn a_ray_entering_the_bounds_through_an_edge() {
        assert_eq!(cast([3.0, 3.0, 0.5], [-1.0, -1.0, 0.0]), Some(axis_hit(1.0, [1, 1, 0], [0, 1, 0], 1)));
        assert_eq!(cast([1.0, -1.0, 1.5], [-1.0, 1.0, 0.0]), None);
    }

    /// The walk with the stack of each size, with `empty` and without, gives the bits of the
    /// reference's stepping.
    #[test]
    fn it_gives_the_bits_of_the_reference_for_each_stack_size() {
        for stack in [1, 3, 8] {
            for skipping in [false, true] {
                let answers = same_bits(
                    1500,
                    11 + stack as u64,
                    |m: &mut Made, _| (m.cells([0; 3], [8; 3], 1, 4, 5), m.ray_at([0; 3], [8; 3])),
                    |(cells, ray)| {
                        let given = voxel_volume::Given { bounds: ([0; 3], [8; 3]), cells: cells.clone() };
                        let hit: Option<Hit<Full>> = if skipping {
                            Walk::<_, On<Off<No>>>::over(Exact(given), stack).cast(ray, 1000.0)
                        } else {
                            Walk::<_, Off<Off<No>>>::over(Exact(given), stack).cast(ray, 1000.0)
                        };
                        bits(hit)
                    },
                    |(cells, ray)| {
                        let rules = Rules { contact: Contact::Step, ..Rules::default() };
                        bits(nearest_cell_in::<Full>(cells, ray, 1000.0, rules))
                    },
                );
                let hits = answers.iter().filter(|a| a.is_some()).count();
                assert!(hits > 150 && hits < 1350, "{hits} hits of 1500");
            }
        }
    }
}
