//! A max-height mip march: steps a ray cell by cell through a voxel volume's bounds (Amanatides
//! and Woo) and stops at the first non-empty cell. Where its volume offers `empty` (is this
//! whole box empty?), it asks it, largest first, of the aligned squares of 16, 8, 4, 2 and 1
//! columns a side holding the column it stands over (each square asked once, as the walk first
//! enters it), each box as tall as the heights the ray passes while over the square (from its
//! cell to its height where it leaves the square or the bounds, one cell more each way), and
//! jumps over the first empty one to where the stepping would leave it, crossing the same faces
//! at the same distances (so it hits exactly what the plain walk hits). Over a heightfield
//! keeping max-height mipmaps (each square's highest top and lowest bottom) a ray passing above
//! a square's highest column skips it whole; over a volume not offering `empty` its plain walk
//! is built. Where its volume offers a cursor, the walk keeps it from one lookup to the next.
use crate::edges::{
    ray_query::{self, Hit, Set, RayQuery, Rules},
    voxel_volume::{self, VoxelVolume, stepping::{self, Dda}},
};
use mr_core::{
    Access, Choices, Component, Cursor, Domain, DynNode, FnDecl, Io, No, Off, Out, Pick, Ray, Read,
    Write, is_on,
};
use std::marker::PhantomData;

/// The shifts of the squares asked, largest first: sides 16, 8, 4, 2 and 1 columns; squares are
/// aligned to their side.
const SHIFTS: [u32; 5] = [4, 3, 2, 1, 0];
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

/// The walk over volume `V`, its code chosen by `C` (when its node is made), with the volume's
/// bounds asked once when it is made (once a frame), not per ray.
pub struct Walk<V, C>(V, ([i32; 3], [i32; 3]), PhantomData<C>);

impl<V: VoxelVolume, C> Walk<V, C> {
    fn over(volume: V) -> Walk<V, C> {
        let bounds = volume.bounds();
        Walk(volume, bounds, PhantomData)
    }
}

