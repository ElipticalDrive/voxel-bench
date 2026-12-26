//! A ray query: asked along a ray, answers with the first hit.
//!
//! A hit tells where along the ray it is, what was hit and the place: its `material` (never 0:
//! stored, material 0 means nothing was hit, [`Hit::MISS`]) and its `cell`, the cell of space
//! holding the point of the hit taken just behind the surface along the ray ([`cell_behind`]):
//! for a voxel the cell hit, for anything else the same rule from its hit point, so no reader
//! asks who made a hit. Further parts are given on demand ([`PARTS`]): held only on the edges
//! whose readers state they read them, computed only by the providers of those. Which a hit
//! holds is its type ([`Hit`]`<S>`, `S` a [`Set`] of the declared parts, [`Full`] all, [`Plain`]
//! none); a provider gives each part it states it gives by its own builder call
//! ([`Hit::with`], [`Hit::orientation`]), which computes nothing where the part is not held.
//! The place on the face ([`Place`]), the ray's direction ([`Direction`]) and its footprint
//! ([`Footprint`]) are given by whoever casts the rays ([`CAST`]), the place from the hit's
//! orientation, the footprint from the camera's cast ([`cast_placed`], [`placed_wgsl`]), and
//! never asked of a query.
//!
//! Code per set held: scalar element functions by [`holdings`] (one generic type over the sets of
//! the declared parts, [`holdings_code`] naming the one the ports' holdings choose), node objects
//! by [`run`] or [`put`] over the held bits; in WGSL the hit's struct is the port's element
//! (`$type.PORT`, fields by name: `t`, `cx`, `cy`, `cz`, each part's, `material`; a part not
//! given is zero), and `$as.PORT.FROM(h)` keeps of a hit what PORT's holds.
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use crate::cone::{Cast, Cone};
use crate::spot::{InPicture, Spot};
use crate::indirect::Indirect;

use mr_core::{ApiType, Category, Difference, Element, ElementPart, Family, Field, Io, Knobs, Number, Parts, Port, Ray, Stored, TypePart, math::{self, rounding_steps}};

pub use mr_core::{Members, Set};

/// The part of a hit given on demand: the surface's orientation where the ray met it.
pub const ORIENTATION: &str = "orientation";
/// The part of a hit given on demand: the place on the face where the ray met it ([`Place`]).
pub const PLACE: &str = "place";
/// The part of a hit given on demand: the direction of the ray it was met along ([`Direction`]).
pub(crate) const DIRECTION: &str = "direction";
/// The part of a hit given on demand: the footprint of the ray it was met along ([`Footprint`]).
pub(crate) const FOOTPRINT: &str = "footprint";
/// The part of a hit given on demand: where the ray leaves what it hit ([`Exit`]).
pub(crate) const EXIT: &str = "exit";
/// The part of a hit given on demand: the weights of the corners of the triangle met and its
/// index ([`Weights`]).
pub(crate) const WEIGHTS: &str = "weights";
/// The part of a hit given on demand: its place in the world's texture map ([`Mapped`]).
pub(crate) const MAPPED: &str = "mapped";
/// The parts whoever casts the rays gives itself ([`Hit::placed`], [`placed_wgsl`]), never asked
/// of the query it casts them into.
const CAST: [&str; 3] = [PLACE, DIRECTION, FOOTPRINT];
/// The kind of difference of a hit of another cell or material, or a hit for a miss.
pub(crate) const WRONG_CELL: &str = "wrong cell";
/// The kind of difference of a hit at the same distance in the same cell naming another triangle
/// ([`Weights`]' id).
const WRONG_TRIANGLE: &str = "wrong triangle";

/// The orientation, as a part of hits: the outward unit normal (all zero where the ray starts
/// inside a cell).
pub struct Orientation;

impl ElementPart for Orientation {
    const PART: TypePart = TypePart {
        name: ORIENTATION,
        doc: "the outward unit normal of the surface where the ray met it, on the side the ray came from (a voxel's face axis, a triangle's plane); all zero where the ray starts inside a cell",
        needs: &[],
    };
    type Value = [f32; 3];
    const NONE: [f32; 3] = [0.0; 3];
    const FIELDS: &'static [(&'static str, Number)] = &[("nx", Number::F32), ("ny", Number::F32), ("nz", Number::F32)];
    #[inline]
    fn write(v: &[f32; 3], out: &mut Vec<u32>) {
        out.extend(v.map(f32::to_bits));
    }
    #[inline]
    fn read(w: &[u32]) -> [f32; 3] {
        [f32::from_bits(w[0]), f32::from_bits(w[1]), f32::from_bits(w[2])]
    }
    /// In steps of [`math::UNIT_STEP`] (2^-24, absolute: the most of its three components'
    /// differences, rounded up to whole steps).
    fn differ(a: &[f32; 3], b: &[f32; 3]) -> Option<Difference> {
        (a.map(f32::to_bits) != b.map(f32::to_bits)).then(|| Difference { kind: ORIENTATION, steps: Some(math::unit_steps(a, b).max(1)) })
    }
}

/// Where the ray leaves what it hit, as a part of hits: the distance along the ray, in units of
/// its direction, at which it comes out of the thing met (a cell's far side; a thing of no
/// thickness, its `t`). A query repeated from there meets what lies behind it.
pub struct Exit;

impl ElementPart for Exit {
    const PART: TypePart = TypePart {
        name: EXIT,
        doc: "the distance along the ray at which it leaves what it hit (a cell's far side, a thing of no thickness its t); 0 on a miss",
        needs: &[],
    };
    type Value = f32;
    const NONE: f32 = 0.0;
    const FIELDS: &'static [(&'static str, Number)] = &[("exit", Number::F32)];
    #[inline]
    fn write(v: &f32, out: &mut Vec<u32>) {
        out.push(v.to_bits());
    }
    #[inline]
    fn read(w: &[u32]) -> f32 {
        f32::from_bits(w[0])
    }
    /// In rounding steps of the larger of the two.
    fn differ(a: &f32, b: &f32) -> Option<Difference> {
        (a.to_bits() != b.to_bits()).then(|| Difference { kind: EXIT, steps: Some(rounding_steps(*a, *b).max(1)) })
    }
}

/// The place in the world's texture map, as a part of hits ([`InPicture`]): of a hit on a triangle
/// holding coordinates, by them; a hit stating none (a block's) is read by its material and side.
/// Given by a node knowing the mesh a query meets, so a reader of a texture needs neither the mesh
/// nor to know what was hit.
pub struct Mapped;

impl ElementPart for Mapped {
    const PART: TypePart = TypePart {
        name: MAPPED,
        doc: "the place in the world's texture map the hit states: the texture's number plus two (tex; 1: showing none, 0: not stated, read by material and side), the coordinates there in the picture's own units (tu, tv) and how far each goes at most per unit of the world along the surface (su, sv)",
        needs: &[],
    };
    type Value = InPicture;
    const NONE: InPicture = InPicture::NONE;
    const FIELDS: &'static [(&'static str, Number)] =
        &[("tex", Number::U32), ("tu", Number::F32), ("tv", Number::F32), ("su", Number::F32), ("sv", Number::F32)];
    #[inline]
    fn write(v: &InPicture, out: &mut Vec<u32>) {
        out.push(v.picture);
        out.extend([v.at, v.stretch].as_flattened().iter().map(|c| c.to_bits()));
    }
    #[inline]
    fn read(w: &[u32]) -> InPicture {
        let f = |k: usize| f32::from_bits(w[k]);
        InPicture { picture: w[0], at: [f(1), f(2)], stretch: [f(3), f(4)] }
    }
    /// Another picture; else the larger of the coordinates' difference, as the place
    /// ([`pair_steps`]), and the stretch's in rounding steps.
    fn differ(a: &InPicture, b: &InPicture) -> Option<Difference> {
        if a.picture != b.picture {
            return Some(Difference { kind: MAPPED, steps: None });
        }
        let stretch = (0..2).map(|k| rounding_steps(a.stretch[k], b.stretch[k])).max();
        let steps = pair_steps(a.at, b.at).max(stretch.filter(|s| *s > 0));
        steps.map(|steps| Difference { kind: MAPPED, steps: Some(steps) })
    }
}

/// [`crate::featured::MESH_TEXTURES`] as a member of the set of features a node is made with
/// (`crate::featured`): its hits, or those it reads, hold their place in the texture map.
pub struct MeshTextured;

impl ElementPart for MeshTextured {
    const PART: TypePart = crate::featured::part(crate::featured::MESH_TEXTURES);
    type Value = ();
    const NONE: () = ();
}

/// What a query is asked with by one weighing what a triangle's corners hold: the parts of `none`
/// and the weights ([`Weights`]).
#[inline]
pub fn with_weights<S: Members>(none: S) -> Held {
    Held::new(none.bits() | const { bit(WEIGHTS) })
}

/// Where `ray` leaves the cell `cell`: its far side along the ray, the nearest of the planes
/// it leaves the cell's slab by on each axis it moves along (infinite where it moves along
/// none). What a hit's [`Exit`] follows from: the same in WGSL ([`FOLLOWS_WGSL`]). A hit on a
/// box of merged cells holds the one cell met, so its exit is that cell's: the query asked
/// again from there starts inside the box and meets its next cell, as a walk of cells does.
#[inline]
pub(crate) fn exit_of(ray: &Ray, cell: [i32; 3]) -> f32 {
    (0..3).filter(|&a| ray.dir[a] != 0.0).fold(f32::INFINITY, |m, a| {
        let side = cell[a] as f32 + if ray.dir[a] > 0.0 { 1.0 } else { 0.0 };
        m.min((side - ray.origin[a]) / ray.dir[a])
    })
}

/// Where `ray`, starting within the cell `cell`, came into it: how far behind its origin (a `t` of at
/// most 0) and the orientation of the face, the nearest of the planes it came into the cell's slab
/// by on each axis it moves along; none where it moves along none.
#[inline]
pub(crate) fn entry_of(ray: &Ray, cell: [i32; 3]) -> Option<(f32, [f32; 3])> {
    let planes = (0..3).filter(|&a| ray.dir[a] != 0.0).map(|a| {
        let side = cell[a] as f32 + if ray.dir[a] > 0.0 { 0.0 } else { 1.0 };
        ((side - ray.origin[a]) / ray.dir[a], a)
    });
    planes.max_by(|a, b| a.0.total_cmp(&b.0)).map(|(t, a)| (t.min(0.0), face(Some(a), ray.dir)))
}

/// The parts of a hit that follow from what every hit holds (its cell and the ray), given by
/// the type where a query does not give them ([`mr_core::Follows`], [`Hit::followed`]): where
/// the ray leaves the hit's cell ([`Exit`]), and that it states no place in the texture map
/// ([`Mapped`], its value of none: its material and side say it). A query whose hits are not
/// cells (a thin triangle's) gives them itself.
const FOLLOWS: mr_core::Follows = mr_core::Follows { parts: &[EXIT, MAPPED], native: followed, code: &[("wgsl", FOLLOWS_WGSL)] };

/// [`FOLLOWS`] in WGSL: around a query's `cast`, its hit given what follows ([`Hit::followed`],
/// [`exit_of`]).
const FOLLOWS_WGSL: &str = "// A query's hit given what follows from it (ray_query::Hit::followed).
fn $self.PORT.given_cast(ray: Ray, tmax: f32) -> $type.PORT {
    var h = $self.PORT.cast(ray, tmax);
$holds PORT.exit
    if (h.material != 0u) {
        let side = vec3<f32>(vec3<i32>(h.cx, h.cy, h.cz)) + select(vec3<f32>(0.0), vec3<f32>(1.0), ray.dir > vec3<f32>(0.0));
        let far = (side - ray.origin) / ray.dir;
        var out = 3.4028235e38;
        if (ray.dir.x != 0.0) { out = min(out, far.x); }
        if (ray.dir.y != 0.0) { out = min(out, far.y); }
        if (ray.dir.z != 0.0) { out = min(out, far.z); }
        h.exit = out;
    }
$end
    return h;
}
";

/// The bit of part `name` among the parts of hits ([`PARTS`]).
const fn bit(name: &str) -> u32 {
    let mut k = 0;
    while !mr_core::named(name, PARTS[k].name) {
        k += 1;
    }
    1 << k
}

/// A query whose hits are given what follows of the parts whose bits are set ([`FOLLOWS`]).
pub struct Followed<Q>(pub Q, pub u32);

impl<Q: Finds> Finds for Followed<Q> {
    #[inline]
    fn find<S: Members>(&self, ray: &Ray, tmax: f32, none: S) -> Option<Hit<S>> {
        self.0.find(ray, tmax, none).map(|h| h.followed(ray, self.1))
    }
}

/// `q` giving what follows of the parts whose bits are set in `bits`: for built code, the
/// scalar `given` of [`FOLLOWS`].
#[inline]
pub fn given<Q: Finds>(q: Q, bits: u32) -> Followed<Q> {
    Followed(q, bits)
}

/// The query `v` (natively) giving what follows of the parts whose bits are set in `bits`.
fn followed(v: &mr_core::Value, bits: u32) -> mr_core::Value {
    let query = v.downcast_ref::<Value>().expect("a ray query").clone();
    // Nothing is computed for the other parts: their values are those of none.
    Box::new(if bits & const { bit(EXIT) } == 0 { query } else { Arc::new(Followed(query, bits)) })
}

/// The weights of a triangle's corners where the ray met it, and the triangle, as a part of hits:
/// `[w1, w2]` the weights of its second and third corner (the first's `1 - w1 - w2`), the point
/// met in the triangle's plane as the corners weighted so (its barycentric coordinates, as
/// [`crate::edges::triangles::reference::weights`] defines them), and the triangle's id: its index
/// in the list met plus one, 0 where no triangle was met (so a field joining hits on blocks and
/// on triangles tells them apart without a further part). Over copies of a mesh of n triangles
/// the list is theirs, copy by copy: c·n + k + 1 is triangle k under copy c, so what the mesh
/// holds per corner is found at (id - 1) mod n. Given by queries over triangles alone (a hit on
/// anything else gives none), so a reader finds a place in what the triangle holds per corner without asking who made it.
pub struct Weights;

/// The value of [`Weights`]: the weights of the triangle's second and third corner and its id
/// (laid out as its words: `#[repr(C)]`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct Weighed(pub [f32; 2], pub u32);

impl From<([f32; 2], u32)> for Weighed {
    fn from((w, id): ([f32; 2], u32)) -> Weighed {
        Weighed(w, id)
    }
}

impl ElementPart for Weights {
    const PART: TypePart = TypePart {
        name: WEIGHTS,
        doc: "the weights of the second and third corner of the triangle met at the point met (the first's 1 - w1 - w2) and the triangle's id, its index in its list plus one; all zero (id 0) where no triangle was met; the weights compared in steps of 2^-24, as the place",
        needs: &[],
    };
    type Value = Weighed;
    const NONE: Weighed = Weighed([0.0; 2], 0);
    const FIELDS: &'static [(&'static str, Number)] = &[("w1", Number::F32), ("w2", Number::F32), ("id", Number::U32)];
    #[inline]
    fn write(v: &Weighed, out: &mut Vec<u32>) {
        out.extend(v.0.map(f32::to_bits));
        out.push(v.1);
    }
    #[inline]
    fn read(w: &[u32]) -> Weighed {
        Weighed([f32::from_bits(w[0]), f32::from_bits(w[1])], w[2])
    }
    /// In steps of [`math::UNIT_STEP`], as the place ([`pair_steps`]): the weights are sums of
    /// products of the size of 1 rounded in its steps, so a weight near 0 (a point near an edge)
    /// counts by 1, not by its own finer steps. The weights in another triangle are not compared:
    /// the hit tells another triangle met (its measure, [`WRONG_TRIANGLE`]).
    fn differ(a: &Weighed, b: &Weighed) -> Option<Difference> {
        if a.1 != b.1 {
            return None;
        }
        pair_steps(a.0, b.0).map(|steps| Difference { kind: WEIGHTS, steps: Some(steps) })
    }
}

/// The place on the face, as a part of hits: where on the face of its cell the ray met it, `[u,
/// v]` each 0 to 1 ([`place`]). Given by whoever casts the ray, from the hit's orientation, so
/// every query giving the orientation gives it through its caster.
pub struct Place;

