//! A walk: steps a ray cell by cell through a voxel volume's bounds (Amanatides and Woo) and
//! stops at the first non-empty cell. Where its volume offers `empty` (is this whole box
//! empty?), its code asks it of each aligned cube of [`CUBE`] cells a side the walk enters and
//! jumps over an empty one to where the stepping would leave it, crossing the same faces at the
//! same distances (so it hits exactly what the plain walk hits); else its plain code is built.
//! Where its volume offers a cursor, the walk keeps it from one lookup to the next along the
//! ray (each lookup resuming where the last left off); else its code holds none.
use crate::edges::{
    ray_query::{self, Hit, Orient, RayQuery, Rules},
    voxel_volume::{self, VoxelVolume},
};
use mr_core::{
    Access, Choices, Component, Cursor, Domain, DynNode, FnDecl, Io, No, Off, Out, Pick, Ray, Read,
    Write, is_on,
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

/// The side of the cubes asked `empty`, in cells (`1 << SHIFT`); cubes are aligned to it.
const SHIFT: u32 = 2;
const CUBE: i32 = 1 << SHIFT;

/// The optional functions of its volume its code chooses by, in the order of its choices
/// ([`Choices`]): choice [`EMPTY`] the code asking `empty`, [`CURSOR`] the code keeping a cursor.
const CHOICES: [&str; 2] = ["empty", "cursor"];
const EMPTY: u32 = 0;
const CURSOR: u32 = 1;

/// The walk over volume `V`, its code chosen by `C` (when its node is made), with the volume's
/// bounds asked once when it is made (once a frame), not per ray.
pub struct Walk<V, C>(V, ([i32; 3], [i32; 3]), PhantomData<C>);

impl<V: VoxelVolume, C> Walk<V, C> {
    fn over(volume: V) -> Walk<V, C> {
        let bounds = volume.bounds();
        Walk(volume, bounds, PhantomData)
    }
}

impl<V: VoxelVolume, C: Choices, O: Orient> RayQuery<O> for Walk<V, C> {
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
        // The cube last asked.
        let mut asked = [i32::MIN; 3];
        let mut at = Cursor::default();
        for _ in 0..limit {
            if skip && cell.map(|v| v >> SHIFT) != asked {
                asked = cell.map(|v| v >> SHIFT);
                let clo = asked.map(|v| v << SHIFT);
                let chi = clo.map(|v| v + CUBE);
                if if cursor { self.0.empty_at(clo, chi, &mut at) } else { self.0.empty(clo, chi) } {
                    // Per axis the face crossed on leaving the cube or the bounds; the first
                    // crossed (the lowest axis on a tie, as each step chooses) ends the jump.
                    let stop = [0, 1, 2].map(|a| if step[a] > 0 { (clo[a] + CUBE).min(hi[a]) } else { clo[a].max(lo[a]) });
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
                return Some(Hit::new(t, cell, material, || normal.map(f32::from)));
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
$holds query.orientation
alias $self.Hit = HitN;
$else
alias $self.Hit = Hit;
$end
fn $self.query.cast(ray: Ray, tmax: f32) -> $self.Hit {
    var miss: $self.Hit;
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
    var asked = vec3<i32>(-2147483647 - 1);
$end
$if volume.cursor
    var at: $volume.cursor;
$end
    for (var i = 0; i < limit; i++) {
$if volume.empty
        if (any((cell >> vec3<u32>(2u)) != asked)) {
            asked = cell >> vec3<u32>(2u);
            let clo = asked << vec3<u32>(2u);
$if volume.cursor
            if ($volume.empty_at(clo, clo + vec3<i32>(4), &at)) {
$else
            if ($volume.empty(clo, clo + vec3<i32>(4))) {
$end
                var stop: vec3<i32>;
                var a = -1;
                var ta = 0.0;
                for (var x = 0; x < 3; x++) {
                    stop[x] = select(max(clo[x], lo[x]), min(clo[x] + 4, hi[x]), step[x] > 0);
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
        }
$end
$if volume.cursor
        let m = $volume.material_at(cell, &at);
$else
        let m = $volume.material(cell);
$end
        if (m != 0u) {
$holds query.orientation
            return HitN(t, cell.x, cell.y, cell.z, f32(normal.x), f32(normal.y), f32(normal.z), m);
$else
            return Hit(t, cell.x, cell.y, cell.z, m);
$end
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

/// The node; its field: whether its query's hits hold the orientation.
pub struct Node<C>(bool, PhantomData<C>);

/// Its query, for scalar code built together (the volume compiled in where the build gives it
/// as its provider's own value, the choices its volume's offers make given first) and its
/// node's own `call` alike: the walk over the volume.
#[inline]
pub fn cast<C: Choices, V: VoxelVolume>(_: C, _: &Node<C>, volume: V) -> Walk<V, C> {
    Walk::over(volume)
}

/// Its scalar code: its element function.
const SCALAR: &str = concat!(module_path!(), "::{cast}");

impl<C: Choices> DynNode for Node<C> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let volume: &voxel_volume::Value = io.input(0);
        ray_query::put(io, 0, self.0, cast(C::VALUE, self, volume.clone()));
    }
}

/// Makes its node with the choices it is given; its field: whether its query's hits hold the
/// orientation.
struct Make(bool);

impl Pick for Make {
    type Out = Box<dyn DynNode>;
    fn make<C: Choices>(self) -> Box<dyn DynNode> {
        Box::new(Node::<C>(self.0, PhantomData))
    }
}

pub fn component() -> Component {
    Component {
        doc: "Steps cell by cell through the volume's bounds to the first non-empty cell.",
        inputs: vec![CHOICES.iter().fold(voxel_volume::port("volume"), |p, c| p.chooses(c))],
        outputs: vec![ray_query::port("query")],
        knobs: vec![],
        functions: vec![FnDecl {
            name: "cast",
            domain: Domain::Open,
            reads: vec![Read::Input { input: 0, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
        }],
        new: mr_core::node_maker(|k| {
            let made = Make(k.output_holds(0, ray_query::ORIENTATION));
            mr_core::pick::<Off<Off<No>>, _, 2>(CHOICES.map(|c| k.offered(0, c)), made)
        }),
        code: vec![("wgsl", WGSL), ("scalar", SCALAR)],
        meta: &[("is", "technique")],
        known: mr_core::known_maker(mr_core::known::none),
        // It visits exactly the cells of a walk stepping face by face, from outside the bounds
        // too; in wgsl, of faces met at once, the one the device's division rounds nearer.
        cases: Rules::stepping(&["scalar"], &["wgsl"]),
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::ray_query::{Contact, Orientation, axis_hit, nearest_cell_in};
    use std::sync::Arc;

    const CELLS: [[i32; 3]; 2] = [[0, 0, 1], [1, 1, 0]];

    /// The hit of a ray in the bounds `[0, 2)` per axis holding [`CELLS`], by each walk, which
    /// must be the bits of the reference's stepping.
    fn cast(origin: [f32; 3], dir: [f32; 3]) -> Option<Hit<Orientation>> {
        let cells = CELLS.map(|c| (c, 1)).to_vec();
        let ray = Ray { origin, dir };
        let want = nearest_cell_in::<Orientation>(&cells, &ray, 1000.0, Rules { contact: Contact::Step, ..Rules::default() });
        let volume: voxel_volume::Value = Arc::new(voxel_volume::Given { bounds: ([0; 3], [2; 3]), cells });
        let plain = Walk::<_, Off<Off<No>>>::over(volume.clone());
        let got: Option<Hit<Orientation>> = plain.cast(&ray, 1000.0);
        let skipping = Walk::<_, mr_core::On<Off<No>>>::over(volume);
        let skipping: Option<Hit<Orientation>> = skipping.cast(&ray, 1000.0);
        let bits = |h: Option<Hit<Orientation>>| h.map(|h| (h.t.to_bits(), h.cell, h.orientation.0.map(f32::to_bits)));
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
                let knobs = mr_core::Knobs { offered, ..Default::default() };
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
}
