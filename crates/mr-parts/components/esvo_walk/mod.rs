//! A walk: steps a ray cell by cell through a voxel volume's bounds (Amanatides and Woo) and
//! stops at the first non-empty cell. Over the bounds it lays an implicit octree (the smallest
//! cube from the lowest cell holding them, halved down to cubes of 2 cells). Where its volume
//! offers `empty` (is this whole box empty?), it descends from the root to the cell by asking
//! it of the cube of each level below, and jumps over the first empty cube to where the
//! stepping would leave it, crossing the same faces at the same distances (so it hits exactly
//! what the plain walk hits); else its plain code is built. The cubes found not empty are
//! flags per level, as the POP of Efficient Sparse Voxel Octrees (Laine and Karras, I3D 2010)
//! keeps them: after the walk moves from a cell to another, the smallest cube holding both is
//! found by one bit operation (the highest bit in which their offsets differ), the flags of
//! the levels below it are cleared and the descent resumes from the lowest level still
//! flagged. Where its volume offers a cursor, the walk keeps it from one lookup to the next.
use crate::edges::{ray_query::{Hit, Members}, voxel_volume::{VoxelVolume, stepping::Dda}};
use crate::nodes::volume_query::walks::{self, Stepping, Walk};
use mr_core::{Choices, Component, Cursor, No, Off, Ray};