impl ElementPart for Place {
    const PART: TypePart = TypePart {
        name: PLACE,
        doc: "where on the face of its cell the ray met it, u across and v down the side as seen from outside, each 0 to 1 (by the orientation; none: as facing up)",
        needs: &[ORIENTATION],
    };
    type Value = [f32; 2];
    const NONE: [f32; 2] = [0.0; 2];
    const FIELDS: &'static [(&'static str, Number)] = &[("u", Number::F32), ("v", Number::F32)];
    #[inline]
    fn write(v: &[f32; 2], out: &mut Vec<u32>) {
        out.extend(v.map(f32::to_bits));
    }
    #[inline]
    fn read(w: &[u32]) -> [f32; 2] {
        [f32::from_bits(w[0]), f32::from_bits(w[1])]
    }
    /// In steps of [`math::UNIT_STEP`], as the orientation.
    fn differ(a: &[f32; 2], b: &[f32; 2]) -> Option<Difference> {
        pair_steps(*a, *b).map(|steps| Difference { kind: PLACE, steps: Some(steps) })
    }
}

/// How far apart two pairs of numbers of the size of 1 are, in steps of [`math::UNIT_STEP`] (at
/// least 1 where they differ at all); none where they are the same.
fn pair_steps(a: [f32; 2], b: [f32; 2]) -> Option<u64> {
    let (a3, b3) = ([a[0], a[1], 0.0], [b[0], b[1], 0.0]);
    (a.map(f32::to_bits) != b.map(f32::to_bits)).then(|| math::unit_steps(&a3, &b3).max(1))
}

/// The ray's direction, as a part of hits: the direction of the ray the hit was met along, as
/// cast (in its own length: `t` counts in it). Given by whoever casts the ray, so a reader needs
/// no camera to know where the ray went (as a medium varying in space does).
pub struct Direction;

impl ElementPart for Direction {
    const PART: TypePart = TypePart {
        name: DIRECTION,
        doc: "the direction of the ray the hit was met along, as cast (t counts in its length); all zero on a miss",
        needs: &[],
    };
    type Value = [f32; 3];
    const NONE: [f32; 3] = [0.0; 3];
    const FIELDS: &'static [(&'static str, Number)] = &[("dx", Number::F32), ("dy", Number::F32), ("dz", Number::F32)];
    #[inline]
    fn write(v: &[f32; 3], out: &mut Vec<u32>) {
        out.extend(v.map(f32::to_bits));
    }
    #[inline]
    fn read(w: &[u32]) -> [f32; 3] {
        [f32::from_bits(w[0]), f32::from_bits(w[1]), f32::from_bits(w[2])]
    }
    /// In steps of [`math::UNIT_STEP`] of its length (the most of its three components'
    /// differences over the longer one's largest component, rounded up to whole steps), so a
    /// component near zero counts by the whole direction, not by its own size.
    fn differ(a: &[f32; 3], b: &[f32; 3]) -> Option<Difference> {
        let size = (0..3).map(|k| f64::from(a[k].abs().max(b[k].abs()))).fold(0.0, f64::max);
        let most = (0..3).map(|k| (f64::from(a[k]) - f64::from(b[k])).abs()).fold(0.0, f64::max);
        let steps = if size > 0.0 && size.is_finite() { (most / size / math::UNIT_STEP).ceil() as u64 } else { 1 };
        (a.map(f32::to_bits) != b.map(f32::to_bits)).then(|| Difference { kind: DIRECTION, steps: Some(steps.max(1)) })
    }
}

/// The ray's footprint, as a part of hits: the [`Cone`] of the ray the hit was met along, as its
/// camera stated it (its width where it starts and its spread per unit of distance), so a
/// reader of a texture by its levels needs no camera to know how wide the ray is at the hit.
/// Read only with the feature footprint ([`crate::featured::FOOTPRINT`]); its value of none,
/// zero width, a sample at a point.
pub struct Footprint;

impl ElementPart for Footprint {
    const PART: TypePart = TypePart {
        name: FOOTPRINT,
        doc: "the footprint of the ray the hit was met along, as its camera stated it: its width where it starts (fw) and how much wider it grows per unit of distance (fs), in units of the world; zero (a sample at a point) on a miss or for a ray no camera made",
        needs: &[],
    };
    type Value = Cone;
    const NONE: Cone = Cone::POINT;
    const FIELDS: &'static [(&'static str, Number)] = &[("fw", Number::F32), ("fs", Number::F32)];
    #[inline]
    fn write(v: &Cone, out: &mut Vec<u32>) {
        out.extend([v.width.to_bits(), v.spread.to_bits()]);
    }
    #[inline]
    fn read(w: &[u32]) -> Cone {
        Cone { width: f32::from_bits(w[0]), spread: f32::from_bits(w[1]) }
    }
    /// In rounding steps of the larger of the two, the more of width and spread.
    fn differ(a: &Cone, b: &Cone) -> Option<Difference> {
        let steps = rounding_steps(a.width, b.width).max(rounding_steps(a.spread, b.spread));
        (a != b).then(|| Difference { kind: FOOTPRINT, steps: Some(steps.max(1)) })
    }
}

pub use crate::side::side;

/// The place on the face of a hit at `t` along `ray` in `cell`, on the side of orientation `n`
/// ([`side`]): the hit point within the cell (clamped to it), as seen from outside the side, y
/// up: on +x u = 1 - z, on -x u = z, on +z u = x, on -z u = 1 - x, v = 1 - y on the four; on +y
/// u = x, v = z; on -y u = x, v = 1 - z. The same in WGSL: `ray_query_place` ([`PLACE_WGSL`]).
#[inline]
pub fn place(ray: &Ray, t: f32, cell: [i32; 3], n: [f32; 3]) -> [f32; 2] {
    let p = [0, 1, 2].map(|a| (ray.origin[a] + ray.dir[a] * t - cell[a] as f32).clamp(0.0, 1.0));
    let [x, y, z] = p;
    match side(n) {
        0 => [1.0 - z, 1.0 - y],
        1 => [z, 1.0 - y],
        2 => [x, z],
        3 => [x, 1.0 - z],
        4 => [x, 1.0 - y],
        _ => [1.0 - x, 1.0 - y],
    }
}

/// Calls `$m!` with the parts hits declare, each `(TYPE, "name", NAME)` in the order of their
/// bits (`NAME` the type's own name, the code [`holdings_code`] chooses naming it so),
/// and the arguments after it; the crate's tests plant one more after the first ([`planted`],
/// [`planted_part`]).
macro_rules! declared {
    ($m:ident $(, $a:tt)*) => {
        $crate::edges::ray_query::planted_part! {
            $m,
            ($crate::edges::ray_query::Orientation, "orientation", Orientation),
            [
                ($crate::edges::ray_query::Direction, "direction", Direction),
                ($crate::edges::ray_query::Place, "place", Place),
                ($crate::edges::ray_query::Exit, "exit", Exit),
                ($crate::edges::ray_query::Weights, "weights", Weights),
                ($crate::edges::ray_query::Footprint, "footprint", Footprint),
                ($crate::edges::ray_query::Mapped, "mapped", Mapped)
            ] $(, $a)*
        }
    };
}
/// Calls `$m!` with the first part and the others of [`declared`] as one list.
#[cfg(not(feature = "planted"))]
macro_rules! planted_part {
    ($m:ident, $first:tt, [$($rest:tt),*] $(, $a:tt)*) => {
        $crate::edges::ray_query::$m! { [$first, $($rest),*] $(, $a)* }
    };
}
/// Calls `$m!` with the first part, the planted one ([`planted::Mark`]) and the others of
/// [`declared`] as one list.
#[cfg(feature = "planted")]
macro_rules! planted_part {
    ($m:ident, $first:tt, [$($rest:tt),*] $(, $a:tt)*) => {
        $crate::edges::ray_query::$m! {
            [$first, ($crate::edges::ray_query::planted::Mark, "mark", Mark), $($rest),*] $(, $a)*
        }
    };
}
pub(crate) use planted_part;
pub(crate) use declared;

/// The parts' statements, in order.
macro_rules! part_list {
    ([$(($x:ty, $n:literal, $id:ident)),*]) => {
        &[$(<$x as mr_core::ElementPart>::PART),*]
    };
}
pub(crate) use part_list;

/// The set of the parts every one held (`Has`) or none (`Not`).
macro_rules! every {
    ([$(($x:ty, $n:literal, $id:ident)),*], $w:ident) => {
        $crate::edges::ray_query::every!(@$w $($x),*)
    };
    (@$w:ident) => { mr_core::Nil };
    (@$w:ident $x:ty $(, $r:ty)*) => {
        mr_core::$w<$x, $crate::edges::ray_query::every!(@$w $($r),*)>
    };
}
pub(crate) use every;

/// The parts of hits and ray queries (one list: an output of hits carrying a query passes the
/// demand on by name).
pub(crate) const PARTS: &[TypePart] = declared!(part_list);

/// Every part held.
pub type Full = declared!(every, Has);

/// No part held: a hit as declared.
pub type Plain = declared!(every, Not);

/// `declared!(chosen, SET)`: the set of the parts `SET` names held, the others not ([`Exiting`],
/// [`Behind`], [`Oriented`], [`Placed`]).
macro_rules! chosen {
    ([$(($x:ty, $n:literal, $id:ident)),*], $set:ident) => {
        $crate::edges::ray_query::chosen!(@ $set $(($x, $id)),*)
    };
    (@ $set:ident) => { mr_core::Nil };
    (@ Exiting ($x:ty, Orientation) $(, $r:tt)*) => { mr_core::Has<$x, $crate::edges::ray_query::chosen!(@ Exiting $($r),*)> };
    (@ Exiting ($x:ty, Exit) $(, $r:tt)*) => { mr_core::Has<$x, $crate::edges::ray_query::chosen!(@ Exiting $($r),*)> };
    (@ Behind ($x:ty, Orientation) $(, $r:tt)*) => { mr_core::Has<$x, $crate::edges::ray_query::chosen!(@ Behind $($r),*)> };
    (@ Behind ($x:ty, Exit) $(, $r:tt)*) => { mr_core::Has<$x, $crate::edges::ray_query::chosen!(@ Behind $($r),*)> };
    (@ Behind ($x:ty, Mapped) $(, $r:tt)*) => { mr_core::Has<$x, $crate::edges::ray_query::chosen!(@ Behind $($r),*)> };
    (@ Oriented ($x:ty, Orientation) $(, $r:tt)*) => { mr_core::Has<$x, $crate::edges::ray_query::chosen!(@ Oriented $($r),*)> };
    (@ Placed ($x:ty, Orientation) $(, $r:tt)*) => { mr_core::Has<$x, $crate::edges::ray_query::chosen!(@ Placed $($r),*)> };
    (@ Placed ($x:ty, Mapped) $(, $r:tt)*) => { mr_core::Has<$x, $crate::edges::ray_query::chosen!(@ Placed $($r),*)> };
    (@ $set:ident ($x:ty, $id:ident) $(, $r:tt)*) => { mr_core::Not<$x, $crate::edges::ray_query::chosen!(@ $set $($r),*)> };
}
pub(crate) use chosen;

/// Hits holding their orientation and where the ray leaves what it hit: what a query repeated
/// behind a surface is read as, asked only what lets light through.
pub type Exiting = declared!(chosen, Exiting);

/// Hits holding what [`Exiting`]'s do and their place in the texture map: what a query repeated
/// behind a surface is read as where the surface met is shaded.
pub type Behind = declared!(chosen, Behind);

/// Hits holding their orientation alone: what a ray no camera made is cast for where the surface
/// met is shaded.
pub type Oriented = declared!(chosen, Oriented);

/// Hits holding what [`Oriented`]'s do and their place in the texture map: the same where the
/// surface met shows its texture ([`spot_on`]).
pub type Placed = declared!(chosen, Placed);

/// Where a ray first meets the world; `S`: the parts it holds ([`Set`]). Laid out as stated
/// (`#[repr(C)]`, no padding: every field whole words), so a field of hits holding a set known at
/// run time is laid out as this type of that set ([`laid`]).
#[derive(Clone, Copy, PartialEq)]
#[repr(C)]
pub struct Hit<S = Plain> {
    /// Distance along the ray, in units of its direction.
    pub t: f32,
    /// The cell holding the point of the hit taken just behind the surface ([`cell_behind`]).
    pub cell: [i32; 3],
    pub material: u16,
    /// Zero: the material's word filled.
    pub pad: u16,
    /// The parts held ([`PARTS`]).
    pub parts: S,
}

impl<S: std::fmt::Debug> std::fmt::Debug for Hit<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Hit { t, cell, material, parts, .. } = self;
        f.debug_struct("Hit").field("t", t).field("cell", cell).field("material", material).field("parts", parts).finish()
    }
}

/// A miss: what a field of hits gives one past its end.
impl<S: Set> Default for Hit<S> {
    fn default() -> Hit<S> {
        Hit::MISS
    }
}

impl<S: Set> Hit<S> {
    pub(crate) const MISS: Hit<S> = Hit { t: 0.0, cell: [0; 3], material: 0, pad: 0, parts: S::NONE };

    /// A hit, giving no part yet.
    #[inline]
    pub fn new(t: f32, cell: [i32; 3], material: u16) -> Hit<S> {
        Hit::of(S::NONE, t, cell, material)
    }
    /// As another set: the parts both hold kept.
    #[inline]
    pub fn to<P: Set>(self) -> Hit<P> {
        self.kept_in(P::NONE)
    }
}

impl<S: Members> Hit<S> {
    /// A hit holding the parts `none` holds (at their values of none), giving none yet: what a
    /// query asked with a set ([`Finds::find`]) makes.
    #[inline]
    pub fn of(none: S, t: f32, cell: [i32; 3], material: u16) -> Hit<S> {
        Hit { t, cell, material, pad: 0, parts: none }
    }
    /// A miss holding the parts `none` holds.
    #[inline]
    pub fn miss(none: S) -> Hit<S> {
        Hit::of(none, 0.0, [0; 3], 0)
    }
    /// It giving part `X` as `f` computes it, only where held.
    #[inline]
    pub fn with<X: ElementPart>(self, f: impl FnOnce() -> X::Value) -> Hit<S> {
        Hit { parts: self.parts.with::<X>(f), ..self }
    }
    /// It giving the orientation as `f` computes it, only where held.
    #[inline]
    pub fn orientation(self, f: impl FnOnce() -> [f32; 3]) -> Hit<S> {
        self.with::<Orientation>(f)
    }
    /// It giving what the caster of `ray` gives ([`CAST`]), each only where held: the place on
    /// the face of `ray`'s hit ([`place`], from its orientation), `ray`'s direction and its
    /// footprint.
    #[inline]
    pub fn placed(self, ray: &Cast) -> Hit<S> {
        let n = self.part::<Orientation>();
        let placed = self.with::<Place>(|| place(ray, self.t, self.cell, n)).with::<Direction>(|| ray.dir);
        placed.with::<Footprint>(|| ray.cone)
    }
    /// It giving what follows from it along `ray` of the parts whose bits are set in `bits`
    /// ([`FOLLOWS`]), each only where held, a miss as it is: where the ray leaves its cell
    /// ([`exit_of`]).
    #[inline]
    pub fn followed(self, ray: &Ray, bits: u32) -> Hit<S> {
        if self.material == 0 || bits & const { bit(EXIT) } == 0 {
            return self;
        }
        self.with::<Exit>(|| exit_of(ray, self.cell))
    }
    /// Part `X`; its value of none where not held.
    #[inline]
    pub fn part<X: ElementPart>(&self) -> X::Value {
        self.parts.get::<X>().unwrap_or(X::NONE)
    }
    /// As the set of `none`: the parts both hold kept.
    #[inline]
    pub fn kept_in<P: Members>(self, none: P) -> Hit<P> {
        Hit { t: self.t, cell: self.cell, material: self.material, pad: 0, parts: self.parts.keep_in(none) }
    }
}

/// `hits`, each made along the ray of its place in `rays`, given the place on the face where
/// held ([`Hit::placed`]), misses as they are: the known answers of whoever makes hits along
/// rays, the place derived from the hit as every producer derives it (by hand: `pixel_rays`).
pub(crate) fn placed_along<S: Set>(hits: Vec<Hit<S>>, rays: &[Ray]) -> Vec<Hit<S>> {
    hits.into_iter().zip(rays).map(|(h, r)| if h.material == 0 { h } else { h.placed(&Cast::point(*r)) }).collect()
}

/// What a caster's hits hold of `query`'s first hit along `ray` (a miss: none), giving what the
/// caster gives where held ([`Hit::placed`]): every caster of rays the same way.
#[inline]
pub(crate) fn cast_placed<I: Members, O: Members, Q: Finds + ?Sized>(query: &Q, ray: &Cast, tmax: f32, (asks, gives): (I, O)) -> Hit<O> {
    query.find(ray, tmax, asks).map_or(Hit::miss(gives), |h| h.kept_in(gives).placed(ray))
}