impl<V: VoxelVolume, C: Choices, O: Set> RayQuery<O> for Walk<V, C> {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>> {
        let (skip, cursor) = const { (is_on::<C>(EMPTY), is_on::<C>(CURSOR)) };
        let (lo, hi) = self.1;
        let mut w = Dda::enter(ray, lo, hi, tmax)?;
        let (o, d) = (ray.origin, ray.dir);
        // The square last asked at each level.
        let mut asked = [[i32::MIN; 2]; SHIFTS.len()];
        let mut at = Cursor::default();
        for _ in 0..w.limit() {
            if skip {
                let mut found: Option<([i32; 3], [i32; 3])> = None;
                for (l, &shift) in SHIFTS.iter().enumerate() {
                    let origin = [w.cell[0] >> shift, w.cell[2] >> shift];
                    if origin == asked[l] {
                        continue;
                    }
                    asked[l] = origin;
                    let mut clo = [origin[0] << shift, 0, origin[1] << shift];
                    let mut chi = [(origin[0] + 1) << shift, 0, (origin[1] + 1) << shift];
                    // Where the ray leaves the square or the bounds, and its height there.
                    let out = [0, 2].map(|a| w.face(a, if w.step[a] > 0 { chi[a].min(hi[a]) } else { clo[a].max(lo[a]) }));
                    let out = out.into_iter().fold(w.t_out, f32::min);
                    let y = if d[1] == 0.0 {
                        w.cell[1]
                    } else {
                        (o[1] + d[1] * out).floor().clamp(lo[1] as f32 - 1.0, hi[1] as f32) as i32
                    };
                    clo[1] = w.cell[1].min(y).saturating_sub(1);
                    chi[1] = w.cell[1].max(y).saturating_add(2);
                    if is_empty(&self.0, cursor, clo, chi, &mut at) {
                        found = Some((clo, chi));
                        break;
                    }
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
    let o = ray.origin;
    let d = ray.dir;
    let limit = (hi.x - lo.x) + (hi.y - lo.y) + (hi.z - lo.z) + 1;
$if volume.empty
    var asked: array<vec2<i32>, 5>;
    for (var l = 0; l < 5; l++) { asked[l] = vec2<i32>(-2147483647 - 1); }
$end
$if volume.cursor
    var at: $volume.cursor;
$end
    for (var i = 0; i < limit; i++) {
$if volume.empty
        var found = false;
        var clo = vec3<i32>(0);
        var chi = vec3<i32>(0);
        for (var l = 0; l < 5; l++) {
            let shift = u32(4 - l);
            let origin = vec2<i32>(w.cell.x, w.cell.z) >> vec2<u32>(shift);
            if (all(origin == asked[l])) { continue; }
            asked[l] = origin;
            clo = vec3<i32>(origin.x << shift, 0, origin.y << shift);
            chi = vec3<i32>((origin.x + 1) << shift, 0, (origin.y + 1) << shift);
            var out = w.t_out;
            for (var x = 0; x < 3; x += 2) {
                if (d[x] != 0.0) {
                    out = min(out, (f32(select(max(clo[x], lo[x]), min(chi[x], hi[x]), w.step[x] > 0)) - o[x]) / d[x]);
                }
            }
            var y = w.cell.y;
            if (d.y != 0.0) { y = i32(clamp(floor(o.y + d.y * out), f32(lo.y) - 1.0, f32(hi.y))); }
            clo.y = min(w.cell.y, y) - 1;
            chi.y = max(w.cell.y, y) + 2;
            var is_empty = false;
$if volume.cursor
            is_empty = $volume.empty_at(clo, chi, &at);
$else
            is_empty = $volume.empty(clo, chi);
$end
            if (is_empty) { found = true; break; }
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
pub struct Node<C>(u32, PhantomData<C>);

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

/// Makes its node with the choices it is given; its field: the parts its query's hits hold.
struct Make(u32);

impl Pick for Make {
    type Out = Box<dyn DynNode>;
    fn make<C: Choices>(self) -> Box<dyn DynNode> {
        Box::new(Node::<C>(self.0, PhantomData))
    }
}

pub fn component() -> Component {
    Component {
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
            "Steps through the volume's bounds to the first non-empty cell, jumping squares of 16 to 1 columns as tall as the ray passes over them, asked empty largest first.",
            mr_core::node_maker(|k| {
                let made = Make(ray_query::held_out(k, 0));
                mr_core::pick::<Off<Off<No>>, _, 2>(CHOICES.map(|c| k.offered(0, c)), made)
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::ray_query::{Contact, Full, Orientation, nearest_cell_in};

    /// Cells with an exact `empty`, and counting the boxes it said empty.
    struct Exact(voxel_volume::Given, std::cell::Cell<u32>);

    impl VoxelVolume for Exact {
        fn bounds(&self) -> ([i32; 3], [i32; 3]) {
            self.0.bounds
        }
        fn material(&self, cell: [i32; 3]) -> u16 {
            self.0.material(cell)
        }
        fn empty(&self, lo: [i32; 3], hi: [i32; 3]) -> bool {
            let (a, b) = ([0, 1, 2].map(|i| lo[i].max(self.0.bounds.0[i])), [0, 1, 2].map(|i| hi[i].min(self.0.bounds.1[i])));
            let empty = !self.0.cells.iter().any(|(c, _)| (0..3).all(|i| (a[i]..b[i]).contains(&c[i])));
            self.1.set(self.1.get() + empty as u32);
            empty
        }
    }

    /// Over a few thousand random rays (some along the axes, some from cell corners, so faces
    /// are met at once) through random heightfields, the march with `empty` and without it hit
    /// what the references' stepping hits, bit for bit, and the march skips boxes.
    #[test]
    fn it_hits_what_the_stepping_hits() {
        let mut s = 0x1234_5679_u32;
        let mut next = |n: u32| {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            s % n
        };
        let mut skipped = 0;
        for _ in 0..30 {
            let mut cells = vec![];
            for z in 0..20 {
                for x in 0..20 {
                    if next(4) > 0 {
                        let top = next(6) as i32;
                        cells.extend((0..=top).map(|y| ([x - 4, y, z - 7], 1 + next(3) as u16)));
                    }
                }
            }
            cells.sort_by_key(|(c, _)| [c[2], c[1], c[0]]);
            let given = voxel_volume::Given { bounds: ([-4, 0, -7], [16, 7, 13]), cells: cells.clone() };
            let volume = Exact(given, Default::default());
            for k in 0..100 {
                let mut f = |n: u32| next(n) as f32 - n as f32 / 2.0;
                let mut origin = [f(48), f(24) + 12.0, f(48)];
                let mut dir = [f(16), f(16), f(16)];
                let eighths = [f(8), f(8), f(8)];
                if k % 3 != 0 {
                    origin = [0, 1, 2].map(|i| origin[i] + eighths[i] / 8.0);
                }
                if k % 5 == 0 {
                    dir[next(3) as usize] = 0.0;
                }
                let ray = Ray { origin, dir };
                let rules = Rules { contact: Contact::Step, ..Rules::default() };
                let want = nearest_cell_in::<Full>(&cells, &ray, 1000.0, rules);
                let plain: Option<Hit<Full>> = Walk::<_, Off<Off<No>>>::over(&volume).cast(&ray, 1000.0);
                let before = volume.1.get();
                let skipping: Option<Hit<Full>> = Walk::<_, mr_core::On<Off<No>>>::over(&volume).cast(&ray, 1000.0);
                skipped += volume.1.get() - before;
                let bits = |h: Option<Hit<Full>>| h.map(|h| (h.t.to_bits(), h.cell, h.part::<Orientation>().map(f32::to_bits)));
                assert_eq!(bits(plain), bits(want), "{ray:?}");
                assert_eq!(bits(skipping), bits(want), "{ray:?}, skipping");
            }
        }
        assert!(skipped > 300, "skipped {skipped} boxes");
    }
}
