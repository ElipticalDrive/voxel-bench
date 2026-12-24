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
use crate::edges::{ray_query::{Hit, Members}, voxel_volume::{VoxelVolume, stepping::Dda}};
use crate::nodes::volume_query::walks::{self, Stepping, Walk};
use mr_core::{Choices, Component, Cursor, No, Off, Ray};

/// The shifts of the squares asked, largest first: sides 16, 8, 4, 2 and 1 columns; squares are
/// aligned to their side.
const SHIFTS: [u32; 5] = [4, 3, 2, 1, 0];

/// How it steps.
#[derive(Clone, Copy)]
pub struct Steps;

impl Stepping for Steps {
    const CHOOSES: &'static [&'static str] = &["empty", "cursor"];
    type Shape = Off<Off<No>>;
    fn find<V: VoxelVolume, C: Choices, O: Members>(
        walk: &Walk<V, Self, C>,
        ray: &Ray,
        tmax: f32,
        none: O,
    ) -> Option<Hit<O>> {
        let (lo, hi) = walk.bounds;
        let mut w = Dda::enter(ray, lo, hi, tmax)?;
        let (o, d) = (ray.origin, ray.dir);
        // The square last asked at each level.
        let mut asked = [[i32::MIN; 2]; SHIFTS.len()];
        let mut at = Cursor::default();
        for _ in 0..w.limit() {
            if walk.skips() {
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
                    if walk.empty(clo, chi, &mut at) {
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
            let material = walk.material(cell, &mut at);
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
    let lo = w.lo;
    let hi = w.hi;
    let o = ray.origin;
    let d = ray.dir;
    let limit = volume_dda_limit(w);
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
            return $self.hit(w, m);
        }
        w = volume_dda_step(w, ray);
        if (!w.inside) { return miss; }
    }
    return miss;
}
"
);

/// Its node, of the choices `C`.
pub type Node<C> = walks::Node<Steps, C>;

pub fn component() -> Component {
    walks::component(
        "Steps through the volume's bounds to the first non-empty cell, jumping squares of 16 to 1 columns as tall as the ray passes over them, asked empty largest first.",
        vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{Node::cast}"))],
        |_| Steps,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::{
        ray_query::{Contact, Full, Orientation, RayQuery, Rules, Set, nearest_cell_in},
        voxel_volume,
    };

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
                let want = nearest_cell_in(&cells, &ray, 1000.0, rules, Full::NONE);
                let plain: Option<Hit<Full>> = Walk::<_, _, Off<Off<No>>>::over(&volume, Steps).cast(&ray, 1000.0);
                let before = volume.1.get();
                let skipping: Option<Hit<Full>> = Walk::<_, _, mr_core::On<Off<No>>>::over(&volume, Steps).cast(&ray, 1000.0);
                skipped += volume.1.get() - before;
                let bits = |h: Option<Hit<Full>>| h.map(|h| (h.t.to_bits(), h.cell, h.part::<Orientation>().map(f32::to_bits)));
                assert_eq!(bits(plain), bits(want), "{ray:?}");
                assert_eq!(bits(skipping), bits(want), "{ray:?}, skipping");
            }
        }
        assert!(skipped > 300, "skipped {skipped} boxes");
    }
}