/// The loss of a caster of hits through a camera: a GPU rounds the camera's ray otherwise, which
/// moves its direction and the hit's `t`, and the cancellation in its place amplifies it.
pub(crate) const CAST_ON_DEVICE: mr_core::Loss = mr_core::Loss::Rounding(&[("gpu", 720)]);

/// The output of hits `hits` of a caster: stating it gives what every caster gives itself
/// ([`CAST`]), so a caster states none of them by name.
pub(crate) fn casting(hits: Port) -> Port {
    CAST.iter().fold(hits, |p, part| p.gives(part))
}

/// The input of hits `hits` of a shader reading pictures: reading what a read of a texture takes
/// of a hit beside its orientation ([`Spot`]): its place with textures, the ray's direction with
/// mip levels, its footprint with the feature footprint, its place in the texture map with
/// textures on meshes.
pub(crate) fn seeing(hits: Port) -> Port {
    hits.reads_with(PLACE, crate::featured::TEXTURES)
        .reads_with(DIRECTION, crate::featured::MIP_LEVELS)
        .reads_with(FOOTPRINT, crate::featured::FOOTPRINT)
        .reads_with(MAPPED, crate::featured::MESH_TEXTURES)
}

/// Where a hit met its surface, as a read of a texture sees it: each part it does not hold, its
/// value of none.
impl<S: mr_core::Members> From<&Hit<S>> for Spot {
    #[inline]
    fn from(h: &Hit<S>) -> Spot {
        let n = h.part::<Orientation>();
        let (place, dir, cone) = (h.part::<Place>(), h.part::<Direction>(), h.part::<Footprint>());
        Spot { material: h.material, side: side(n), place, t: h.t, dir, n, cone, mapped: h.part::<Mapped>() }
    }
}

/// Where `h`, met along `ray`, a ray no camera made, met its surface of orientation `m`: its place on
/// that side of its cell or, where it holds one, in the texture map, read at a point.
#[inline]
pub(crate) fn spot_on<S: mr_core::Members>(h: &Hit<S>, ray: &Ray, m: [f32; 3]) -> Spot {
    Spot { material: h.material, side: side(m), place: place(ray, h.t, h.cell, m), mapped: h.part::<Mapped>(), ..Spot::default() }
}

/// The same as [`cast_placed`] in WGSL, after the cast, for `concat!` into a caster's WGSL: the
/// variable `out` (the element of the port `hits`, as `$as.hits.query` made it from the
/// query's hit along the variable `ray`) given the place on the face, the ray's direction and
/// its footprint (`$camera.cone(screen)`, of the input `camera` and the variable `screen` the
/// ray was made with) where `hits` holds them ([`CAST`]).
/// `placed_wgsl!("h")`: the same of the variable `h`, a hit made along `ray` by its producer.
macro_rules! placed_wgsl {
    () => {
        $crate::edges::ray_query::placed_wgsl!("out")
    };
    ($hit:literal) => {
        concat!(
            "$holds hits.place
    {
        var n = vec3<f32>(0.0);
$holds hits.orientation
        n = vec3<f32>(", $hit, ".nx, ", $hit, ".ny, ", $hit, ".nz);
$end
        if (", $hit, ".material != 0u) {
            let p = ray_query_place(ray, ", $hit, ".t, vec3<i32>(", $hit, ".cx, ", $hit, ".cy, ", $hit, ".cz), n);
            ", $hit, ".u = p.x;
            ", $hit, ".v = p.y;
        }
    }
$end
$holds hits.direction
    if (", $hit, ".material != 0u) {
        ", $hit, ".dx = ray.dir.x;
        ", $hit, ".dy = ray.dir.y;
        ", $hit, ".dz = ray.dir.z;
    }
$end
$holds hits.footprint
    if (", $hit, ".material != 0u) {
        let cone = $camera.cone(screen);
        ", $hit, ".fw = cone.x;
        ", $hit, ".fs = cone.y;
    }
$end
"
        )
    };
}
pub(crate) use placed_wgsl;

/// The orientation of a voxel's face entered along `axis` by a ray stepping `dir` (none: the
/// ray starts inside the cell, all zero).
#[inline]
pub fn face(axis: Option<usize>, dir: [f32; 3]) -> [f32; 3] {
    let mut n = [0.0; 3];
    if let Some(a) = axis {
        n[a] = if dir[a] > 0.0 { -1.0 } else { 1.0 };
    }
    n
}

/// The parts after the orientation (the first), all held.
macro_rules! after_first {
    ([($x:ty, $n:literal, $id:ident) $(, ($r:ty, $m:literal, $rid:ident))*]) => {
        $crate::edges::ray_query::every!(@Has $($r),*)
    };
}
pub(crate) use after_first;

/// For known answers: a hit holding every part (those but the orientation at their value of
/// none), a voxel face's axis given as `[0, 0, -1]` (all zero: none).
pub(crate) const fn axis_hit(t: f32, cell: [i32; 3], normal: [i8; 3], material: u16) -> Hit<Full> {
    let n = [normal[0] as f32, normal[1] as f32, normal[2] as f32];
    Hit { t, cell, material, pad: 0, parts: mr_core::Has(n, <declared!(after_first) as Set>::NONE) }
}

/// How far behind the surface, along the ray (in units of length), the point naming a hit's
/// cell is taken, at the least ([`cell_behind`]): the edge type's contract, which its references
/// keep.
pub(crate) const BEHIND: f32 = 1.0 / 1024.0;

/// How deep behind the surface the point naming a hit's cell lies at the least, as a share of its
/// coordinates' size: 8 rounding steps of `f32` (2^-20), one each for the product and the sum
/// of `o + d t` and for the point's own, the rest for the `t` of who found the hit.
const PAST: f32 = 8.0 * f32::EPSILON;

/// The cell of a hit at `t` along `ray` met on a surface that is not a cell's face, of the unit
/// normal `n` turned towards the side the ray came from (its orientation): the cell holding the
/// point past the hit along the ray by `behind` ([`BEHIND`] by the contract), or by
/// [`PAST`] of the coordinates' size (at most `max |o| + |t| max |d|`) where that is more, and
/// where that lies less than `PAST` of them behind the surface, the ray grazing it, against `n` by
/// as much as it falls short: so neither far from the origin nor grazing does the point round back
/// onto the surface. Along the ray as far as that goes, not against `n` alone: so a hit on an edge
/// is in the cell the ray goes on into, whichever of the surfaces meeting there is met.
#[inline]
pub(crate) fn cell_behind(ray: &Ray, t: f32, n: [f32; 3], behind: f32) -> [i32; 3] {
    let d = ray.dir;
    let most = |v: [f32; 3]| v[0].abs().max(v[1].abs()).max(v[2].abs());
    let deep = PAST * (most(ray.origin) + t.abs() * most(d));
    let s = behind.max(deep) / (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    let short = (deep + s * (d[0] * n[0] + d[1] * n[1] + d[2] * n[2])).max(0.0);
    [0, 1, 2].map(|a| (ray.origin[a] + d[a] * t + (d[a] * s - n[a] * short)).floor() as i32)
}

/// [`cell_behind`] in `f64`, the point taken as far past the hit as the contract says (the
/// references'), `into` the way straight into what was met, of any length.
pub(crate) fn cell_behind64(o: [f64; 3], d: [f64; 3], t: f64, into: [f64; 3]) -> [i32; 3] {
    let most = |v: [f64; 3]| v[0].abs().max(v[1].abs()).max(v[2].abs());
    let unit = |v: [f64; 3]| {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        v.map(|c| c / l)
    };
    let deep = f64::from(PAST) * (most(o) + t.abs() * most(d));
    let (past, along, into) = (f64::from(BEHIND).max(deep), unit(d), unit(into));
    let short = (deep - past * (along[0] * into[0] + along[1] * into[1] + along[2] * into[2])).max(0.0);
    [0, 1, 2].map(|a| (o[a] + d[a] * t + along[a] * past + into[a] * short).floor() as i32)
}

pub use crate::side::WGSL as SIDE_WGSL;

/// The WGSL of [`place`], `ray_query_place(ray, t, cell, n)` (with [`SIDE_WGSL`]): declared by
/// every ray query port and by a port of hits holding the place, so whoever makes hits can give
/// it ([`placed_wgsl`]).
const PLACE_WGSL: &str = "// The place on the face of a hit at t in cell, of orientation n (ray_query::place).
fn ray_query_place(ray: Ray, t: f32, cell: vec3<i32>, n: vec3<f32>) -> vec2<f32> {
    let p = clamp(ray.origin + ray.dir * t - vec3<f32>(cell), vec3<f32>(0.0), vec3<f32>(1.0));
    switch ray_query_side(n) {
        case 0u: { return vec2<f32>(1.0 - p.z, 1.0 - p.y); }
        case 1u: { return vec2<f32>(p.z, 1.0 - p.y); }
        case 2u: { return vec2<f32>(p.x, p.z); }
        case 3u: { return vec2<f32>(p.x, 1.0 - p.z); }
        case 4u: { return vec2<f32>(p.x, 1.0 - p.y); }
        default: { return vec2<f32>(1.0 - p.x, 1.0 - p.y); }
    }
}
";

/// The WGSL of [`cell_behind`], `ray_query_cell_behind(ray, t, n, behind)`: declared by every ray
/// query port and by every port of hits, so whoever makes hits names their cells by it.
const CELL_WGSL: &str = "// The cell of a hit at t along the ray on a surface of unit normal n (towards the ray's side): the
// point past it by `behind`, or by 8 rounding steps (2^-20) of its coordinates' size where that is
// more, and as deep behind the surface at the least (ray_query::cell_behind).
fn ray_query_cell_behind(ray: Ray, t: f32, n: vec3<f32>, behind: f32) -> vec3<i32> {
    let d = ray.dir;
    let o = abs(ray.origin);
    let a = abs(d);
    let size = max(o.x, max(o.y, o.z)) + abs(t) * max(a.x, max(a.y, a.z));
    let deep = size * (1.0 / 1048576.0);
    let s = max(behind, deep) / sqrt(d.x * d.x + d.y * d.y + d.z * d.z);
    let short = max(deep + s * (d.x * n.x + d.y * n.y + d.z * n.z), 0.0);
    return vec3<i32>(floor(ray.origin + d * t + (d * s - n * short)));
}
";

/// The WGSL every ray query port declares (with [`SIDE_WGSL`], [`PLACE_WGSL`] and
/// [`CELL_WGSL`]): [`crate::box_tree::box_enter`] as `ray_query_box_enter(lo, hi, o, d, limit)`
/// (-1: none), and the blocks' slab and meet ([`crate::box_tree::meet`]) as `ray_query_slab`,
/// `ray_query_block_meet` and `ray_query_before`.
pub const WGSL: &str = "// A ray query provides: fn $self.PORT.cast(ray: Ray, tmax: f32) -> $type.PORT (material 0: nothing hit)

// A little past limit, for a search of boxes whose distances round, so that an item met at
// exactly limit is not passed by; what is met there is held to limit itself (box_tree::box_enter).
fn ray_query_past(limit: f32) -> f32 {
    return limit * (1.0 + 1.0 / 65536.0) + 1.1754944e-38;
}

// Where the ray enters the box lo .. hi within [0, limit], or -1 (box_tree::box_enter).
fn ray_query_box_enter(lo: vec3<f32>, hi: vec3<f32>, o: vec3<f32>, d: vec3<f32>, limit: f32) -> f32 {
    var near = 0.0;
    var far = ray_query_past(limit);
    for (var a = 0u; a < 3u; a++) {
        if (d[a] == 0.0) {
            if (o[a] < lo[a] || o[a] > hi[a]) { return -1.0; }
            continue;
        }
        let t1 = (lo[a] - o[a]) / d[a];
        let t2 = (hi[a] - o[a]) / d[a];
        near = max(near, min(t1, t2));
        far = min(far, max(t1, t2));
    }
    if (near <= far) { return near; }
    return -1.0;
}

// The ray's span inside the box lo .. hi within [0, tmax] (box_tree::slab): where it
// starts and the axis entered across there (-1: none); t < 0: it does not meet it.
fn ray_query_slab(lo: vec3<f32>, hi: vec3<f32>, o: vec3<f32>, d: vec3<f32>, tmax: f32) -> vec2<f32> {
    var t0 = 0.0;
    var t1 = tmax;
    var axis = -1;
    for (var a = 0; a < 3; a++) {
        if (d[a] == 0.0) {
            if (o[a] < lo[a] || o[a] >= hi[a]) { return vec2<f32>(-1.0, 0.0); }
            continue;
        }
        let ta = (lo[a] - o[a]) / d[a];
        let tb = (hi[a] - o[a]) / d[a];
        let near = min(ta, tb);
        if (near > t0) { t0 = near; axis = a; }
        t1 = min(t1, max(ta, tb));
    }
    if (!(t0 <= t1)) { return vec2<f32>(-1.0, 0.0); }
    return vec2<f32>(t0, f32(axis));
}

// Where the ray meets the block of cells base .. base + ext within [0, tmax]: t and the axis entered across (-1: none, it
// starts inside) as the cell met (into *cell) is met on its own; t < 0: it does not meet it.
// The cell: of the block's cells within one of the point where the ray meets the block along
// each axis the ray moves on but the one entered across, the nearest, of equally near ones the
// least by (z, y, x) (box_tree::meet).
fn ray_query_block_meet(base: vec3<i32>, ext: vec3<i32>, o: vec3<f32>, d: vec3<f32>, tmax: f32, cell: ptr<function, vec3<i32>>) -> vec2<f32> {
    let top = base + ext - vec3<i32>(1);
    let lo = vec3<f32>(base);
    let e = ray_query_slab(lo, lo + vec3<f32>(ext), o, d, tmax);
    if (e.x < 0.0) { return e; }
    let axis = i32(e.y);
    var near = base;
    for (var a = 0; a < 3; a++) {
        if (a == axis) {
            if (d[a] < 0.0) { near[a] = top[a]; }
            continue;
        }
        var v = o[a];
        if (d[a] != 0.0) { v = o[a] + e.x * d[a]; }
        near[a] = floor_within(v, base[a], top[a]);
    }
    var best = vec2<f32>(-1.0, 0.0);
    var bc = near;
    for (var j = 0; j < 27; j++) {
        let step = vec3<i32>(j % 3, j / 3 % 3, j / 9) - vec3<i32>(1);
        let c = near + step;
        var skip = any(c < base) || any(c > top);
        for (var a = 0; a < 3; a++) {
            if (step[a] != 0 && (a == axis || d[a] == 0.0)) { skip = true; }
        }
        if (skip) { continue; }
        let m = ray_query_slab(vec3<f32>(c), vec3<f32>(c) + vec3<f32>(1.0), o, d, tmax);
        if (m.x >= 0.0 && (best.x < 0.0 || m.x < best.x || (m.x == best.x && ray_query_before(c, bc)))) {
            best = m;
            bc = c;
        }
    }
    if (best.x < 0.0) {
        *cell = near;
        return e;
    }
    *cell = bc;
    return best;
}

// Whether cell `a` comes before cell `b` in (z, y, x) order.
fn ray_query_before(a: vec3<i32>, b: vec3<i32>) -> bool {
    return a.z < b.z || (a.z == b.z && (a.y < b.y || (a.y == b.y && a.x < b.x)));
}
";

/// A hit's stored form as code sees it, per set held ([`Element`]'s constants cannot be made of
/// a set's parts, so the port of each set states them): its fields (`t`, `cx`, `cy`, `cz`, each
/// part held's, `material`), its WGSL struct, and the WGSL of a ray query's empty value.
#[derive(Clone, Copy)]
struct Words {
    fields: &'static [Field],
    types: &'static [ApiType],
    empty: &'static [(&'static str, &'static str)],
}

/// The fields of the parts set in `held`.
fn fields_held(held: u32) -> Vec<(&'static str, Number)> {
    let mut out = vec![];
    Full::fields_held(held, &mut out);
    out
}

/// [`Words`] of the set holding the parts set in `held`, made once.
fn words(held: u32) -> Words {
    static MADE: OnceLock<Mutex<HashMap<u32, Words>>> = OnceLock::new();
    let mut made = MADE.get_or_init(Mutex::default).lock().unwrap_or_else(|e| e.into_inner());
    *made.entry(held).or_insert_with(|| {
        let names: Vec<&str> = PARTS.iter().enumerate().filter(|(k, _)| held >> k & 1 == 1).map(|(_, p)| p.name).collect();
        let name: &'static str = if names.is_empty() { "Hit" } else { Box::leak(format!("Hit_{}", names.join("_")).into_boxed_str()) };
        let head = [("t", Number::F32), ("cx", Number::I32), ("cy", Number::I32), ("cz", Number::I32)];
        let all: Vec<(&str, Number)> = head.into_iter().chain(fields_held(held)).chain([("material", Number::U32)]).collect();
        let fields: Vec<Field> = all.iter().enumerate().map(|(word, &(name, number))| Field { name, word, number }).collect();
        let wgsl = |n: Number| match n {
            Number::F32 => "f32",
            Number::I32 => "i32",
            Number::U32 => "u32",
        };
        let members: Vec<String> = all.iter().map(|&(f, n)| format!("{f}: {}", wgsl(n))).collect();
        let decls = format!("struct {name} {{ {} }}\n", members.join(", "));
        let types = vec![ApiType { api: "wgsl", name, decls: Box::leak(decls.into_boxed_str()) }];
        let miss = format!("fn $self.value.cast(ray: Ray, tmax: f32) -> {name} {{\n    var miss: {name};\n    return miss;\n}}\n");
        let empty = vec![("wgsl", &*Box::leak(miss.into_boxed_str()))];
        Words { fields: Box::leak(fields.into_boxed_slice()), types: Box::leak(types.into_boxed_slice()), empty: Box::leak(empty.into_boxed_slice()) }
    })
}

impl<S: Set> Element for Hit<S> {
    const CATEGORY: Category = HITS;
    const WORDS: usize = 5 + S::WORDS;
    // Stated per set by its port ([`Words`]).
    const TYPES: &'static [ApiType] = &[];
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        out.push(self.t.to_bits());
        out.extend(self.cell.map(|c| c as u32));
        self.parts.write(out);
        out.push(self.material as u32);
    }
    #[inline]
    fn read(w: &[u32]) -> Self {
        Hit {
            t: f32::from_bits(w[0]),
            cell: [w[1] as i32, w[2] as i32, w[3] as i32],
            parts: S::read(&w[4..]),
            material: w[4 + S::WORDS] as u16,
            pad: 0,
        }
    }
    /// A wrong cell (another cell or material, or a hit for a miss); else each part held in its
    /// own measure ([`ElementPart::differ`]), and t in rounding steps; where t is the same,
    /// another triangle named ([`WRONG_TRIANGLE`]; at another t it follows from the t).
    const MEASURE: Option<fn(&Self, &Self) -> Vec<Difference>> = Some(|a, b| {
        if a.cell != b.cell || a.material != b.material {
            return vec![Difference { kind: WRONG_CELL, steps: None }];
        }
        let mut out = vec![];
        a.parts.differ(&b.parts, &mut out);
        if a.t.to_bits() != b.t.to_bits() {
            out.push(Difference { kind: "t", steps: Some(rounding_steps(a.t, b.t)) });
        } else if a.part::<Weights>().1 != b.part::<Weights>().1 {
            out.push(Difference { kind: WRONG_TRIANGLE, steps: None });
        }
        out
    });
}