/// The origin of the cube of level `l` holding `cell`, aligned from `lo`.
#[inline]
fn origin(lo: [i32; 3], cell: [i32; 3], l: u32) -> [i32; 3] {
    [0, 1, 2].map(|a| lo[a] + (((cell[a] - lo[a]) >> l) << l))
}
/// The level of the smallest cube (aligned from `lo`) holding both cells `a` and `b`: the
/// position above the highest bit in which their offsets from `lo` differ.
#[inline]
fn shared(lo: [i32; 3], a: [i32; 3], b: [i32; 3]) -> u32 {
    let x = (0..3).fold(0, |x, i| x | ((a[i] - lo[i]) ^ (b[i] - lo[i])) as u32);
    32 - x.leading_zeros()
}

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
        // The root's level: the smallest cube from the bounds' lowest cell holding them (a cube
        // of level `l` is `1 << l` cells a side, aligned from there).
        let extent = (0..3).map(|a| hi[a] - lo[a]).max().unwrap_or(1) as u32;
        let root = (1..30).find(|&l| 1u32 << l >= extent).unwrap_or(30);
        // The flags per level (bit `l`): the cube of level `l` holding `last` was found not empty
        // (the root is taken to be); `last` is the cell they were set for.
        let mut known = 1u32 << root;
        let mut last = w.cell;
        let mut at = Cursor::default();
        for _ in 0..w.limit() {
            if walk.skips() {
                let mut found: Option<([i32; 3], [i32; 3])> = None;
                // Clear the levels below the smallest cube holding both the last cell and this
                // one, then descend by asking each level below the lowest flagged; the levels
                // not empty are flagged.
                if w.cell != last {
                    known &= !((1u32 << shared(lo, last, w.cell)) - 1);
                    last = w.cell;
                }
                let mut top = known.trailing_zeros();
                while top > 1 {
                    let l = top - 1;
                    let o = origin(lo, w.cell, l);
                    let (clo, chi) = (o, o.map(|v| v + (1 << l)));
                    if walk.empty(clo, chi, &mut at) {
                        found = Some((clo, chi));
                        break;
                    }
                    known |= 1 << l;
                    top = l;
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
    let limit = volume_dda_limit(w);
$if volume.empty
    let extent = max(hi.x - lo.x, max(hi.y - lo.y, hi.z - lo.z));
    var root = 1u;
    for (; root < 30u && (1u << root) < u32(extent); root++) {}
    var known = 1u << root;
    var last = w.cell;
$end
$if volume.cursor
    var at: $volume.cursor;
$end
    for (var i = 0; i < limit; i++) {
$if volume.empty
        var found = false;
        var clo = vec3<i32>(0);
        var chi = vec3<i32>(0);
        if (any(w.cell != last)) {
            let diff = (last - lo) ^ (w.cell - lo);
            let both = 32u - countLeadingZeros(u32(diff.x | diff.y | diff.z));
            known = known & ~((1u << both) - 1u);
            last = w.cell;
        }
        var top = countTrailingZeros(known);
        for (; top > 1u; ) {
            let l = top - 1u;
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
            known = known | (1u << l);
            top = l;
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

pub type Is<'s> = crate::nodes::volume_query::VolumeQuery<'s>;

pub fn component() -> Component {
    walks::component(
        "Steps through the volume's bounds to the first non-empty cell, descending an implicit octree by the volume's empty-cube function with flags per level cleared by the POP bit operation.",
        vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{Node::cast}"))],
        |_| Steps,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::{
        ray_query::{Contact, Full, Orientation, RayQuery, Rules, Set, axis_hit, nearest_cell_in},
        voxel_volume,
    };
    use mr_core::On;
    use crate::same_bits::same_bits;

    const CELLS: [[i32; 3]; 2] = [[0, 0, 1], [1, 1, 0]];

    /// A volume of given cells whose `empty` is exact ([`voxel_volume::Given`] alone says it
    /// cannot tell, and nothing would be skipped).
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

    fn bits(h: Option<Hit<Full>>) -> Option<(u32, [i32; 3], [u32; 3])> {
        h.map(|h| (h.t.to_bits(), h.cell, h.part::<Orientation>().map(f32::to_bits)))
    }

    /// The walk over cells in bounds, with empty on and off.
    fn walks(bounds: ([i32; 3], [i32; 3]), cells: &[([i32; 3], u16)], ray: &Ray) -> [Option<Hit<Full>>; 2] {
        let given = voxel_volume::Given { bounds, cells: cells.to_vec() };
        let plain: Walk<_, _, Off<Off<No>>> = Walk::over(voxel_volume::Given { bounds, cells: cells.to_vec() }, Steps);
        let skipping: Walk<_, _, On<Off<No>>> = Walk::over(Exact(given), Steps);
        [plain.cast(ray, 1000.0), skipping.cast(ray, 1000.0)]
    }

    fn cast(origin: [f32; 3], dir: [f32; 3]) -> Option<Hit<Full>> {
        let cells = CELLS.map(|c| (c, 1)).to_vec();
        let ray = Ray { origin, dir };
        let want = nearest_cell_in(&cells, &ray, 1000.0, Rules { contact: Contact::Step, ..Rules::default() }, Full::NONE);
        let [plain, skipping] = walks(([0; 3], [2; 3]), &cells, &ray);
        assert_eq!(bits(plain), bits(want), "{ray:?}");
        assert_eq!(bits(skipping), bits(want), "{ray:?}, skipping");
        plain
    }

    /// The smallest cube holding both cells: [3,0,0] and [4,0,0] differ in bits 0..=2 of their
    /// offsets (3 ^ 4 = 7), so they share only the cube of 8 cells (level 3).
    #[test]
    fn the_smallest_cube_holding_two_cells() {
        assert_eq!(shared([0; 3], [3, 0, 0], [4, 0, 0]), 3);
        assert_eq!(shared([0; 3], [2, 0, 0], [3, 0, 0]), 1);
        assert_eq!(shared([1, 1, 1], [3, 2, 6], [3, 2, 5]), 1);
        assert_eq!(shared([0; 3], [0, 5, 1], [4, 0, 0]), 3);
    }

    /// Over made cells and rays, bit for bit the reference's stepping, with empty on and off.
    #[test]
    fn made_volumes_give_the_references_bits() {
        let answers = same_bits(
            3000,
            11,
            |m, _| (m.cells([0; 3], [8; 3], 1, 4, 5), m.ray_at([0; 3], [8; 3])),
            |(cells, ray)| {
                let [plain, skipping] = walks(([0; 3], [8; 3]), cells, ray);
                assert_eq!(bits(plain), bits(skipping), "{ray:?}, skipping");
                bits(plain)
            },
            |(cells, ray)| {
                bits(nearest_cell_in(cells, ray, 1000.0, Rules { contact: Contact::Step, ..Rules::default() }, Full::NONE))
            },
        );
        let hits = answers.iter().filter(|a| a.is_some()).count();
        assert!(hits * 10 > answers.len() && hits * 10 < answers.len() * 9, "{hits} of {}", answers.len());
    }

    #[test]
    fn a_ray_starting_on_the_face_of_the_bounds() {
        assert_eq!(cast([0.5, 0.5, 2.0], [0.0, 0.0, -1.0]), Some(axis_hit(-0.0, [0, 0, 1], [0, 0, 1], 1)));
        assert_eq!(cast([0.5, 0.5, 2.0], [0.0, 0.0, 1.0]), None);
        assert_eq!(cast([0.5, 0.5, 2.0], [0.25, 0.0, 0.0]), None);
        assert_eq!(cast([1.5, 1.5, 0.0], [0.0, 0.0, 1.0]), Some(axis_hit(0.0, [1, 1, 0], [0, 0, 0], 1)));
    }

    #[test]
    fn a_ray_entering_the_bounds_through_an_edge() {
        assert_eq!(cast([3.0, 3.0, 0.5], [-1.0, -1.0, 0.0]), Some(axis_hit(1.0, [1, 1, 0], [0, 1, 0], 1)));
        assert_eq!(cast([1.0, -1.0, 1.5], [-1.0, 1.0, 0.0]), None);
    }
}
