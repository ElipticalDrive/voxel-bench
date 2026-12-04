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
    voxel_volume::{self, VoxelVolume},
};
use mr_core::{
    Access, Choices, Component, Cursor, Domain, DynNode, FnDecl, Io, KnobDecl, No, Off, Out, Pick,
    Ray, Read, Write, is_on,
};
use std::marker::PhantomData;

/// Where a ray enters the box `[lo, hi)` within `[0, tmax]`: `(t_in, t_out, axis entered)`, the
/// axis `None` when it starts inside (each axis `[lo, hi)`: from `hi` a ray going down enters
/// across it at once), of axes entered at once the highest (crossed last).
fn enter(ray: &Ray, lo: [f32; 3], hi: [f32; 3], tmax: f32) -> Option<(f32, f32, Option<usize>)> {
    let (mut t0, mut t1, mut axis) = (0.0f32, tmax, None);
    for a in 0..3 {
        let (o, d) = (ray.origin[a], ray.dir[a]);
        let (before, past) = if d > 0.0 { (o < lo[a], o >= hi[a]) } else { (o >= hi[a], o < lo[a]) };
        if past || (d == 0.0 && before) {
            return None;
        }
        if d == 0.0 {
            continue;
        }
        let (near, far) = if d > 0.0 { (lo[a], hi[a]) } else { (hi[a], lo[a]) };
        let (near, far) = ((near - o) / d, (far - o) / d);
        if before && near >= t0 {
            (t0, axis) = (near, Some(a));
        }
        t1 = t1.min(far);
    }
    (t0 <= t1).then_some((t0, t1, axis))
}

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
        if (0..3).any(|a| hi[a] <= lo[a]) {
            return None;
        }
        let (lof, hif) = (lo.map(|v| v as f32), hi.map(|v| v as f32));
        let (mut t, t_out, axis) = enter(ray, lof, hif, tmax)?;
        let (o, d) = (ray.origin, ray.dir);
        let step = d.map(|v| if v > 0.0 { 1 } else { -1 });
        // The distance to face `f` of axis `a` (where a cell index changes), as each step
        // computes it.
        let face = |a: usize, f: i32| if d[a] == 0.0 { f32::INFINITY } else { (f as f32 - o[a]) / d[a] };
        // The cell entered: on every other axis the one reached by the faces crossed before the
        // axis entered (nearer, or as near and the axis lower), found from the point of entry.
        let mut cell = [0; 3];
        for a in 0..3 {
            let first = if step[a] > 0 { (o[a].floor() as i32).max(lo[a]) } else { (o[a].floor() as i32).min(hi[a] - 1) };
            cell[a] = first;
            let Some(e) = axis.filter(|&e| e != a && d[a] != 0.0) else { continue };
            let crossed = |f: i32| face(a, f) < t || (face(a, f) == t && a < e);
            cell[a] = ((o[a] + d[a] * t).floor() as i32).clamp(lo[a], hi[a] - 1);
            if (cell[a] - first) * step[a] < 0 {
                cell[a] = first;
            }
            while cell[a] != first && !crossed(cell[a] + (step[a] < 0) as i32) {
                cell[a] -= step[a];
            }
            while (lo[a]..hi[a]).contains(&cell[a]) && crossed(cell[a] + (step[a] > 0) as i32) {
                cell[a] += step[a];
            }
            if cell[a] < lo[a] || cell[a] >= hi[a] {
                return None;
            }
        }
        let mut normal = [0i8; 3];
        if let Some(a) = axis {
            normal[a] = -step[a] as i8;
        }
        // Each step leaves the box through one face; at most the sum of its sides.
        let limit = (0..3).map(|a| (hi[a] - lo[a]) as usize).sum::<usize>() + 1;
        // The root's level: the smallest cube from the bounds' lowest cell holding them (a cube
        // of level `l` is `1 << l` cells a side, aligned from there).
        let extent = (0..3).map(|a| hi[a] - lo[a]).max().unwrap_or(1) as u32;
        let root = (1..30).find(|&l| 1u32 << l >= extent).unwrap_or(30);
        let mut at = Cursor::default();
        // The short stack: level and origin of cubes found not empty, deepest on top.
        let mut stack = [(0u32, [0i32; 3]); STACK_MAX];
        let mut depth = 0;
        for _ in 0..limit {
            if skip {
                let mut found: Option<([i32; 3], [i32; 3])> = None;
                // Pop the cubes not holding the cell, then descend from the one left (the root,
                // implicitly non-empty, when none is).
                while depth > 0 && origin(lo, cell, stack[depth - 1].0) != stack[depth - 1].1 {
                    depth -= 1;
                }
                let from = if depth > 0 { stack[depth - 1].0 } else { root };
                for l in (2..from).rev() {
                    let o = origin(lo, cell, l);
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
                    // Per axis the face crossed on leaving the cube or the bounds; the first
                    // crossed (the lowest axis on a tie, as each step chooses) ends the jump.
                    let stop = [0, 1, 2].map(|a| if step[a] > 0 { chi[a].min(hi[a]) } else { clo[a].max(lo[a]) });
                    let a = (0..3).min_by(|&x, &y| face(x, stop[x]).total_cmp(&face(y, stop[y]))).unwrap();
                    t = face(a, stop[a]);
                    // Every other axis crosses the faces the steps would cross before.
                    for x in (0..3).filter(|&x| x != a) {
                        loop {
                            let f = cell[x] + (step[x] > 0) as i32;
                            let tx = face(x, f);
                            if f == stop[x] || !(tx < t || (tx == t && x < a)) {
                                break;
                            }
                            cell[x] += step[x];
                        }
                    }
                    cell[a] = if step[a] > 0 { stop[a] } else { stop[a] - 1 };
                    if t > t_out || cell[a] < lo[a] || cell[a] >= hi[a] {
                        return None;
                    }
                    normal = [0; 3];
                    normal[a] = -step[a] as i8;
                    continue;
                }
            }
            let material = if cursor { self.0.material_at(cell, &mut at) } else { self.0.material(cell) };
            if material != 0 {
                return Some(Hit::new(t, cell, material).orientation(|| normal.map(f32::from)));
            }
            // The distance to each face this cell is left through, computed afresh (no drift).
            let next = |a: usize| if d[a] == 0.0 { f32::INFINITY } else { ((cell[a] + (step[a] > 0) as i32) as f32 - o[a]) / d[a] };
            let a = (0..3).min_by(|&x, &y| next(x).total_cmp(&next(y))).unwrap();
            t = next(a);
            cell[a] += step[a];
            if t > t_out || cell[a] < lo[a] || cell[a] >= hi[a] {
                return None;
            }
            normal = [0; 3];
            normal[a] = -step[a] as i8;
        }
        None
    }
}