/// The bits of the parts the value on output `output` holds, as its node's knobs say.
pub(crate) fn held_out(k: &Knobs, output: usize) -> u32 {
    PARTS.iter().enumerate().filter(|(_, p)| k.output_holds(output, p.name)).fold(0, |m, (b, _)| m | 1 << b)
}

/// The hits of a scatter and their distances (infinite for a miss): `landed` of each item of
/// those the call `io` is given (its index in the whole set, the set's item count, the item, a
/// list to fill with the pixel, the distance and the hit of each pixel it lands on) over the
/// pixels of the call's grid, the nearest hit per pixel winning, of equally near ones the first.
pub(crate) fn nearest_wins<S: Members, T>(
    gives: S,
    io: &Io,
    items: impl ExactSizeIterator<Item = T>,
    mut landed: impl FnMut(u32, u32, T, &mut Vec<(u32, f32, Hit<S>)>),
) -> (Vec<Hit<S>>, Vec<f32>) {
    let size = io.extent[0] as usize * io.extent[1] as usize;
    let mut near = vec![f32::INFINITY; size];
    let mut values = vec![Hit::miss(gives); size];
    let mut list = vec![];
    let (count, items) = io.items(items);
    for (i, item) in items {
        landed(i, count, item, &mut list);
        for (k, t, hit) in list.drain(..) {
            if t < near[k as usize] {
                (near[k as usize], values[k as usize]) = (t, hit);
            }
        }
    }
    (values, near)
}

/// The hits of a descent over tiles: `step` of each item (its index, the item count, the item,
/// a list for the children it gives, a list for the pixel and the hit of each pixel it
/// settles) over `size` pixels; the children and the hits (the last landed on a pixel wins).
pub fn settled<S: Members, T, C>(
    gives: S,
    size: usize,
    items: impl ExactSizeIterator<Item = T>,
    mut step: impl FnMut(u32, u32, T, &mut Vec<C>, &mut Vec<(u32, f32, Hit<S>)>),
) -> (Vec<C>, Vec<Hit<S>>) {
    let mut values = vec![Hit::miss(gives); size];
    let (mut children, mut landed) = (vec![], vec![]);
    let count = items.len() as u32;
    for (i, item) in items.enumerate() {
        step(i as u32, count, item, &mut children, &mut landed);
    }
    for (k, _, hit) in landed {
        values[k as usize] = hit;
    }
    (children, values)
}

/// The distances at output 0 as its keys if a reader wants them (`None` for a miss).
pub(crate) fn put_distances(io: &mut Io, near: &[f32]) {
    if io.wants_keys(0) {
        io.put_keys(0, &near.iter().map(|&t| t.is_finite().then_some(t)).collect::<Vec<_>>());
    }
}

/// Hits as a family of elements stating the parts ([`PARTS`]): a container of hits (a field of
/// them, one per pixel) holds the hits holding what its readers read.
pub struct Hits;

impl Family for Hits {
    const PARTS: &'static [TypePart] = PARTS;
    type Shape = Full;
    const CATEGORY: Category = HITS;
    fn port(held: u32) -> Port {
        let w = words(held);
        let stored = Stored {
            types: w.types,
            fields: w.fields,
            measure: Some(measure),
            held,
            ..Stored::new(w.fields.len(), upload_field, download_field)
        };
        let port = Port::of::<laid::Value>("")
            .code("scalar", concat!(module_path!(), "::laid::{view, at, len, collect, scattered, narrow, to}"))
            .code("wgsl", CELL_WGSL)
            .stored(stored)
            .splits::<laid::HitField>()
            .splits::<crate::bands::Interleaved<laid::HitField>>()
            // What each query answers through a camera, every generator of a query in turn.
            .generators(&["pixel_hits"]);
        if PARTS.iter().position(|p| p.name == PLACE).is_some_and(|b| held & 1 << b != 0) {
            return port.code("wgsl", PLACE_WGSL).code("wgsl", SIDE_WGSL);
        }
        port
    }
}

/// What a hit is.
const HITS: Category = Category::new("hits", "Where along a ray it met something, what and the place.");

/// A field of hits in its stored form ([`laid::HitField::stored`]).
fn upload_field(v: &mr_core::Value) -> Vec<u32> {
    v.downcast_ref::<laid::Value>().expect("a field of hits").stored()
}

/// The field of hits holding the parts set in `held` of its stored form.
fn download_field(words: &[u32], _: Option<mr_core::Value>, held: u32) -> mr_core::Value {
    Box::new(Arc::new(laid::HitField::from_stored(held, words)) as laid::Value)
}

/// Hit `e` as one holding the parts of `B`, for built code whose reader takes fewer parts than
/// an element computed in place holds ([`narrow`] for a whole query).
pub fn to<A: Set, B: Set>(e: &Hit<A>) -> Hit<B> {
    e.to()
}

/// The hit holding the parts set in `held` of its stored words.
fn stored_hit(w: &[u32], held: u32) -> Hit<Held> {
    let none = Hit::of(Held::new(held), f32::from_bits(w[0]), [w[1] as i32, w[2] as i32, w[3] as i32], w[w.len() - 1] as u16);
    Hit { parts: Full::read_held(held, &w[4..], none.parts), ..none }
}

/// How two hits holding the parts set in `held` differ, by their stored words: a wrong cell
/// (another cell or material, or a hit for a miss); else each part held in its own measure
/// ([`ElementPart::differ`]), and t in rounding steps; where t is the same, another triangle
/// named ([`WRONG_TRIANGLE`]; at another t it follows from the t).
fn measure(a: &[u32], b: &[u32], held: u32) -> Vec<Difference> {
    let (a, b) = (stored_hit(a, held), stored_hit(b, held));
    if a.cell != b.cell || a.material != b.material {
        return vec![Difference { kind: WRONG_CELL, steps: None }];
    }
    let mut out = vec![];
    Full::differ_held(held, &a.parts, &b.parts, &mut out);
    if a.t.to_bits() != b.t.to_bits() {
        out.push(Difference { kind: "t", steps: Some(rounding_steps(a.t, b.t)) });
    } else if a.part::<Weights>().1 != b.part::<Weights>().1 {
        out.push(Difference { kind: WRONG_TRIANGLE, steps: None });
    }
    out
}

/// What a ray query answers, as its callers ask it: the first hit with `0 <= t <= tmax`, if any,
/// holding the parts `S`. Every query ([`Finds`]) answers it for every set as a type.
pub trait RayQuery<S: Set = Plain> {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<S>>;
}

/// A ray query as its provider writes it: the first hit with `0 <= t <= tmax`, if any, holding
/// the parts `none` holds (made from it, [`Hit::of`]), each given only where held. One body for
/// every set, a set as a type (built code, each choice a constant) or known at run time
/// ([`Held`], the native form).
pub trait Finds {
    fn find<S: Members>(&self, ray: &Ray, tmax: f32, none: S) -> Option<Hit<S>>;
}

impl<S: Set, Q: Finds + ?Sized> RayQuery<S> for Q {
    #[inline]
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<S>> {
        self.find(ray, tmax, S::NONE)
    }
}

/// The parts of hits as a set known at run time: what native code asks and holds.
pub type Held = mr_core::Chosen<Full>;

/// A query as the system holds it (natively, called at run time): asked with a set known at run
/// time; every query ([`Finds`]) is one, one instance of its code for every set.
pub trait Native: Send + Sync {
    fn find_held(&self, ray: &Ray, tmax: f32, none: Held) -> Option<Hit<Held>>;
}

impl<Q: Finds + Send + Sync> Native for Q {
    fn find_held(&self, ray: &Ray, tmax: f32, none: Held) -> Option<Hit<Held>> {
        self.find(ray, tmax, none)
    }
}

/// The native form asked with any set: the call is dynamic already, the hit converted to the set
/// asked.
impl Finds for dyn Native {
    #[inline]
    fn find<S: Members>(&self, ray: &Ray, tmax: f32, none: S) -> Option<Hit<S>> {
        self.find_held(ray, tmax, Held::new(none.bits())).map(|h| h.kept_in(none))
    }
}

/// What a ray-query edge carries: its provider's query, natively.
pub type Value = Arc<dyn Native>;

/// A reference to one asks it (code built together holds its providers' values so).
impl<T: Finds + ?Sized> Finds for &T {
    #[inline]
    fn find<S: Members>(&self, ray: &Ray, tmax: f32, none: S) -> Option<Hit<S>> {
        (**self).find(ray, tmax, none)
    }
}

/// A shared one asks it.
impl<T: Finds + ?Sized> Finds for Arc<T> {
    #[inline]
    fn find<S: Members>(&self, ray: &Ray, tmax: f32, none: S) -> Option<Hit<S>> {
        (**self).find(ray, tmax, none)
    }
}

/// Its dynamic form: each call counted.
impl<T: Finds> Finds for Indirect<T> {
    fn find<S: Members>(&self, ray: &Ray, tmax: f32, none: S) -> Option<Hit<S>> {
        self.tick();
        self.0.find(ray, tmax, none)
    }
}

/// The query carried, as its dynamic form (scalar code calling it at run time).
#[inline]
pub fn open(v: &Value) -> &(dyn Native + 'static) {
    &**v
}

/// Hands `q`, a provider's own query (what its element function makes), over on output `port` as
/// its dynamic form: one instance for every set its readers ask.
#[inline]
pub fn put<Q: Finds + Send + Sync + 'static>(io: &mut Io, port: usize, q: Q) {
    io.put::<Value>(port, Arc::new(Indirect(q, io.open_calls().clone())));
}

/// Element functions of a caller per set held by the query it calls (`I`, its hits' parts) and
/// by the hits it writes (`O`), for scalar code built together, which names its types:
/// `holdings!(NAME<GENERICS>(ARGS) -> R);` makes a module `holds` holding the component's other
/// public functions, a module `parts` naming each declared part by its type's own name and a
/// type `Holds<I, O>` whose `NAME` calls the component's generic `NAME` with `I` and `O` fixed
/// (ARGS, R and the bounds of GENERICS name them; each generic may be unsized): one function
/// however many parts are declared. [`holdings_code`] names the one its ports' holdings choose.
/// `holdings!(NAME<GENERICS>(ARGS) -> R; [FEATURES])`: the features it supports inside itself
/// stated as `featured!` states them (`crate::featured`), and `Holds<I, O, F>` the set `F` of
/// them fixed too, the generic `NAME` given the set of features last.
/// `holdings!(NAME<GENERICS>(ARGS) -> R; sets)`: of a function making hits, the generic `NAME`
/// given the sets as values last (`(I::NONE, O::NONE)`; a node's own `call` gives the sets its
/// knobs hold, [`Held`]), so its code is one instance for every set where the set is known at
/// run time and each choice a constant where built.
/// `..; const [KNOBS]` last: per knob needing recompilation named, a constant of `Holds` of that
/// name (`Holds<I, O, KNOB..>`, a whole number) its ARGS may name (`node: &Node<F, headroom>`), its
/// value the knob's reaching the node ([`holdings_code`] stating the same names).
macro_rules! holdings {
    ($f:ident <$($g:ident: $b:path),*> ($($a:ident: $t:ty),* $(,)?) $(-> $r:ty)?; sets $(; const [$($k:ident),*])?) => {
        pub mod holds {
            $crate::edges::ray_query::declared!(holdings_names);
            $crate::edges::ray_query::holdings_leaf!([super::] { $f <$($g: $b),*> ($($a: $t),*) $(-> $r)?; [$($($k),*)?] } sets);
        }
    };
    ($f:ident <$($g:ident: $b:path),*> ($($a:ident: $t:ty),* $(,)?) $(-> $r:ty)? $(; const [$($k:ident),*])?) => {
        pub mod holds {
            $crate::edges::ray_query::declared!(holdings_names);
            $crate::edges::ray_query::holdings_leaf!([super::] { $f <$($g: $b),*> ($($a: $t),*) $(-> $r)?; [$($($k),*)?] });
        }
    };
    ($f:ident <$($g:ident: $b:path),*> ($($a:ident: $t:ty),* $(,)?) $(-> $r:ty)?; [$($feat:tt)*]
        $(; const [$($k:ident),*])?) => {
        pub mod holds {
            /// The features stated, every one held.
            pub(crate) type Features = $crate::featured::features!([$($feat)*]);
            $crate::edges::ray_query::declared!(holdings_names);
            $crate::featured::featured_set!(@level [$($feat)*] [] [] [] [] [$crate::edges::ray_query::holdings_parts]
                { $f <$($g: $b),*> ($($a: $t),*) $(-> $r)?; [$($($k),*)?] });
        }
    };
}
pub(crate) use holdings;

/// The module `parts` of [`holdings`].
macro_rules! holdings_names {
    ([$(($x:ty, $n:literal, $id:ident)),*]) => {
        /// The declared parts, each by its type's own name, and the set `R` with the part before
        /// it not held (`Skip`): the code choosing a `Holds` names a part only where it is held.
        pub mod parts {
            $(pub type $id = $x;)*
            pub type Skip<R> = mr_core::Not<<R as $crate::edges::ray_query::Before>::Part, R>;
        }
    };
}
pub(crate) use holdings_names;

/// Of the set of the declared parts after one (each held or not; none after the last), that
/// part: the code choosing a `Holds` names a part not held so.
pub trait Before {
    type Part;
}

/// The impls of [`Before`], one per declared part.
macro_rules! before {
    ([$(($x:ty, $n:literal, $id:ident)),*]) => {
        $crate::edges::ray_query::before!(@pairs $($x),*);
    };
    (@pairs $a:ty, $b:ty $(, $r:ty)*) => {
        impl<R> Before for mr_core::Has<$b, R> {
            type Part = $a;
        }
        impl<R> Before for mr_core::Not<$b, R> {
            type Part = $a;
        }
        $crate::edges::ray_query::before!(@pairs $b $(, $r)*);
    };
    (@pairs $last:ty) => {
        impl Before for mr_core::Nil {
            type Part = $last;
        }
    };
}
pub(crate) use before;
declared!(before);

/// The `Holds` of [`holdings`] stating features, after them.
macro_rules! holdings_parts {
    (@features [$($fargs:tt)*] [$($v:tt)*] [$($rf:tt)*] $sig:tt) => {
        $crate::edges::ray_query::holdings_leaf!([super::] $sig { [$($fargs)*] [$($v)*] [$($rf)*] });
    };
}
pub(crate) use holdings_parts;

/// The type `Holds<I, O>` of [`holdings`] and what its module re-exports.
macro_rules! holdings_leaf {
    // Making hits: the generic given the sets as values last, `(I::NONE, O::NONE)`.
    ([$($up:tt)*] { $f:ident <$($g:ident: $b:path),*> ($($a:ident: $t:ty),*) $(-> $r:ty)?; [$($k:ident),*] } sets) => {
        #[allow(unused_imports)]
        pub use $($up)* *;
        /// The element function with the query's hits holding `I` and its own `O`.
        #[allow(dead_code, non_upper_case_globals)]
        pub struct Holds<I, O $(, const $k: u32)*>(std::marker::PhantomData<(I, O)>);
        #[allow(non_upper_case_globals)]
        impl<I: mr_core::Set, O: mr_core::Set $(, const $k: u32)*> Holds<I, O $(, $k)*> {
            #[inline]
            #[allow(clippy::too_many_arguments)]
            pub fn $f<$($g: $b + ?Sized),*>($($a: $t),*) $(-> $r)? {
                $($up)* $f($($a,)* (<I as mr_core::Set>::NONE, <O as mr_core::Set>::NONE))
            }
        }
    };
    // With features: `F` fixed too, the generic given the set of features last.
    ([$($up:tt)*] { $f:ident <$($g:ident: $b:path),*> ($($a:ident: $t:ty),*) $(-> $r:ty)?; [$($k:ident),*] }
        { [$($fargs:tt)*] [$($v:tt)*] [$($rf:tt)*] }) => {
        #[allow(unused_imports)]
        pub use $($up)* *;
        /// The element function with the query's hits holding `I`, its own `O` and the features `F`.
        #[allow(dead_code, non_upper_case_globals)]
        pub struct Holds<I, O, F $(, const $k: u32)*>(std::marker::PhantomData<(I, O, F)>);
        #[allow(non_upper_case_globals)]
        impl<I: mr_core::Set, O: mr_core::Set, F: mr_core::Set $(, const $k: u32)*> Holds<I, O, F $(, $k)*> {
            #[inline]
            #[allow(clippy::too_many_arguments)]
            pub fn $f<$($g: $b + ?Sized),*>($($a: $t),* $($fargs)*) $(-> $r)? {
                $($up)* $f($($a,)* <F as mr_core::Set>::NONE $($v)* $($rf)*)
            }
        }
    };
    ([$($up:tt)*] { $f:ident <$($g:ident: $b:path),*> ($($a:ident: $t:ty),*) $(-> $r:ty)?; [$($k:ident),*] }) => {
        #[allow(unused_imports)]
        pub use $($up)* *;
        /// The element function with the query's hits holding `I` and its own `O`.
        #[allow(dead_code, non_upper_case_globals)]
        pub struct Holds<I, O $(, const $k: u32)*>(std::marker::PhantomData<(I, O)>);
        #[allow(non_upper_case_globals)]
        impl<I: mr_core::Set, O: mr_core::Set $(, const $k: u32)*> Holds<I, O $(, $k)*> {
            #[inline]
            #[allow(clippy::too_many_arguments)]
            pub fn $f<$($g: $b + ?Sized),*>($($a: $t),*) $(-> $r)? {
                $($up)* $f($($a),*)
            }
        }
    };
}
pub(crate) use holdings_leaf;

/// The scalar code naming the element functions of the modules [`holdings`] makes:
/// `holdings_code!("NAME", "hits")` or `holdings_code!("NAME", ["OTHER", ..], "hits")` (the
/// component's other functions it names; `["OTHER", ..; "OF", ..]`: those after the `;` of the same
/// `Holds` as `NAME`, whose sets fix theirs, the component's own `impl` of `Holds` giving them),
/// `NAME` of the `Holds` the holdings of output `hits`
/// and of input `query` (if it calls one: `.., "hits", "query"`) choose, its `I` and `O` chosen
/// part by part. `holdings_code!(..; [FEATURE NAMES])`: of [`holdings`] stating features, `F`
/// the set the node's features choose (`featured_code!` alike). `..; const [KNOBS]` last: of
/// [`holdings`] stating them, each constant of `Holds` the value of the knob needing
/// recompilation of its name reaching the node (`$knob.NAME`, as WGSL splices it).
macro_rules! holdings_code {
    ($f:literal, [$($m:literal),* $(; $($of:literal),+)?], $hits:literal $(, $q:literal)? $(; const [$($k:ident),*])?) => {
        $crate::edges::ray_query::declared!(holdings_lines, [[$f $($(, $of)+)?] [$($m),*] [$($($k),*)?] []], $hits $(, $q)?)
    };
    ($f:literal, [$($m:literal),* $(; $($of:literal),+)?], $hits:literal $(, $q:literal)?; [$($n:tt)*]
        $(; const [$($k:ident),*])?) => {
        $crate::edges::ray_query::declared!(holdings_lines, [[$f $($(, $of)+)?] [$($m),*] [$($($k),*)?] [$($n)*]], $hits $(, $q)?)
    };
    ($f:literal, $hits:literal $(, $q:literal)?; const $knobs:tt) => {
        $crate::edges::ray_query::holdings_code!($f, [], $hits $(, $q)?; const $knobs)
    };
    ($f:literal, $hits:literal $(, $q:literal)? $(; $feat:tt $(; const $knobs:tt)?)?) => {
        $crate::edges::ray_query::holdings_code!($f, [], $hits $(, $q)? $(; $feat $(; const $knobs)?)?)
    };
}
pub(crate) use holdings_code;

/// The lines of [`holdings_code`]: `I` and `O` of the `Holds` named each a choice per part, by
/// input `query` and output `hits`, or both by `hits` where it calls no query; `F`, where it
/// states features, a choice per feature.
macro_rules! holdings_lines {
    ([$(($x:ty, $n:literal, $id:ident)),*], $names:tt, $hits:literal) => {
        $crate::edges::ray_query::holdings_lines!(@lines [$(($n, $id)),*] $names $hits, $hits)
    };
    ([$(($x:ty, $n:literal, $id:ident)),*], $names:tt, $hits:literal, $q:literal) => {
        $crate::edges::ray_query::holdings_lines!(@lines [$(($n, $id)),*] $names $q, $hits)
    };
    (@lines $parts:tt [[$f:literal $(, $of:literal)*] [$($m:literal),*] $k:tt $feat:tt] $i:literal, $o:literal) => {
        concat!(
            module_path!(), "::holds::{",
            $crate::edges::ray_query::holdings_lines!(@of $parts $k $feat $i, $o, $f),
            $(", ", $crate::edges::ray_query::holdings_lines!(@of $parts $k $feat $i, $o, $of),)*
            $(", ", $m,)* "}\n"
        )
    };
    // Function `f` of the `Holds` chosen.
    (@of $parts:tt [$($k:ident),*] $feat:tt $i:literal, $o:literal, $f:literal) => {
        concat!(
            "Holds::<\n",
            $crate::edges::ray_query::holdings_lines!(@set $parts $i), ",\n",
            $crate::edges::ray_query::holdings_lines!(@set $parts $o), "\n",
            $crate::edges::ray_query::holdings_lines!(@features $feat),
            $(", $knob.", stringify!($k), "\n",)*
            ">::", $f
        )
    };
    // The set held by `PORT`: each part `Has` where it holds it, else `Skip` (`Not`, unnamed).
    (@set [$(($n:literal, $id:ident)),*] $port:literal) => {
        concat!(
            $("$holds ", $port, ".", $n, "\n::mr_core::Has<::", module_path!(), "::holds::parts::", stringify!($id),
                ",\n$else\n::", module_path!(), "::holds::parts::Skip<\n$end\n",)*
            "::mr_core::Nil", $($crate::edges::ray_query::holdings_lines!(@close $id),)*
        )
    };
    (@close $id:ident) => { ">" };
    (@features []) => { "" };
    (@features [$($feat:tt)+]) => { concat!(",\n", $crate::featured::featured_lines!([$($feat)+])) };
}
pub(crate) use holdings_lines;

/// The empty ray query: nothing to hit.
struct Misses;

impl Finds for Misses {
    fn find<S: Members>(&self, _: &Ray, _: f32, _: S) -> Option<Hit<S>> {
        None
    }
}

fn misses() -> mr_core::Value {
    Box::new(Arc::new(Misses) as Value)
}

/// The query port of the set holding the parts set in `held`; the stored form of what it
/// answers with a list of hits, as a field of them.
fn query_variant(held: u32) -> Port {
    let w = words(held);
    let hits = Stored { types: w.types, fields: w.fields, measure: Some(measure), held, ..Stored::new(w.fields.len(), upload_field, download_field) };
    Port::of::<Value>("")
        .code("scalar", concat!(module_path!(), "::{open, narrow, given}"))
        .code("wgsl", WGSL)
        .code("wgsl", SIDE_WGSL)
        .code("wgsl", PLACE_WGSL)
        .code("wgsl", CELL_WGSL)
        .element(hits)
        .empty(mr_core::Empty { native: misses, code: w.empty, offers: &[] })
        .category(Category::new(
            "ray queries",
            "Asked along a ray, answers with the first hit.",
        ))
        .parts(Parts { parts: PARTS, variant: mr_core::variant(query_variant), stated: &[], members: false, input_knobs: &[] })
        .follows(FOLLOWS)
}

/// A port carrying a ray query (as declared: its hits holding no part). Its empty value: every
/// ray misses. Its WGSL code: `cast` returns the port's element (`$type.PORT`), the hit holding
/// what the port holds.
pub fn port(name: &'static str) -> Port {
    // A walk with code on every device; cells, whose hits have an exit; triangles, whose faces
    // lie along no axis and whose hits have weights; and triangles with code on every device.
    Port { name, ..query_variant(0) }.generators(&["dda_query", "cells_query", "mesh_query", "tried_query"])
}

/// A query whose hits hold every part (a known answer's own query), asked with any set: each hit
/// kept in the set asked.
pub struct Kept<Q>(pub Q);

impl<Q: RayQuery<Full>> Finds for Kept<Q> {
    #[inline]
    fn find<S: Members>(&self, ray: &Ray, tmax: f32, none: S) -> Option<Hit<S>> {
        self.0.cast(ray, tmax).map(|h| h.kept_in(none))
    }
}

/// A query asked without what a caster's hits give themselves ([`CAST`]): never asked of it.
pub struct Asked(Value, u32);

impl Finds for Asked {
    #[inline]
    fn find<S: Members>(&self, ray: &Ray, tmax: f32, none: S) -> Option<Hit<S>> {
        self.0.find_held(ray, tmax, Held::new(none.bits() & !self.1)).map(|h| h.kept_in(none))
    }
}

/// The query on input `i`, asked with the parts its reader asks but those a caster's hits give
/// themselves ([`CAST`]).
pub fn input(io: &Io, i: usize) -> Asked {
    let v: &Value = io.input(i);
    let cast = PARTS.iter().enumerate().filter(|(_, p)| CAST.contains(&p.name)).fold(0, |a, (b, _)| a | 1 << b);
    Asked(v.clone(), cast)
}

/// The query `v` for built code whose reader takes fewer parts than the query holds: the query
/// itself, asked with what its reader asks.
pub fn narrow(v: &mr_core::Value, _: u32) -> mr_core::Value {
    Box::new(v.downcast_ref::<Value>().expect("a ray query").clone())
}

/// A cell and its material.
pub type Cell = ([i32; 3], u16);

/// The references' walk as it stands by default ([`Rules::default`]).
pub(crate) fn nearest_cell<O: Members>(cells: &[([i32; 3], u16)], ray: &Ray, tmax: f32, none: O) -> Option<Hit<O>> {
    touched_cell(cells, ray, tmax, Rules::default(), none)
}

/// How a ray meets cells where it touches their faces, edges or corners (it starts on a face
/// two cells share, passes exactly through an edge or corner between cells): the corner case
/// [`CONTACT`]'s answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Contact {
    /// Cells are closed boxes along every axis the ray moves on: a cell it only touches is hit
    /// at the touch; of equal `t` as [`Tie`] says; the normal is the axis entered last, of those
    /// entered at once the one crossed first ([`Rules::crossing`]).
    Touch,
    /// The cells a walk stepping one face at a time visits: it starts in the cell holding the
    /// origin (each axis `[lo, lo + 1)`), crosses the faces in the order met, of faces met at
    /// once in the order of [`Rules::crossing`]; a cell it is in for no length is visited only
    /// when it enters it by axes crossed before those it leaves by. Of equal `t` the first
    /// visited; the normal is the axis of the last face crossed into the cell.
    Step,
}

/// How a ray meets faces, edges and corners of cells ([`Contact`]): a corner case of every node type
/// giving a ray query over cells, exercised by [`CONTACTS`].
pub const CONTACT: mr_core::Case = mr_core::Case {
    name: "contact",
    doc: "how a ray meets faces, edges and corners: 0 touch, 1 step (Contact), 2 any",
    answers: &[mr_core::Mode { value: 0.0, name: "touch" }, mr_core::Mode { value: 1.0, name: "step" }],
    any: any(2.0),
    made: &[CONTACTS],
};

/// The order faces met at once are crossed in ([`Rules::crossing`]): a corner case of the same types.
pub const CROSSING: mr_core::Case = mr_core::Case {
    name: "crossing",
    doc: "the order faces met at once are crossed in: 0 xyz, 1 xzy, 2 yxz, 3 yzx, 4 zxy, 5 zyx, 6 any",
    answers: &[
        mr_core::Mode { value: 0.0, name: "xyz" },
        mr_core::Mode { value: 1.0, name: "xzy" },
        mr_core::Mode { value: 2.0, name: "yxz" },
        mr_core::Mode { value: 3.0, name: "yzx" },
        mr_core::Mode { value: 4.0, name: "zxy" },
        mr_core::Mode { value: 5.0, name: "zyx" },
    ],
    any: any(6.0),
    made: &[],
};

/// Which of the cells touched at equal `t` is hit ([`Tie`]): a corner case of the same types.
pub const TIE: mr_core::Case = mr_core::Case {
    name: "tie",
    doc: "of cells touched at equal t: 0 held (half-open, the first listed), 1 the first by (x, y, z) of the closed cells (Tie), 2 any of those touched",
    answers: &[mr_core::Mode { value: 0.0, name: "held" }, mr_core::Mode { value: 1.0, name: "first" }],
    any: any(2.0),
    made: &[],
};

impl Contact {
    /// The mode the knob's value picks.
    pub fn of(value: f64) -> Contact {
        if value == 1.0 { Contact::Step } else { Contact::Touch }
    }
}

/// Which of several cells touched at equal `t` is hit ([`Contact::Touch`]; a walk stepping
/// visits one at a time): the answers of the corner case [`TIE`], a nearest-wins scatter's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tie {
    /// Along an axis the ray does not move on a cell holds `[lo, lo + 1)`, so of the cells
    /// sharing a face whose plane the ray runs in one is met; of equal `t` the first listed.
    Held,
    /// Cells are closed along every axis, so a ray in a shared face's plane meets both cells; of
    /// equal `t` the first by (x, y, z), the order the world's faces are listed in by cell.
    First,
}

/// How the walk references decide their corner cases.
#[derive(Clone, Copy, Debug)]
pub struct Rules {
    pub contact: Contact,
    /// The order in which faces met at once (through an edge or a corner) are crossed: the
    /// corner case `crossing`; its free mode `any` is what rounded distances decide.
    pub crossing: [usize; 3],
    pub tie: Tie,
}

impl Default for Rules {
    fn default() -> Rules {
        Rules { contact: Contact::Touch, crossing: [0, 1, 2], tie: Tie::Held }
    }
}

/// The orders of [`Rules::crossing`], in the values' order of the knob `crossing`.
const CROSSINGS: [[usize; 3]; 6] = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]];