/// The same walk in WGSL.
const WGSL: &str = "
fn $self.query.cast(ray: Ray, tmax: f32) -> $type.query {
    var miss: $type.query;
    let lo = $volume.bounds_min();
    let hi = $volume.bounds_max();
    if (any(hi <= lo)) { return miss; }
    let lof = vec3<f32>(lo);
    let hif = vec3<f32>(hi);
    let o = ray.origin;
    let d = ray.dir;
    var t0 = 0.0;
    var t1 = tmax;
    var axis = -1;
    for (var a = 0; a < 3; a++) {
        let under = o[a] < lof[a];
        let over = o[a] >= hif[a];
        if (select(under, over, d[a] > 0.0) || (d[a] == 0.0 && over)) { return miss; }
        if (d[a] == 0.0) { continue; }
        let near = (select(hif[a], lof[a], d[a] > 0.0) - o[a]) / d[a];
        let far = (select(lof[a], hif[a], d[a] > 0.0) - o[a]) / d[a];
        if (select(over, under, d[a] > 0.0) && near >= t0) { t0 = near; axis = a; }
        t1 = min(t1, far);
    }
    if (!(t0 <= t1)) { return miss; }
    var t = t0;
    let step = select(vec3<i32>(-1), vec3<i32>(1), d > vec3<f32>(0.0));
    var cell: vec3<i32>;
$holds query.orientation
    var normal = vec3<i32>(0);
$end
    for (var a = 0; a < 3; a++) {
        let at = i32(floor(o[a]));
        let first = select(min(at, hi[a] - 1), max(at, lo[a]), step[a] > 0);
        cell[a] = first;
        if (axis == a) {
$holds query.orientation
            normal[a] = -step[a];
$end
            continue;
        }
        if (axis < 0 || d[a] == 0.0) { continue; }
        cell[a] = clamp(i32(floor(o[a] + d[a] * t)), lo[a], hi[a] - 1);
        if ((cell[a] - first) * step[a] < 0) { cell[a] = first; }
        loop {
            if (cell[a] == first) { break; }
            let tx = (f32(cell[a] + select(1, 0, step[a] > 0)) - o[a]) / d[a];
            if (tx < t || (tx == t && a < axis)) { break; }
            cell[a] -= step[a];
        }
        loop {
            let tx = (f32(cell[a] + select(0, 1, step[a] > 0)) - o[a]) / d[a];
            if (!(tx < t || (tx == t && a < axis))) { break; }
            cell[a] += step[a];
            if (cell[a] < lo[a] || cell[a] >= hi[a]) { return miss; }
        }
    }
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
            let org = lo + ((((cell - lo) >> vec3<u32>(lv)) << vec3<u32>(lv)));
            if (all(org == e.xyz)) { break; }
            depth--;
        }
        var l = root;
        if (depth > 0u) { l = u32(stack[depth - 1u].w); }
        loop {
            if (l <= 2u) { break; }
            l--;
            let o = lo + ((((cell - lo) >> vec3<u32>(l)) << vec3<u32>(l)));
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
            var stop: vec3<i32>;
            var a = -1;
            var ta = 0.0;
            for (var x = 0; x < 3; x++) {
                stop[x] = select(max(clo[x], lo[x]), min(chi[x], hi[x]), step[x] > 0);
                if (d[x] != 0.0) {
                    let n = (f32(stop[x]) - o[x]) / d[x];
                    if (a < 0 || n < ta) { a = x; ta = n; }
                }
            }
            t = ta;
            for (var x = 0; x < 3; x++) {
                if (x == a || d[x] == 0.0) { continue; }
                loop {
                    let f = cell[x] + select(0, 1, step[x] > 0);
                    let tx = (f32(f) - o[x]) / d[x];
                    if (f == stop[x] || !(tx < t || (tx == t && x < a))) { break; }
                    cell[x] += step[x];
                }
            }
            cell[a] = select(stop[a] - 1, stop[a], step[a] > 0);
            if (t > t1 || cell[a] < lo[a] || cell[a] >= hi[a]) { return miss; }
$holds query.orientation
            normal = vec3<i32>(0);
$end
$holds query.orientation
            normal[a] = -step[a];
$end
            continue;
        }
$end
$if volume.cursor
        let m = $volume.material_at(cell, &at);
$else
        let m = $volume.material(cell);
$end
        if (m != 0u) {
            var h: $type.query;
            h.t = t; h.cx = cell.x; h.cy = cell.y; h.cz = cell.z; h.material = m;
$holds query.orientation
            h.nx = f32(normal.x); h.ny = f32(normal.y); h.nz = f32(normal.z);
$end
            return h;
        }
        var best = -1;
        var bt = 0.0;
        for (var a = 0; a < 3; a++) {
            if (d[a] != 0.0) {
                let n = (f32(cell[a] + select(0, 1, step[a] > 0)) - o[a]) / d[a];
                if (best < 0 || n < bt) { best = a; bt = n; }
            }
        }
        t = bt;
        cell[best] += step[best];
        if (t > t1 || cell[best] < lo[best] || cell[best] >= hi[best]) { return miss; }
$holds query.orientation
        normal = vec3<i32>(0);
$end
$holds query.orientation
        normal[best] = -step[best];
$end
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
        inputs: vec![CHOICES.iter().fold(voxel_volume::port("volume"), |p, c| p.chooses(c))],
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