/// The free answer of a case of hits: the value `value` of the knob covering it.
pub const fn any(value: f64) -> Option<mr_core::Mode> {
    Some(mr_core::Mode { value, name: "any" })
}

/// Of things met at equal t the first by the shared order, whatever tree or grid finds them.
pub(crate) const ORDERED: mr_core::Keeps = mr_core::Keeps { case: "tie", mode: "ordered", apis: &[] };

/// The rank of a reference of hits ([`rank_knob`]).
pub(crate) const RANK: mr_core::Rank = mr_core::Rank { knob: "rank", most: 64 };

/// The knob of [`RANK`].
pub(crate) fn rank_knob() -> mr_core::KnobDecl {
    mr_core::KnobDecl { name: RANK.knob, default: Some(0.0), doc: "where a case is left free (`any`): which of the distinct answers allowed, the last where there are fewer", ..Default::default() }
}

/// What a walk reference's knobs allow: the ways to decide, and which of the answers they give.
#[derive(Clone, Debug)]
pub(crate) struct Allowed {
    /// Each way to decide: one, or where a case is free one per mode of it.
    rules: Vec<Rules>,
    /// Every cell touched at the nearest t is an answer ([`Tie`] left free).
    tied: bool,
    /// Which of the distinct answers, in the order the ways give them.
    rank: usize,
}

impl Allowed {
    /// What the knobs say.
    pub fn of(k: &mr_core::Knobs) -> Allowed {
        let contacts = match k.get("contact") {
            2.0 => vec![Contact::Touch, Contact::Step],
            v => vec![Contact::of(v)],
        };
        let crossings = match k.get("crossing") {
            6.0 => CROSSINGS.to_vec(),
            v => vec![CROSSINGS[v.clamp(0.0, 5.0) as usize]],
        };
        let tied = k.get("tie") == 2.0;
        let mut rules = vec![];
        for &contact in &contacts {
            for &crossing in &crossings {
                let ties = match k.get("tie") {
                    // A walk stepping is half-open in either mode.
                    2.0 if contact == Contact::Touch => vec![Tie::Held, Tie::First],
                    1.0 => vec![Tie::First],
                    _ => vec![Tie::Held],
                };
                rules.extend(ties.into_iter().map(|tie| Rules { contact, crossing, tie }));
            }
        }
        Allowed { rules, tied, rank: k.get(RANK.knob) as usize }
    }
}

/// The rays asked of a ray query that exercise [`Contact`]: from points on faces, through edges
/// and corners between cells, along faces; and the ends of what a hit may be at, a share of them
/// asked up to exactly the `t` of a hit, a share from exactly where something is met. A region of
/// what is asked of the query, not of the query itself (every query lies inside); a probe states
/// the knobs making its rays so.
pub(crate) const CONTACTS: mr_core::Region = mr_core::Region { name: "contacts", ty: std::any::TypeId::of::<Value>, takes: mr_core::Takes::Nothing, test: |_, _| true };

impl Rules {
    /// The corner cases the walk references cover.
    const CASES: [mr_core::Case; 3] = [CONTACT, CROSSING, TIE];

    /// The walk references' knobs, at their defaults [`Rules::default`].
    pub fn knobs() -> Vec<mr_core::KnobDecl> {
        Rules::CASES.iter().map(mr_core::Case::knob).chain([rank_knob()]).collect()
    }

    /// The walk references' cases, by those knobs.
    pub(crate) fn cases() -> mr_core::Cases {
        mr_core::Cases { covers: Rules::CASES.map(mr_core::Covers::of).to_vec(), rank: Some(RANK), ..Default::default() }
    }

    /// For a technique meeting boxes by distances the device's division rounds: closed along the
    /// axes the ray moves on, so a cell only touched is met or not and of faces met at once any is
    /// crossed first; half-open along one it does not ([`Tie::Held`]).
    pub(crate) fn boxes() -> mr_core::Cases {
        let keeps = [("contact", "any"), ("crossing", "any"), ("tie", "held")].map(|(case, mode)| mr_core::Keeps { case, mode, apis: &[] });
        mr_core::Cases { keeps: keeps.to_vec(), ..Default::default() }
    }

    /// For a technique whose walk steps ([`Contact::Step`]): cells half-open, crossing in the axes' order in
    /// scalar, where its distances round as the reference's, in any in WGSL (whose division is
    /// exact to a few rounding steps, so which of two faces met at once is nearer is the
    /// device's rounding).
    pub(crate) fn stepping() -> mr_core::Cases {
        let keeps = |case, mode, apis| mr_core::Keeps { case, mode, apis };
        mr_core::Cases { keeps: vec![keeps("contact", "step", &[]), keeps("tie", "held", &[]), keeps("crossing", "xyz", &["scalar"]), keeps("crossing", "any", &["wgsl"])], ..Default::default() }
    }
}

/// The loss of a technique whose distances are divided by the device, `(face - origin) / dir`:
/// on a GPU not rounded correctly, so a hit's `t` is a few rounding steps off.
pub(crate) const DIVIDED: mr_core::Loss = mr_core::Loss::Rounding(&[("gpu", 2)]);

/// The references' walk, by `rules`: `ray` against the box of every cell of `cells`, the
/// nearest kept (references list cells in (z, y, x) order). Slow by design and simple enough to
/// trust.
pub(crate) fn nearest_cell_in<O: Members>(cells: &[([i32; 3], u16)], ray: &Ray, tmax: f32, rules: Rules, none: O) -> Option<Hit<O>> {
    match rules.contact {
        Contact::Touch => touched_cell(cells, ray, tmax, rules, none),
        Contact::Step => stepped_cell(cells, ray, tmax, rules.crossing, none),
    }
}

/// The answer by `allowed`: of one way to decide as [`nearest_cell_in`], else the one of its rank.
pub(crate) fn nearest_cell_by<O: Members>(world: &Binned, ray: &Ray, tmax: f32, allowed: &Allowed, none: O) -> Option<Hit<O>> {
    let cells = &world.touchable(ray, tmax)[..];
    let mut answers = vec![];
    for &rules in &allowed.rules {
        if allowed.tied && rules.contact == Contact::Touch {
            let mut near = vec![];
            touched(cells, ray, tmax, rules, none).for_each(|h| tied(&mut near, h));
            allow_all(&mut answers, &near);
        } else {
            allow(&mut answers, nearest_cell_in(cells, ray, tmax, rules, none));
        }
    }
    ranked(&answers, allowed.rank).flatten()
}

/// The cells of `cells` the ray touches as closed boxes, each tested: what [`Binned`] finds
/// through its bins.
#[cfg(test)]
fn touchable(cells: &[Cell], ray: &Ray, tmax: f32) -> Vec<Cell> {
    cells.iter().copied().filter(|&c| touch(c, ray, tmax, CLOSED, Plain::NONE).is_some()).collect()
}

/// Every cell closed ([`Contact::Touch`], [`Tie::First`]).
const CLOSED: Rules = Rules { contact: Contact::Touch, crossing: [0, 1, 2], tie: Tie::First };

/// A world's cells as listed, binned once into nested boxes (each half of its parent's cells,
/// split at the median along its longest side) so that a ray looks only into the boxes it
/// meets.
pub(crate) struct Binned {
    cells: Vec<Cell>,
    /// The boxes, the root first; a parent before its children.
    bins: Vec<Bin>,
    /// The cells' indices, each box's a range of them.
    order: Vec<u32>,
}

/// A box around some of the cells: corners `lo`, `hi` (whole numbers), and either its two
/// halves or its cells (`order[from..to]`).
struct Bin {
    lo: [f32; 3],
    hi: [f32; 3],
    halves: Option<[usize; 2]>,
    from: usize,
    to: usize,
}

/// The most cells a box holds without being split.
const BINNED: usize = 8;

impl From<Vec<Cell>> for Binned {
    fn from(cells: Vec<Cell>) -> Binned {
        let mut world = Binned { order: (0..cells.len() as u32).collect(), cells, bins: vec![] };
        world.split(0, world.cells.len());
        world
    }
}

impl Binned {
    /// Adds the box of `order[from..to]`, split while it holds more than [`BINNED`]; its index.
    fn split(&mut self, from: usize, to: usize) -> usize {
        let (mut lo, mut hi) = ([i32::MAX; 3], [i32::MIN; 3]);
        for &i in &self.order[from..to] {
            let c = self.cells[i as usize].0;
            (0..3).for_each(|a| (lo[a], hi[a]) = (lo[a].min(c[a]), hi[a].max(c[a] + 1)));
        }
        let at = self.bins.len();
        let (lo, hi) = (lo.map(|v| v as f32), hi.map(|v| v as f32));
        self.bins.push(Bin { lo, hi, halves: None, from, to });
        if to - from > BINNED {
            let a = (0..3).max_by(|&a, &b| (hi[a] - lo[a]).total_cmp(&(hi[b] - lo[b]))).unwrap_or(0);
            let mid = from + (to - from) / 2;
            let cells = &self.cells;
            self.order[from..to].select_nth_unstable_by_key(mid - from, |&i| cells[i as usize].0[a]);
            let halves = [self.split(from, mid), self.split(mid, to)];
            self.bins[at].halves = Some(halves);
        }
        at
    }

    /// The cells the ray touches as closed boxes ([`CLOSED`]), in the order listed: every way
    /// to decide meets only these, so each looks at them alone. A box holds its cells' boxes and
    /// is met by the same arithmetic (rounding keeps the order of what it rounds), so a ray
    /// touching a cell meets every box around it.
    fn touchable(&self, ray: &Ray, tmax: f32) -> Vec<Cell> {
        let (mut seen, mut open) = (vec![], vec![]);
        if !self.cells.is_empty() {
            open.push(0);
        }
        while let Some(b) = open.pop() {
            let bin: &Bin = &self.bins[b];
            if !meets(bin.lo, bin.hi, ray, tmax) {
                continue;
            }
            match bin.halves {
                Some(halves) => open.extend(halves),
                None => seen.extend_from_slice(&self.order[bin.from..bin.to]),
            }
        }
        seen.sort_unstable();
        let cells = seen.into_iter().map(|i| self.cells[i as usize]);
        cells.filter(|&c| touch(c, ray, tmax, CLOSED, Plain::NONE).is_some()).collect()
    }
}

/// Whether the ray meets the closed box from `lo` to `hi` within `tmax`: [`touch`] of
/// [`CLOSED`] over a box of any size, step for step.
fn meets(lo: [f32; 3], hi: [f32; 3], ray: &Ray, tmax: f32) -> bool {
    let (mut t0, mut t1) = (0.0f32, tmax);
    for a in CLOSED.crossing {
        let (o, d) = (ray.origin[a], ray.dir[a]);
        if d == 0.0 {
            if o < lo[a] || o > hi[a] {
                return false;
            }
            continue;
        }
        let (ta, tb) = ((lo[a] - o) / d, (hi[a] - o) / d);
        let (near, far) = if ta < tb { (ta, tb) } else { (tb, ta) };
        if near > t0 {
            t0 = near;
        }
        t1 = t1.min(far);
    }
    t0 <= t1
}

/// Adds `h` to the hits `near` (all of one t) if it is as near, in their place if nearer.
pub(crate) fn tied<O: Members>(near: &mut Vec<Hit<O>>, h: Hit<O>) {
    if near.first().is_some_and(|n| h.t < n.t) {
        near.clear();
    }
    if near.first().is_none_or(|n| h.t == n.t) && !near.iter().any(|n| same(n, &h)) {
        near.push(h);
    }
}

/// Adds `answer` to the distinct answers `answers`.
pub fn allow<O: Members>(answers: &mut Vec<Option<Hit<O>>>, answer: Option<Hit<O>>) {
    let alike = |a: &Option<Hit<O>>| match (a, &answer) {
        (Some(a), Some(b)) => same(a, b),
        (a, b) => a.is_none() && b.is_none(),
    };
    if !answers.iter().any(alike) {
        answers.push(answer);
    }
}

/// Adds each of the equally near hits `near` to the distinct answers `answers`; a miss where
/// there is none.
pub(crate) fn allow_all<O: Members>(answers: &mut Vec<Option<Hit<O>>>, near: &[Hit<O>]) {
    if near.is_empty() {
        allow(answers, None);
    }
    near.iter().for_each(|h| allow(answers, Some(*h)));
}

/// What is hit of several things met at equal t: the answers of the corner case `tie` of hits of
/// sets seen through a camera, by the names their node types give them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Equal {
    /// The least by the things' own order.
    Ordered,
    /// The first or the last of the set as given.
    First,
    Last,
    /// Any: the one of the rank, in the order of the set.
    Any,
}

impl Equal {
    /// The answer to `case` its knob's `value` picks.
    pub fn of(case: &mr_core::Case, value: f64) -> Equal {
        match case.answers.iter().chain(&case.any).find(|m| m.value == value).map(|m| m.name) {
            Some("first") => Equal::First,
            Some("last") => Equal::Last,
            Some("any") => Equal::Any,
            _ => Equal::Ordered,
        }
    }

    /// The nearest of the things `met`, each with its t: of those equally near what it says, all of
    /// them where any is right, none where none is met; `order` tells the lesser of two.
    pub fn nearest<T: Copy, K: PartialOrd>(self, met: impl Iterator<Item = (f32, T)>, order: impl Fn(&T) -> K) -> Vec<(f32, T)> {
        let mut near: Vec<(f32, T)> = vec![];
        for (t, x) in met {
            match near.first() {
                Some(&(nt, _)) if t > nt => continue,
                Some((nt, n)) if t == *nt => match self {
                    Equal::Ordered if order(&x) < order(n) => near.clear(),
                    Equal::Ordered | Equal::First => continue,
                    Equal::Last => near.clear(),
                    Equal::Any => {}
                },
                _ => near.clear(),
            }
            near.push((t, x));
        }
        near
    }
}

/// The equally near hits `near` as answers: a miss where there is none.
pub(crate) fn or_miss<O: Members>(near: Vec<Hit<O>>) -> Vec<Option<Hit<O>>> {
    if near.is_empty() { vec![None] } else { near.into_iter().map(Some).collect() }
}

/// The distinct answers of a ray's hits with the case `edge` of its camera left free: `cast`, then
/// those of its `sides` ([`crate::sides::allowed`]).
pub(crate) fn allowed<O: Members>(cast: Vec<Option<Hit<O>>>, sides: impl Iterator<Item = Vec<Option<Hit<O>>>>) -> Vec<Option<Hit<O>>> {
    crate::sides::allowed(cast, sides, |all, a| allow(all, a))
}

/// The same answer, 0 and -0 told apart.
fn same<O: Members>(a: &Hit<O>, b: &Hit<O>) -> bool {
    a == b && a.t.to_bits() == b.t.to_bits()
}

/// The answer of rank `rank`; the last where there are fewer, none where there is none.
pub(crate) fn ranked<A: Copy>(answers: &[A], rank: usize) -> Option<A> {
    answers.get(rank).or(answers.last()).copied()
}

/// The nearest of `cells` as closed boxes ([`Contact::Touch`]).
fn touched_cell<O: Members>(cells: &[Cell], ray: &Ray, tmax: f32, rules: Rules, none: O) -> Option<Hit<O>> {
    let mut best: Option<Hit<O>> = None;
    for h in touched(cells, ray, tmax, rules, none) {
        let later = |b: Hit<O>| b.t < h.t || (b.t == h.t && (rules.tie == Tie::Held || b.cell < h.cell));
        if !best.is_some_and(later) {
            best = Some(h);
        }
    }
    best
}

/// Each of `cells` met as a closed box ([`Contact::Touch`]), in the order listed.
fn touched<O: Members>(cells: &[Cell], ray: &Ray, tmax: f32, rules: Rules, none: O) -> impl Iterator<Item = Hit<O>> {
    cells.iter().filter_map(move |&c| touch(c, ray, tmax, rules, none))
}

/// The cell `(cell, material)` met as a closed box ([`Contact::Touch`]), if it is.
fn touch<O: Members>((cell, material): Cell, ray: &Ray, tmax: f32, rules: Rules, none: O) -> Option<Hit<O>> {
    let (mut t0, mut t1, mut axis) = (0.0f32, tmax, None);
    for a in rules.crossing {
        let (o, d, lo) = (ray.origin[a], ray.dir[a], cell[a] as f32);
        if d == 0.0 {
            if o < lo || o > lo + 1.0 || (o == lo + 1.0 && rules.tie == Tie::Held) {
                return None;
            }
            continue;
        }
        let (ta, tb) = ((lo - o) / d, (lo + 1.0 - o) / d);
        let (near, far) = if ta < tb { (ta, tb) } else { (tb, ta) };
        if near > t0 {
            (t0, axis) = (near, Some(a));
        }
        t1 = t1.min(far);
    }
    (t0 <= t1).then(|| Hit::of(none, t0, cell, material).orientation(|| face(axis, ray.dir)))
}

/// The first cell of `cells` a walk stepping face by face visits ([`Contact::Step`]), faces met
/// at once crossed in the order `crossing`, each cell tested on its own: the distances at which
/// the ray enters and leaves each axis's slab of it.
fn stepped_cell<O: Members>(cells: &[([i32; 3], u16)], ray: &Ray, tmax: f32, crossing: [usize; 3], none: O) -> Option<Hit<O>> {
    // The best so far, ordered by (t in, t out, axes entered at t in).
    let mut best: Option<(Hit<O>, f32, usize)> = None;
    'cells: for &(cell, material) in cells {
        let (mut entry, mut exit) = ([None; 3], [f32::INFINITY; 3]);
        for a in 0..3 {
            let (o, d, lo) = (ray.origin[a], ray.dir[a], cell[a] as f32);
            let inside = o >= lo && o < lo + 1.0;
            if d == 0.0 {
                if !inside {
                    continue 'cells;
                }
                continue;
            }
            let (enter, leave) = if d > 0.0 { ((lo - o) / d, (lo + 1.0 - o) / d) } else { ((lo + 1.0 - o) / d, (lo - o) / d) };
            if !inside {
                if enter < 0.0 {
                    continue 'cells;
                }
                entry[a] = Some(enter);
            }
            exit[a] = leave;
        }
        let t_in = entry.iter().flatten().fold(0.0f32, |m, &e| m.max(e));
        let t_out = exit.iter().fold(f32::INFINITY, |m, &e| m.min(e));
        if t_in > tmax || t_in > t_out {
            continue;
        }
        // As places in the order of crossing.
        let entering: Vec<usize> = (0..3).filter(|&k| entry[crossing[k]] == Some(t_in)).collect();
        if t_in == t_out && !entering.is_empty() {
            let leaving = (0..3).find(|&k| exit[crossing[k]] == t_out).unwrap_or(3);
            if entering.iter().any(|&k| k > leaving) {
                continue;
            }
        }
        let axis = entering.last().map(|&k| crossing[k]);
        let t = axis.map_or(t_in, |a| entry[a].expect("entered"));
        let key = (t_in, t_out, entering.len());
        if best.as_ref().is_some_and(|(b, out, n)| (b.t, *out, *n) <= key) {
            continue;
        }
        best = Some((Hit::of(none, t, cell, material).orientation(|| face(axis, ray.dir)), t_out, entering.len()));
    }
    best.map(|(h, ..)| h)
}

/// For known answers: rays asked with their `tmax` and the hit expected of each (`None`: none),
/// its orientation too (known answers are run on whole values).
pub fn answers(asked: Vec<(Ray, f32, Option<Hit<Full>>)>) -> mr_core::known::Expect {
    mr_core::known::Expect::asked(move |q: &Value| {
        asked
            .iter()
            .filter_map(|(ray, tmax, want)| {
                let got: Option<Hit<Full>> = q.cast(ray, *tmax);
                (got != *want).then(|| format!("{ray:?} up to {tmax}: {got:?}, expected {want:?}"))
            })
            .collect()
    })
}

#[cfg(test)]
mod ends;
#[cfg(test)]
pub(crate) mod mixed;
#[cfg(feature = "planted")]
pub(crate) mod batch;
pub mod trees;
pub mod laid;
pub mod beside;
pub mod bodies;
pub mod panes;

#[cfg(feature = "planted")]
pub mod planted;

/// Hits alike but for the triangle they name differ by [`WRONG_TRIANGLE`]; at another t by the t
/// alone; hits naming one triangle by their weights.
#[test]
fn a_hit_naming_another_triangle_is_told() {
    let hit = |t: f32, w: f32, id: u32| Hit::<Full>::new(t, [0; 3], 1).with::<Weights>(|| Weighed([w, 0.25], id));
    let kinds = |a, b| (Hit::MEASURE.unwrap())(&a, &b).iter().map(|d| d.kind).collect::<Vec<_>>();
    assert_eq!(kinds(hit(1.0, 0.25, 1), hit(1.0, 0.25, 1)), [""; 0]);
    assert_eq!(kinds(hit(1.0, 0.25, 1), hit(1.0, 0.25, 2)), [WRONG_TRIANGLE]);
    assert_eq!(kinds(hit(1.0, 0.25, 1), hit(1.5, 0.25, 2)), ["t"]);
    assert_eq!(kinds(hit(1.0, 0.25, 1), hit(1.0, 0.5, 1)), [WEIGHTS]);
}

/// A walk over cells to test: the hit of a ray cast into them.
#[cfg(test)]
type Caster<'a> = &'a dyn Fn(&[Cell], &Ray) -> Option<Hit<Full>>;

/// Rays from a generator of fixed seed, a third of them on a grid of quarters (so that faces are
/// met at once), against cells within `[-1, 5)`: the hits up to t = 1000 of each of `walks` over
/// them are the reference's stepping's, bit by bit, rays meeting faces at once among them.
#[cfg(test)]
pub(crate) fn hits_what_the_references_stepping_hits(walks: [Caster; 2]) {
    let mut seed = 12345u64;
    let mut random = move || mr_seeded::below(&mut seed, 1000) as f32 / 1000.0;
    let (mut bad, mut first) = (0, None);
    for k in 0..3000 {
        let mut cells: Vec<Cell> = (0..40).map(|_| ([0; 3].map(|_| (random() * 6.0) as i32 - 1), 1)).collect();
        cells.sort_by_key(|c| (c.0[2], c.0[1], c.0[0]));
        cells.dedup_by_key(|c| c.0);
        let snap = |v: f32| if k % 3 == 0 { (v * 4.0).round() / 4.0 } else { v };
        let origin = [0; 3].map(|_| snap(random() * 12.0 - 3.0));
        let dir = [0; 3].map(|_| snap(random() * 2.0 - 1.0));
        let ray = Ray { origin, dir };
        let rules = Rules { contact: Contact::Step, ..Rules::default() };
        let want = nearest_cell_in(&cells, &ray, 1000.0, rules, Full::NONE);
        let bits = |h: Option<Hit<Full>>| h.map(|h| (h.t.to_bits(), h.cell, h.part::<Orientation>().map(f32::to_bits)));
        for walk in walks {
            let got = walk(&cells, &ray);
            if bits(got) != bits(want) {
                bad += 1;
                first.get_or_insert_with(|| format!("{ray:?}: got {:?}, want {:?}", bits(got), bits(want)));
            }
        }
    }
    assert_eq!(bad, 0, "the first {first:?}");
}

/// The walk references' modes of their cases, worked by hand.
pub(crate) mod worked {
    use super::*;
    use mr_core::known::{Frame, Known};

    /// The cells of a world (at most one run of cells over any (x, z)) and the rays asked of it.
    type World = (Vec<Cell>, Vec<Asked>);

    /// A ray, its `tmax` and the hit expected.
    type Asked = (Ray, f32, Option<Hit<Full>>);

    const X: usize = 0;
    const Y: usize = 1;
    const Z: usize = 2;

    /// What mode `mode` of case `case` decides where the rays meet cells as `contact` says, every
    /// other knob at its default.
    fn decided(case: &str, mode: &str, contact: &str) -> Vec<World> {
        let ray = |origin, dir| Ray { origin, dir };
        let hit = |t, cell, normal| Some(axis_hit(t, cell, normal, 1));
        let step = match contact {
            "touch" => false,
            "step" => true,
            _ => panic!("no answers for contact {contact}"),
        };
        let one = |cell: [i32; 3], asked| (vec![(cell, 1)], asked);
        match (case, mode) {
            ("contact", "touch" | "step") => {
                // From (1, 0.5, 0.5), on the face x = 1 of the cell at 0: closed, the cell holds the
                // point, hit at 0 whichever way. Half-open, the point is in (1, 0, 0): +x leaves the
                // cell behind, -x enters it at once by the face x = 1. From x = -2 its face x = 0 is
                // met at t = 2, nothing touched.
                let on = [1.0, 0.5, 0.5];
                let inside = hit(0.0, [0; 3], [0; 3]);
                let (ahead, back) = if step { (None, hit(0.0, [0; 3], [1, 0, 0])) } else { (inside, inside) };
                let start = one(
                    [0; 3],
                    vec![
                        (ray(on, [1.0, 0.0, 0.0]), 100.0, ahead),
                        (ray(on, [-1.0, 0.0, 0.0]), 100.0, back),
                        (ray([-2.0, 0.5, 0.5], [1.0, 0.0, 0.0]), 100.0, hit(2.0, [0; 3], [-1, 0, 0])),
                    ],
                );
                // From the middle of (0, 0, 0) along (1, 1, 0), through the edge x = y = 1 at t = 0.5,
                // x before y. Closed, the cells across x, across y and across both are each touched
                // there (the last by the axis crossed first, x). Stepping goes across x, then across
                // y: the cell across y alone is never in, the one across both entered by y.
                let edge = |want| vec![(ray([0.5; 3], [1.0, 1.0, 0.0]), 100.0, want)];
                vec![
                    start,
                    one([1, 0, 0], edge(hit(0.5, [1, 0, 0], [-1, 0, 0]))),
                    one([0, 1, 0], edge(if step { None } else { hit(0.5, [0, 1, 0], [0, -1, 0]) })),
                    one([1, 1, 0], edge(hit(0.5, [1, 1, 0], if step { [0, -1, 0] } else { [-1, 0, 0] }))),
                    // Too far at tmax 0.25, met at tmax 0.5 itself.
                    one([1, 0, 0], vec![(ray([0.5; 3], [1.0, 1.0, 0.0]), 0.25, None), (ray([0.5; 3], [1.0, 1.0, 0.0]), 0.5, hit(0.5, [1, 0, 0], [-1, 0, 0]))]),
                ]
            }
            ("crossing", _) => {
                // The order the axes are crossed in, as the mode's name says it.
                let order = match mode {
                    "xyz" => [X, Y, Z],
                    "xzy" => [X, Z, Y],
                    "yxz" => [Y, X, Z],
                    "yzx" => [Y, Z, X],
                    "zxy" => [Z, X, Y],
                    "zyx" => [Z, Y, X],
                    _ => panic!("no answers for {case} {mode}"),
                };
                // From the middle of (0, 0, 0) along (1, 1, 1), through the corner (1, 1, 1) at
                // t = 0.5: three faces at once. Stepping is in the cell across the first axis, then
                // the one across the first two, then the one across all three, each entered by the
                // axis just crossed, and in no other cell of the corner. Closed, all seven are
                // touched, each entered by the first of the axes it lies across.
                let across = |axes: &[usize]| [X, Y, Z].map(|a| axes.contains(&a) as i32);
                let by = |a: usize| [X, Y, Z].map(|b| -((a == b) as i8));
                let corner = |cell, want| one(cell, vec![(ray([0.5; 3], [1.0; 3]), 100.0, want)]);
                let mut worlds = vec![];
                for axes in [&[X][..], &[Y], &[Z], &[X, Y], &[X, Z], &[Y, Z], &[X, Y, Z]] {
                    let cell = across(axes);
                    let first = *order.iter().find(|a| axes.contains(a)).expect("one");
                    let visited = cell == across(&order[..axes.len()]);
                    let want = match step {
                        true => visited.then(|| axis_hit(0.5, cell, by(order[axes.len() - 1]), 1)),
                        false => hit(0.5, cell, by(first)),
                    };
                    worlds.push(corner(cell, want));
                }
                // One face alone: nothing is met at once.
                worlds.push(one([2, 0, 0], vec![(ray([0.5; 3], [1.0, 0.0, 0.0]), 100.0, hit(1.5, [2, 0, 0], [-1, 0, 0]))]));
                worlds
            }
            ("tie", "held" | "first") => {
                // Down the plane x = 1 from (1, 3, 1), on the plane z = 1 too, onto tops at y = 1
                // (t = 2). Half-open the line is in the cell (1, 0, 1) alone. Closed it is in (0, 0, 1)
                // and (1, 0, 1), (1, 0, 0) as well: of equal t the lowest (x, y, z). A walk stepping is
                // half-open in either mode.
                let down = ray([1.0, 3.0, 1.0], [0.0, -1.0, 0.0]);
                let up = |cell, material| Some(axis_hit(2.0, cell, [0, 1, 0], material));
                let first = mode == "first" && !step;
                vec![
                    (vec![([0, 0, 1], 1), ([1, 0, 1], 2)], vec![(down, 100.0, if first { up([0, 0, 1], 1) } else { up([1, 0, 1], 2) })]),
                    (vec![([1, 0, 0], 2), ([0, 0, 1], 1)], vec![(down, 100.0, if first { up([0, 0, 1], 1) } else { None })]),
                    // Off the planes one cell is met alone.
                    (vec![([0, 0, 1], 1), ([1, 0, 1], 2)], vec![(ray([0.5, 3.0, 1.5], [0.0, -1.0, 0.0]), 100.0, up([0, 0, 1], 1))]),
                ]
            }
            _ => panic!("no answers for {case} {mode}"),
        }
    }

    /// The known answers of a walk reference in every mode of every case it decides
    /// ([`Rules::cases`]), where rays meet cells in either way: one for each world above, given by
    /// `given`.
    pub fn answers(given: fn(&[Cell]) -> Option<mr_core::Value>) -> Vec<Known> {
        const WORLDS: [&str; 8] = ["world 1", "world 2", "world 3", "world 4", "world 5", "world 6", "world 7", "world 8"];
        let mut all = vec![];
        for way in CONTACT.answers {
            for (case, modes) in [("contact", std::slice::from_ref(way)), ("crossing", CROSSING.answers), ("tie", TIE.answers)] {
                for m in modes {
                    let mut at = vec![("contact", way.name)];
                    if case != "contact" {
                        at.push((case, m.name));
                    }
                    all.extend(decided(case, m.name, way.name).into_iter().enumerate().map(|(k, (cells, asked))| {
                        let frames = vec![Frame { inputs: vec![given(&cells)], expect: vec![Some(super::answers(asked))] }];
                        Known { name: WORLDS[k], at: at.clone(), frames }
                    }));
                }
            }
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where a ray leaves a cell, worked by hand: along an axis and against it, by the nearest of
    /// the sides it moves towards, from outside and inside, a longer direction in fewer of its
    /// lengths, and never where it does not move.
    #[test]
    fn a_ray_leaves_a_cell_by_its_nearest_far_side() {
        let cases = [
            ([0.5, 0.5, 0.5], [1.0, 0.0, 0.0], [3, 0, 0], 3.5),
            ([5.0, 0.5, 0.5], [-1.0, 0.0, 0.0], [2, 0, 0], 3.0),
            ([0.0, 0.0, 0.5], [1.0, 2.0, 0.0], [0, 0, 0], 0.5),
            ([0.25, 0.75, 0.5], [0.5, -0.25, 0.0], [0, 0, 0], 1.5),
            ([-2.5, -0.5, 0.5], [2.0, 0.0, 0.0], [-2, -1, 0], 0.75),
            ([0.5, 0.5, 0.5], [0.0, 0.0, 0.0], [0, 0, 0], f32::INFINITY),
        ];
        for (origin, dir, cell, exit) in cases {
            assert_eq!(exit_of(&Ray { origin, dir }, cell), exit, "from {origin:?} along {dir:?} out of {cell:?}");
        }
    }

    /// A place on a side goes as [`crate::side::across`] says of the way gone in the world.
    #[test]
    fn a_place_goes_across_its_side_as_stated() {
        for (axis, sign) in [0, 1, 2].iter().flat_map(|&a| [(a, 1.0), (a, -1.0)]) {
            let mut n = [0.0; 3];
            n[axis] = sign;
            let at = |p: [f32; 3]| place(&Ray { origin: p, dir: [0.0; 3] }, 0.0, [0; 3], n).map(f64::from);
            let (from, to) = (at([0.25, 0.5, 0.125]), at([0.5, 0.625, 0.75]));
            assert_eq!([to[0] - from[0], to[1] - from[1]], crate::side::across(side(n), [0.25, 0.125, 0.625]), "{n:?}");
        }
    }

    /// The cell of a hit far from the origin is the one behind the face met, as the references'
    /// `f64` gives it: a face at x = 20000, where `f32` places are 1/512 apart, met both ways,
    /// straight, slanted and grazing (1 across in 1000 along), along directions of several lengths,
    /// from starts on no grid.
    #[test]
    fn a_hit_far_from_the_origin_names_the_cell_behind_the_face() {
        let dirs = [[1.0, 0.0, 0.0], [3.0, 0.0, 0.0], [1.0, 0.5, -0.25], [0.1, 0.03, 0.07], [0.25, 1.0, 0.0], [0.001, 1.0, 0.0], [0.001, 0.5, -1.0]];
        for dir in dirs {
            for (sign, behind) in [(1.0, 20000), (-1.0, 19999)] {
                for i in 1..200 {
                    let dir = [sign * dir[0], dir[1], dir[2]];
                    let d = dir.map(f64::from);
                    // The face is met at (20000, 0.5, 0.5).
                    let start = (20000.0 - f64::from(sign) * 0.37 * f64::from(i)) as f32;
                    let t = (20000.0 - f64::from(start)) / d[0];
                    let ray = Ray { origin: [start, (0.5 - d[1] * t) as f32, (0.5 - d[2] * t) as f32], dir };
                    let want = [behind, 0, 0];
                    assert_eq!(cell_behind64(ray.origin.map(f64::from), d, t, [f64::from(sign), 0.0, 0.0]), want, "in f64: {ray:?}");
                    assert_eq!(cell_behind(&ray, t as f32, [-sign, 0.0, 0.0], BEHIND), want, "{ray:?}");
                }
            }
        }
    }

    /// Each feature a `holdings_code!` chooses by adds as many lines to its code, and as many
    /// choices, as the one before it: one feature more never doubles them.
    #[test]
    fn a_feature_adds_as_much_holdings_code_as_the_one_before() {
        let choice = |l: &str| ["$if ", "$with ", "$holds "].iter().any(|c| l.trim().starts_with(c));
        let count = |code: &str| [code.lines().count(), code.lines().filter(|l| choice(l)).count()];
        let [one, two, three] = [
            holdings_code!("hits", "hits"; [first]),
            holdings_code!("hits", "hits"; [first, second]),
            holdings_code!("hits", "hits"; [first, second, third]),
        ]
        .map(count);
        for (k, what) in ["lines", "choices"].iter().enumerate() {
            assert_eq!(three[k] - two[k], two[k] - one[k], "{what} of one, two and three features: {}, {}, {}", one[k], two[k], three[k]);
        }
    }

    fn cast(cells: &[[i32; 3]], origin: [f32; 3], dir: [f32; 3], contact: Contact) -> Option<([i32; 3], f32, [i8; 3])> {
        let cells: Vec<([i32; 3], u16)> = cells.iter().map(|&c| (c, 1)).collect();
        nearest_cell_in(&cells, &Ray { origin, dir }, 1000.0, Rules { contact, ..Rules::default() }, Full::NONE).map(|h| (h.cell, h.t, h.part::<Orientation>().map(|c| c as i8)))
    }

    /// A hit's exit, as the type gives it ([`Hit::followed`]), is where the ray leaves the
    /// cell met, by both contacts; the query repeated from just past it (a closed box still
    /// touches the ray at its far side) meets the cell behind, not the one left.
    #[test]
    fn a_hit_s_exit_is_the_far_side_and_a_query_from_it_meets_what_lies_behind() {
        let cells: Vec<([i32; 3], u16)> = vec![([2, 0, 0], 1), ([5, 0, 0], 2)];
        let dir = [1.0, 0.0, 0.0];
        for contact in [Contact::Touch, Contact::Step] {
            let rules = Rules { contact, ..Rules::default() };
            let near = |origin| {
                let ray = Ray { origin, dir };
                nearest_cell_in(&cells, &ray, 1000.0, rules, Full::NONE).map(|h| h.followed(&ray, bit(EXIT)))
            };
            let first = near([0.0, 0.5, 0.5]).expect("met");
            assert_eq!((first.cell, first.t, first.part::<Exit>()), ([2, 0, 0], 2.0, 3.0), "{contact:?}");
            let behind = near([3.25, 0.5, 0.5]).expect("met behind");
            assert_eq!((behind.cell, behind.t, behind.part::<Exit>()), ([5, 0, 0], 1.75, 2.75), "{contact:?}");
        }
    }

    /// Every way to decide answers alike from the cells the ray touches as from all: the same
    /// hits to the bit, of rays from points on a 1/4 grid along directions of steps 1/2 (faces,
    /// edges, corners met at once) and some of no such step, in random worlds, some large enough
    /// to be binned in several levels; the cells found through the bins ([`Binned`]) are those
    /// found among all, in the same order.
    #[test]
    fn every_way_meets_only_cells_the_ray_touches() {
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut next = |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        let bits =
            |h: Option<Hit<Full>>| h.map(|h| (h.t.to_bits(), h.cell, h.material, h.part::<Orientation>()));
        let mut ways = vec![];
        for contact in [Contact::Touch, Contact::Step] {
            for crossing in CROSSINGS {
                ways.extend([Tie::Held, Tie::First].map(|tie| Rules { contact, crossing, tie }));
            }
        }
        let (mut met, mut missed) = (0, 0);
        for _ in 0..200 {
            let (side, most) = [(5, 24), (5, 24), (9, 300)][next(3) as usize];
            let cell = |next: &mut dyn FnMut(u64) -> u64| [0; 3].map(|_| next(side) as i32 - 1);
            let cells: Vec<Cell> = (0..next(most + 1)).map(|i| (cell(&mut next), i as u16 + 1)).collect();
            let binned = Binned::from(cells.clone());
            for _ in 0..50 {
                let origin = [0; 3].map(|_| next(4 * side + 9) as f32 / 4.0 - 2.0);
                let dir = match next(4) {
                    0 => [0; 3].map(|_| next(1000) as f32 / 500.0 - 1.0),
                    _ => [0; 3].map(|_| next(5) as f32 / 2.0 - 1.0),
                };
                let (ray, tmax) = (Ray { origin, dir }, [1000.0, 2.0, 0.5][next(3) as usize]);
                let near = touchable(&cells, &ray, tmax);
                assert_eq!(binned.touchable(&ray, tmax), near, "{ray:?} up to {tmax} in {cells:?}");
                for &rules in &ways {
                    let said = || format!("{ray:?} up to {tmax} by {rules:?} in {cells:?}");
                    let all = nearest_cell_in(&cells, &ray, tmax, rules, Full::NONE);
                    assert_eq!(bits(all), bits(nearest_cell_in(&near, &ray, tmax, rules, Full::NONE)), "{}", said());
                    let touched = |c: &[Cell]| {
                        touched(c, &ray, tmax, rules, Full::NONE).map(|h| bits(Some(h))).collect::<Vec<_>>()
                    };
                    assert_eq!(touched(&cells), touched(&near), "{}", said());
                    if all.is_some() { met += 1 } else { missed += 1 }
                }
            }
        }
        assert!(met > 10_000 && missed > 10_000, "{met} met, {missed} missed");
    }

    /// A ray starting on the face x = 1 between cells (0, 0, 0) and (1, 0, 0), only the first
    /// filled: touching, it is hit at once whichever way the ray goes; stepping, the ray starts
    /// in (1, 0, 0) (each axis [lo, lo + 1)), so going +x it never meets the filled cell and
    /// going -x it enters it at once through the face x = 1 (t = -0, as (0 + 1 - 1) / -1).
    #[test]
    fn a_ray_starting_on_a_shared_face() {
        let (o, at) = ([1.0, 0.5, 0.5], [0, 0, 0]);
        assert_eq!(cast(&[at], o, [1.0, 0.0, 0.0], Contact::Touch), Some((at, 0.0, [0, 0, 0])));
        assert_eq!(cast(&[at], o, [1.0, 0.0, 0.0], Contact::Step), None);
        assert_eq!(cast(&[at], o, [-1.0, 0.0, 0.0], Contact::Touch), Some((at, 0.0, [0, 0, 0])));
        let stepped = cast(&[at], o, [-1.0, 0.0, 0.0], Contact::Step).unwrap();
        assert_eq!((stepped.0, stepped.2), (at, [1, 0, 0]));
        assert!(stepped.1 == 0.0 && stepped.1.is_sign_negative());
    }

    /// A ray from (0.5, 0.5, 0.5) along (1, 1, 0) passes through the edge x = y = 1 at t = 0.5.
    /// Touching, either side cell is hit there, and the diagonal cell's normal is the lower
    /// axis; stepping, x is crossed first: only the side cell across x is visited, and the
    /// diagonal is entered last across y.
    #[test]
    fn a_ray_through_an_edge() {
        let (o, d) = ([0.5, 0.5, 0.5], [1.0, 1.0, 0.0]);
        for (side, normal) in [([1, 0, 0], [-1, 0, 0]), ([0, 1, 0], [0, -1, 0])] {
            assert_eq!(cast(&[side], o, d, Contact::Touch), Some((side, 0.5, normal)));
        }
        assert_eq!(cast(&[[1, 0, 0]], o, d, Contact::Step), Some(([1, 0, 0], 0.5, [-1, 0, 0])));
        assert_eq!(cast(&[[0, 1, 0]], o, d, Contact::Step), None);
        assert_eq!(cast(&[[1, 1, 0]], o, d, Contact::Touch), Some(([1, 1, 0], 0.5, [-1, 0, 0])));
        assert_eq!(cast(&[[1, 1, 0]], o, d, Contact::Step), Some(([1, 1, 0], 0.5, [0, -1, 0])));
        // Both the side across x and the diagonal: of equal t the one visited first.
        assert_eq!(cast(&[[1, 1, 0], [1, 0, 0]], o, d, Contact::Step), Some(([1, 0, 0], 0.5, [-1, 0, 0])));
    }

    /// Along a face (no motion across it), a cell holds [lo, lo + 1) in both modes.
    #[test]
    fn a_ray_along_a_face() {
        let (o, d) = ([0.5, 1.0, 0.5], [1.0, 0.0, 0.0]);
        for contact in [Contact::Touch, Contact::Step] {
            assert_eq!(cast(&[[2, 0, 0]], o, d, contact), None);
            assert_eq!(cast(&[[2, 1, 0]], o, d, contact), Some(([2, 1, 0], 1.5, [-1, 0, 0])));
        }
    }

    /// The ray of [`a_ray_through_an_edge`], y crossed before x: only the side cell across y is
    /// visited, and the diagonal is entered last across x; touching, the diagonal's normal is
    /// y's.
    #[test]
    fn a_ray_through_an_edge_crossed_the_other_way() {
        let ray = Ray { origin: [0.5, 0.5, 0.5], dir: [1.0, 1.0, 0.0] };
        let cast = |cell, contact| {
            let rules = Rules { contact, crossing: [1, 0, 2], ..Rules::default() };
            nearest_cell_in(&[(cell, 1)], &ray, 1000.0, rules, Full::NONE)
        };
        assert_eq!(cast([1, 0, 0], Contact::Step), None);
        assert_eq!(cast([0, 1, 0], Contact::Step), Some(axis_hit(0.5, [0, 1, 0], [0, -1, 0], 1)));
        assert_eq!(cast([1, 1, 0], Contact::Step), Some(axis_hit(0.5, [1, 1, 0], [-1, 0, 0], 1)));
        assert_eq!(cast([1, 1, 0], Contact::Touch), Some(axis_hit(0.5, [1, 1, 0], [0, -1, 0], 1)));
    }

    /// A ray down the plane x = 1 between the cells (0, 0, 1) and (1, 0, 0), from y = 3 at
    /// z = 1 (the face the cells' z slabs share too): held, (1, 0, 1) alone would be met, so
    /// neither of these; the first, both closed cells are met at t = 2 and the lower x wins,
    /// wherever it stands in the list ((z, y, x) order lists it last).
    #[test]
    fn a_ray_in_the_plane_of_a_shared_face() {
        let ray = Ray { origin: [1.0, 3.0, 1.0], dir: [0.0, -1.0, 0.0] };
        let cast = |cells: &[([i32; 3], u16)], tie| nearest_cell_in(cells, &ray, 1000.0, Rules { tie, ..Rules::default() }, Full::NONE);
        let cells = [([1, 0, 0], 2), ([0, 0, 1], 1)];
        assert_eq!(cast(&cells, Tie::Held), None);
        assert_eq!(cast(&cells, Tie::First), Some(axis_hit(2.0, [0, 0, 1], [0, 1, 0], 1)));
        // Of the two over the plane x = 1 at z in [1, 2), the one above the plane is held.
        let pair = [([0, 0, 1], 1), ([1, 0, 1], 2)];
        assert_eq!(cast(&pair, Tie::Held), Some(axis_hit(2.0, [1, 0, 1], [0, 1, 0], 2)));
        assert_eq!(cast(&pair, Tie::First), Some(axis_hit(2.0, [0, 0, 1], [0, 1, 0], 1)));
    }

    /// The ray of [`a_ray_in_the_plane_of_a_shared_face`] onto three cells, the tie free: held, the
    /// cell (1, 0, 1) is met; closed, the other two as well, in the order listed; past the third
    /// answer the last again. With (1, 0, 1) away, held meets nothing: a miss is the first answer.
    #[test]
    fn a_free_ties_answers_by_rank() {
        let ray = Ray { origin: [1.0, 3.0, 1.0], dir: [0.0, -1.0, 0.0] };
        let cells = [([1, 0, 0], 3), ([0, 0, 1], 1), ([1, 0, 1], 2)];
        let up = |cell, material| Some(axis_hit(2.0, cell, [0, 1, 0], material));
        let rules = [Tie::Held, Tie::First].map(|tie| Rules { tie, ..Rules::default() }).to_vec();
        let by = |cells: &[Cell], rank| nearest_cell_by(&cells.to_vec().into(), &ray, 1000.0, &Allowed { rules: rules.clone(), tied: true, rank }, Full::NONE);
        let three = [up([1, 0, 1], 2), up([1, 0, 0], 3), up([0, 0, 1], 1), up([0, 0, 1], 1)];
        assert_eq!([0, 1, 2, 3].map(|rank| by(&cells, rank)), three);
        assert_eq!([0, 1, 2].map(|rank| by(&cells[..2], rank)), [None, up([1, 0, 0], 3), up([0, 0, 1], 1)]);
    }

    #[test]
    fn the_orientation_measure_is_absolute_steps_of_two_to_the_minus_24() {
        let o = |x: f32, y: f32| [x, y, 0.0];
        let step = math::UNIT_STEP as f32;
        // One step apart near 1 and near 0: one step each.
        assert_eq!(math::unit_steps(&o(1.0 - step, 0.5), &o(1.0, 0.5)), 1);
        assert_eq!(math::unit_steps(&o(0.5, 0.0), &o(0.5, step)), 1);
        // Many of the small component's own rounding steps, still one.
        assert_eq!(math::unit_steps(&o(0.5, 1e-9), &o(0.5, 2e-9)), 1);
        assert_eq!(math::unit_steps(&o(0.5, 0.0), &o(0.5, 3.0 * step)), 3);
        assert_eq!(math::unit_steps(&o(0.5, 0.25), &o(0.5, 0.25)), 0);
        assert_eq!(math::unit_steps(&o(0.0, 0.0), &o(f32::NAN, 0.0)), u64::MAX);
    }

    /// The reduced case of a fused product (one triangle, corners off any grid): the normal's x
    /// component is a difference of nearly equal products, thousands of its own rounding steps
    /// apart when one product is fused, a few steps of 2^-24.
    #[test]
    fn a_fused_product_is_a_few_steps_of_the_orientation() {
        let c = [[-2.778_094_3f32, 6.880_267, -0.090_505_6], [-3.964_002_6, 1.377_248_8, -7.832_108_5], [-1.544_271_5, 3.478_973_4, -4.876_525]];
        let e = |i: usize| [0, 1, 2].map(|a| c[i][a] - c[0][a]);
        let (e1, e2) = (e(1), e(2));
        let n = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        let rounded = n.map(|x| -x / l);
        let fused = e1[1].mul_add(e2[2], -(e1[2] * e2[1]));
        let moved = [-fused / l, rounded[1], rounded[2]];
        assert!(rounding_steps(moved[0], rounded[0]) > 1000);
        let s = math::unit_steps(&moved, &rounded);
        assert!((1..=4).contains(&s), "{s} steps");
    }
}

/// The generators this type supplies: components making its values for the checks of its
/// readers (and for tests stating structures), one directory each under `generators/`, found and
/// listed in the library by the build as the components are.
pub mod generators {
    include!(concat!(env!("OUT_DIR"), "/generators/ray_query.rs"));
}

