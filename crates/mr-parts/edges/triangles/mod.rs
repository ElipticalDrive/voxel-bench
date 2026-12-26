//! A set of triangles: a mesh in world coordinates (a cell is one unit), each triangle with a
//! material, never 0. Seen from both sides; a ray in a triangle's plane meets it nowhere (it has
//! no thickness). Where two triangles are met at the same distance, the one listed first counts, unless
//! a technique states otherwise (the corner case `overlap` of its reference).
#[cfg(test)]
mod exact;
pub mod kept;
pub(crate) mod meet;
pub mod reference;
pub mod trees;

use std::sync::Arc;

use mr_core::{Across, ApiType, Category, Chosen, Difference, Element, ElementPart, Field, Has, Io, Members, Nil, Not, Number, Parts, Port, Set, Stored, TypePart, math::rounding_steps};

/// The WGSL of a triangle list a component keeps in its storage `$self.tris` (ten words each, as
/// [`Triangle`]'s stored form): `fn $self.corner(k, c) -> vec3<f32>`, triangle `k`'s corner `c`.
/// Under the name `$corner` where given.
macro_rules! corner_wgsl {
    () => {
        crate::edges::triangles::corner_wgsl!("corner")
    };
    ($corner:literal) => {
        concat!(
            "fn $self.", $corner, "(k: u32, c: u32) -> vec3<f32> {\n",
            "    let w = 10u * k + 3u * c;\n",
            "    return vec3<f32>(bitcast<f32>($self.tris[w]), bitcast<f32>($self.tris[w + 1u]), bitcast<f32>($self.tris[w + 2u]));\n",
            "}\n"
        )
    };
}
pub(crate) use corner_wgsl;

/// The WGSL of the meeting of one triangle of a list `corner_wgsl!` reads: `fn $self.meet(k, o, d,
/// tmax) -> vec2<f32>`, where the ray meets triangle `k` within `[0, tmax]` (`triangle_meet`).
macro_rules! meet_wgsl {
    () => {
        concat!(
            "// Where the ray meets triangle k within [0, tmax] (triangle_meet).\n",
            "fn $self.meet(k: u32, o: vec3<f32>, d: vec3<f32>, tmax: f32) -> vec2<f32> {\n",
            "    return triangle_meet($self.corner(k, 0u), $self.corner(k, 1u), $self.corner(k, 2u), o, d, tmax);\n",
            "}\n"
        )
    };
}
pub(crate) use meet_wgsl;

/// The WGSL of the hit on triangle `k` of a list `corner_wgsl!` reads: `fn $self.hit(k, ray, t,
/// facing, behind) -> $type.query`, the distance `t`, the cell `behind` past it, the material
/// and, where asked for, the unit normal turned towards the side the ray came from (`facing`:
/// it met the side the corners' normal points to; [`orientation32`]) and the corners' weights
/// with the triangle's id, its index plus one ([`weights`], `triangle_weights`), and where the
/// ray leaves it, its `t` (a triangle has no thickness). Needs
/// `triangle_cross` and the list's tenth word per triangle as the material, at the place `$listed`
/// of triangle `k` in it where that is not `k`.
macro_rules! hit_wgsl {
    () => {
        crate::edges::triangles::hit_wgsl!("k")
    };
    ($listed:literal) => {
        concat!(
            "fn $self.hit(k: u32, ray: Ray, t: f32, facing: bool, behind: f32) -> $type.query {\n",
            "    // Its corners taken once: a list may work them out.\n",
            "    let a = $self.corner(k, 0u);\n",
            "    let b = $self.corner(k, 1u);\n",
            "    let c = $self.corner(k, 2u);\n",
            "    let n = triangle_cross(b - a, c - a);\n",
            "    let m = n / select(-sqrt(n.x * n.x + n.y * n.y + n.z * n.z), sqrt(n.x * n.x + n.y * n.y + n.z * n.z), facing);\n",
            "    let cell = ray_query_cell_behind(ray, t, m, behind);\n",
            "    var h: $type.query;\n",
            "    h.t = t; h.cx = cell.x; h.cy = cell.y; h.cz = cell.z; h.material = $self.tris[10u * ", $listed, " + 9u];\n",
            "$holds query.orientation\n",
            "    h.nx = m.x; h.ny = m.y; h.nz = m.z;\n",
            "$end\n",
            "$holds query.weights\n",
            "    let w = triangle_weights(a, b, c, ray.origin, ray.dir);\n",
            "    h.w1 = w.x; h.w2 = w.y; h.id = k + 1u;\n",
            "$end\n",
            "$holds query.exit\n",
            "    h.exit = t;\n",
            "$end\n",
            "    return h;\n",
            "}\n"
        )
    };
}
pub(crate) use hit_wgsl;

/// The feature the triangles' coordinates are held with.
pub use crate::featured::MESH_TEXTURES;

/// The name of the triangles' part [`Coordinates`].
pub(crate) const COORDINATES: &str = "coordinates";

/// Texture coordinates, as a part of triangles ([`Cornered`]): the texture of the world's one map
/// the triangle shows and where in it each corner lies. Held only with the feature
/// [`MESH_TEXTURES`] (only a reader reading it with that feature asks for it); none: no picture.
pub struct Coordinates;

/// The value of [`Coordinates`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cornered {
    /// The texture's number plus one; 0: no picture, the material's colour.
    pub picture: u32,
    /// Per corner (a, b, c) its `[u, v]` in the picture's own units: `[0, 0]` its top left, `[1,
    /// 1]` its bottom right; what lies past them is the reader's to keep in the picture.
    pub at: [[f32; 2]; 3],
}

impl ElementPart for Coordinates {
    const PART: TypePart = TypePart {
        name: COORDINATES,
        doc: "the texture of the world's map the triangle shows, its number plus one (tex; 0: none), and where each corner lies in it, in the picture's own units, 0,0 its top left and 1,1 its bottom right",
        needs: &[],
    };
    type Value = Cornered;
    const NONE: Cornered = Cornered { picture: 0, at: [[0.0; 2]; 3] };
    const FIELDS: &'static [(&'static str, Number)] =
        &[("tex", Number::U32), ("au", Number::F32), ("av", Number::F32), ("bu", Number::F32), ("bv", Number::F32), ("cu", Number::F32), ("cv", Number::F32)];
    #[inline]
    fn write(v: &Cornered, out: &mut Vec<u32>) {
        out.push(v.picture);
        out.extend(v.at.iter().flatten().map(|c| c.to_bits()));
    }
    #[inline]
    fn read(w: &[u32]) -> Cornered {
        Cornered { picture: w[0], at: std::array::from_fn(|k| [f32::from_bits(w[2 * k + 1]), f32::from_bits(w[2 * k + 2])]) }
    }
    /// Another picture; else each coordinate in rounding steps, the largest.
    fn differ(a: &Cornered, b: &Cornered) -> Option<Difference> {
        if a.picture != b.picture {
            return Some(Difference { kind: COORDINATES, steps: None });
        }
        let steps = a.at.iter().flatten().zip(b.at.iter().flatten()).map(|(x, y)| rounding_steps(*x, *y)).max().unwrap_or(0);
        (steps > 0).then_some(Difference { kind: COORDINATES, steps: Some(steps) })
    }
}

/// The parts of triangles, in the order of their bits.
pub(crate) const PARTS: &[TypePart] = &[<Coordinates as ElementPart>::PART];

/// No part held: a triangle as declared.
pub type Plain = Not<Coordinates, Nil>;

/// Every part held.
pub type Full = Has<Coordinates, Nil>;

/// `S`'s value of none, for writing a triangle out: `Triangle { corners, material, parts: none() }`.
#[inline]
pub const fn none<S: Set>() -> S {
    S::NONE
}

/// The two triangles of the rectangle on the side `normal` (one axis, plus or minus one) of
/// cells: from `cell`, `extent[0]` cells along the axis `b` after the normal's and `extent[1]`
/// along the one after, `c` (in the cycle x, y, z). Their corners are the rectangle's, p00, p10,
/// p01, p11 (steps along `b` then `c`): (p00, p10, p11) and (p00, p11, p01) turn from `b` to
/// `c`, which is towards +a; a normal towards -a takes the other turn. So the cross product of
/// each points along `normal`.
#[inline]
pub fn rectangle(cell: [i32; 3], normal: [i8; 3], extent: [u32; 2], material: u16) -> [Triangle; 2] {
    let a = usize::from(normal[0] == 0) + usize::from(normal[0] == 0 && normal[1] == 0);
    let (b, c) = ((a + 1) % 3, (a + 2) % 3);
    let corner = |u: u32, v: u32| {
        let mut p = cell;
        p[a] += i32::from(normal[a] > 0);
        p[b] += u as i32;
        p[c] += v as i32;
        p.map(|x| x as f32)
    };
    let [eb, ec] = extent;
    let [p00, p10, p01, p11] = [corner(0, 0), corner(eb, 0), corner(0, ec), corner(eb, ec)];
    let tri = |corners| Triangle { corners, material, parts: none() };
    if normal[a] > 0 {
        [tri([p00, p10, p11]), tri([p00, p11, p01])]
    } else {
        [tri([p00, p11, p10]), tri([p00, p01, p11])]
    }
}

/// A triangle; `S`: the parts it holds ([`Set`], [`PARTS`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Triangle<S = Plain> {
    /// Its corners a, b, c.
    pub corners: [[f32; 3]; 3],
    pub material: u16,
    /// The parts held ([`PARTS`]).
    pub parts: S,
}

impl<S: Set> Triangle<S> {
    /// It giving part `X` as `f` computes it, only where held.
    #[inline]
    pub fn with<X: ElementPart>(self, f: impl FnOnce() -> X::Value) -> Triangle<S> {
        Triangle { parts: self.parts.with::<X>(f), ..self }
    }
}

impl<S: Copy> Triangle<S> {
    /// It with each corner where `place` puts it, its material and its parts kept.
    #[inline]
    pub fn moved(&self, place: impl Fn([f32; 3]) -> [f32; 3]) -> Triangle<S> {
        Triangle { corners: self.corners.map(place), ..*self }
    }
}

impl Triangle {
    /// Its unit normal turned towards the side a ray met (`facing`: the side the corners'
    /// normal points to), in `f32` ([`orientation32`]).
    #[inline]
    pub fn orientation(&self, facing: bool) -> [f32; 3] {
        orientation32(meet::normal(self), facing)
    }
}

/// The orientation a hit on a triangle reports: its geometric normal `n` (corners b - a cross
/// c - a) as a unit vector, turned towards the side the ray came from (`facing`: the ray met the
/// side `n` points to).
pub fn orientation(n: [f64; 3], facing: bool) -> [f32; 3] {
    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    let s = if facing { l } else { -l };
    n.map(|c| (c / s) as f32)
}

/// [`orientation`] in `f32`, as code in `f32` computes it (the same in WGSL: `n / sqrt(dot(n,
/// n))`, negated where not facing).
#[inline]
fn orientation32(n: [f32; 3], facing: bool) -> [f32; 3] {
    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    let s = if facing { l } else { -l };
    n.map(|c| c / s)
}

/// The place in its picture of a hit on a triangle whose corners lie at `at` in it
/// ([`Cornered`]), from the hit's weights `w` of corners b and c ([`weights`]): the corners'
/// coordinates weighted, `a + w1 (b - a) + w2 (c - a)`, in `f32`; what
/// [`reference::interpolated`] gives of the point met, rounded.
#[inline]
pub(crate) fn mapped(at: [[f32; 2]; 3], w: [f32; 2]) -> [f32; 2] {
    let [a, b, c] = at;
    [0, 1].map(|i| a[i] + w[0] * (b[i] - a[i]) + w[1] * (c[i] - a[i]))
}

/// How far u and v each go at most per unit of the world along the triangle of edges `e1` = b - a
/// and `e2` = c - a, whose corners lie at `at` in its picture: the lengths of the gradients of the
/// coordinates going evenly over it, `|du1 e2 - du2 e1| / |e1 x e2|` of a coordinate going up by
/// `du1` and `du2` along the edges (it squared is `(du1^2 e2.e2 - 2 du1 du2 e1.e2 + du2^2 e1.e1) /
/// (e1.e1 e2.e2 - (e1.e2)^2)`; so written nothing near nothing is a difference of large squares).
/// Zero of a triangle of no area. In `f32`; [`reference::stretch`] in `f64`, rounded.
#[inline]
pub(crate) fn stretch(e1: [f32; 3], e2: [f32; 3], at: [[f32; 2]; 3]) -> [f32; 2] {
    let length = |v: [f32; 3]| meet::dot(v, v).sqrt();
    let area = length(meet::cross(e1, e2));
    if area == 0.0 {
        return [0.0; 2];
    }
    let [a, b, c] = at;
    [0, 1].map(|i| {
        let (d1, d2) = (b[i] - a[i], c[i] - a[i]);
        length([0, 1, 2].map(|k| d1 * e2[k] - d2 * e1[k])) / area
    })
}

/// The weights of corners b and c of the triangle `corners` where the ray from `o` along `d`
/// meets its plane, in `f32` (Möller and Trumbore's `u` and `v` over their determinant, the
/// first corner's weight `1 - w1 - w2`; the same in WGSL: `triangle_weights`): what
/// [`reference::weights`] gives of the point met, rounded. A ray in the plane: none (zero).
pub fn weights(corners: [[f32; 3]; 3], o: [f32; 3], d: [f32; 3]) -> [f32; 2] {
    use meet::{cross, dot, sub};
    let [a, b, c] = corners;
    let (e1, e2) = (sub(b, a), sub(c, a));
    let p = cross(d, e2);
    let det = dot(e1, p);
    if det == 0.0 {
        return [0.0; 2];
    }
    let s = sub(o, a);
    let r = 1.0 / det;
    [dot(s, p) * r, dot(d, cross(s, e1)) * r]
}

/// The loss of a triangle query meeting triangles in `f32` against the references' `f64`
/// (`triangle_walk`, `triangle_rays`): the distance divided out in `f32` ([`meet::meet`] or
/// another order of `f32` operations) and the orientation from the corners subtracted, crossed and normalised in `f32`
/// ([`orientation32`]), each against one rounding of the `f64` answer. Which triangle is met
/// is decided exactly ([`sides`]), so every difference is of rounding, but which of triangles in one
/// plane to within it is nearest. The distance is off by a few rounding steps of the triangle's
/// size and its distance from the ray's start, over the cosine the ray meets it at, however
/// near the start it is met: in steps of its own the more the nearer, without limit. So this is
/// no limit but the largest seen: 1291 steps on a CPU, 1640 on a GPU, of a triangle some 13 cells
/// across met 0.005 cells from the start.
pub(crate) const LOSS: mr_core::Loss = mr_core::Loss::Rounding(&[("cpu", 1291), ("gpu", 1640)]);

/// Where a ray passes a triangle's edges, exactly, for any finite `f32` corners and ray: the
/// signs (-1, 0, 1) of `det[d, x - o, y - o]` for the edges (x, y) = (a, c), (b, a), (c, b),
/// the ray's origin `o` and direction `d`. Its point in the triangle's plane lies on the edge
/// where one is 0, inside where all three have one sign. In Möller and Trumbore's terms they are
/// the signs of `u`, `v` and `det - u - v`. Computed in whole numbers (each `f32` a 24-bit whole
/// number times a power of two, each product of three added exactly into numbers of 16-bit
/// digits), so no rounding and no fused operation can change them; the same in WGSL
/// (`triangle_sides`, declared with the type).
pub(crate) fn sides(o: [f32; 3], d: [f32; 3], [a, b, c]: [[f32; 3]; 3]) -> [i32; 3] {
    [(a, c), (b, a), (c, b)].map(|(x, y)| side(o, d, x, y))
}

/// Whether [`sides`] put the ray's point in the triangle (its edges its own if `closed`), and
/// then the sign they share (the sign of Möller and Trumbore's determinant). All three 0: the
/// ray runs in the triangle's plane and meets it nowhere.
pub fn within(s: [i32; 3], closed: bool) -> Option<i32> {
    let of = |sign: i32| s.iter().all(|&x| x == sign || (closed && x == 0)) && s.contains(&sign);
    [1, -1].into_iter().find(|&sign| of(sign))
}

/// Digits of 16 bits, enough for any sum of the 18 products of three `f32` [`side`] adds.
const DIGITS: usize = 56;

/// `x` as a sign, a whole number below 2^24 and a power of two: `x = m * 2^e`.
fn parts(x: f32) -> (bool, u32, i32) {
    let b = x.to_bits();
    let (exp, frac) = ((b >> 23 & 255) as i32, b & 0x7f_ffff);
    if exp == 0 { (b >> 31 == 1, frac, -149) } else { (b >> 31 == 1, frac | 1 << 23, exp - 150) }
}

/// `x * y * z` added into `acc`, in digits of 16 bits from 2^-447 (the least such product).
fn add_product(acc: &mut [u32; DIGITS], x: (u32, i32), y: (u32, i32), z: (u32, i32)) {
    let at = (x.1 + y.1 + z.1 + 447) as u32;
    let (q, r) = ((at / 16) as usize, at % 16);
    // x * y in three digits.
    let (a0, a1, b0, b1) = (x.0 & 0xffff, x.0 >> 16, y.0 & 0xffff, y.0 >> 16);
    let (p00, p01, p10, p11) = (a0 * b0, a0 * b1, a1 * b0, a1 * b1);
    let t1 = (p00 >> 16) + (p01 & 0xffff) + (p10 & 0xffff);
    let t2 = (t1 >> 16) + (p01 >> 16) + (p10 >> 16) + p11;
    let xy = [p00 & 0xffff, t1 & 0xffff, t2];
    // z shifted by r, in three digits.
    let (lo, hi) = ((z.0 & 0xffff) << r, (z.0 >> 16) << r);
    let t = (lo >> 16) + (hi & 0xffff);
    let zr = [lo & 0xffff, t & 0xffff, (hi >> 16) + (t >> 16)];
    for (i, a) in xy.iter().enumerate() {
        for (j, b) in zr.iter().enumerate() {
            let p = a * b;
            acc[q + i + j] += p & 0xffff;
            acc[q + i + j + 1] += p >> 16;
        }
    }
    let mut k = q;
    while k + 1 < DIGITS && (k < q + 6 || acc[k] > 0xffff) {
        acc[k + 1] += acc[k] >> 16;
        acc[k] &= 0xffff;
        k += 1;
    }
}

/// The sign of `det[d, x - o, y - o]`, exactly: `det[d, x, y] - det[d, x, o] - det[d, o, y]`,
/// each the six products `d_i x_j y_k` signed by the permutation.
fn side(o: [f32; 3], d: [f32; 3], x: [f32; 3], y: [f32; 3]) -> i32 {
    let (mut plus, mut minus) = ([0u32; DIGITS], [0u32; DIGITS]);
    // The permutations of the axes, odd ones negated.
    const PERMS: [([usize; 3], bool); 6] = [
        ([0, 1, 2], false),
        ([1, 2, 0], false),
        ([2, 0, 1], false),
        ([0, 2, 1], true),
        ([2, 1, 0], true),
        ([1, 0, 2], true),
    ];
    for (u, v, negated) in [(x, y, false), (x, o, true), (o, y, true)] {
        for ([i, j, k], odd) in PERMS {
            let (f, g, h) = (parts(d[i]), parts(u[j]), parts(v[k]));
            if f.1 == 0 || g.1 == 0 || h.1 == 0 {
                continue;
            }
            let acc = if f.0 ^ g.0 ^ h.0 ^ odd ^ negated { &mut minus } else { &mut plus };
            add_product(acc, (f.1, f.2), (g.1, g.2), (h.1, h.2));
        }
    }
    (0..DIGITS).rev().map(|k| plus[k].cmp(&minus[k])).find(|o| o.is_ne()).map_or(0, |o| o as i32)
}

/// What WGSL code sees of a triangle, and [`sides`] in WGSL (`triangle_sides(o, d, a, b, c) ->
/// vec3<i32>`, the same digits), and [`meet::meet`] in WGSL (`triangle_meet(a, b, c, o, d, tmax)
/// -> vec2<f32>`: (t, 1 facing or -1 not), or t < 0: missed; in two parts `triangle_prepare(a, b,
/// c) -> TrianglePrepared` and `triangle_meet_prepared(tri, o, d, tmax)`, [`meet::prepare`] and
/// [`meet::meet_prepared`]; with `triangle_cross`, `triangle_dot`).
const STRUCT: &str = "struct Triangle {
    ax: f32, ay: f32, az: f32, bx: f32, by: f32, bz: f32, cx: f32, cy: f32, cz: f32, material: u32
}
";

/// The functions of [`STRUCT`]'s doc, the same for every set of parts held (the port's code).
const WGSL: &str = "
fn triangle_parts(x: f32) -> vec3<i32> {
    let b = bitcast<u32>(x);
    let e = i32((b >> 23u) & 255u);
    let f = b & 0x7fffffu;
    if (e == 0) { return vec3<i32>(i32(b >> 31u), i32(f), -149); }
    return vec3<i32>(i32(b >> 31u), i32(f | 0x800000u), e - 150);
}

fn triangle_add_product(
    acc: ptr<function, array<u32, 56>>, x: vec3<i32>, y: vec3<i32>, z: vec3<i32>
) {
    let at = u32(x.z + y.z + z.z + 447);
    let q = at / 16u;
    let r = at % 16u;
    let a0 = u32(x.y) & 0xffffu;
    let a1 = u32(x.y) >> 16u;
    let b0 = u32(y.y) & 0xffffu;
    let b1 = u32(y.y) >> 16u;
    let p00 = a0 * b0;
    let p01 = a0 * b1;
    let p10 = a1 * b0;
    let p11 = a1 * b1;
    let t1 = (p00 >> 16u) + (p01 & 0xffffu) + (p10 & 0xffffu);
    let t2 = (t1 >> 16u) + (p01 >> 16u) + (p10 >> 16u) + p11;
    let xy = array<u32, 3>(p00 & 0xffffu, t1 & 0xffffu, t2);
    let lo = (u32(z.y) & 0xffffu) << r;
    let hi = (u32(z.y) >> 16u) << r;
    let t = (lo >> 16u) + (hi & 0xffffu);
    let zr = array<u32, 3>(lo & 0xffffu, t & 0xffffu, (hi >> 16u) + (t >> 16u));
    for (var i = 0u; i < 3u; i++) {
        for (var j = 0u; j < 3u; j++) {
            let p = xy[i] * zr[j];
            (*acc)[q + i + j] += p & 0xffffu;
            (*acc)[q + i + j + 1u] += p >> 16u;
        }
    }
    var k = q;
    loop {
        if (k + 1u >= 56u || (k >= q + 6u && (*acc)[k] <= 0xffffu)) { break; }
        (*acc)[k + 1u] += (*acc)[k] >> 16u;
        (*acc)[k] &= 0xffffu;
        k++;
    }
}

fn triangle_side(o: vec3<f32>, d: vec3<f32>, x: vec3<f32>, y: vec3<f32>) -> i32 {
    var plus: array<u32, 56>;
    var minus: array<u32, 56>;
    let perms = array<vec4<u32>, 6>(
        vec4<u32>(0u, 1u, 2u, 0u), vec4<u32>(1u, 2u, 0u, 0u), vec4<u32>(2u, 0u, 1u, 0u),
        vec4<u32>(0u, 2u, 1u, 1u), vec4<u32>(2u, 1u, 0u, 1u), vec4<u32>(1u, 0u, 2u, 1u)
    );
    for (var w = 0u; w < 3u; w++) {
        var u = x;
        var v = y;
        var negated = 0;
        if (w == 1u) { v = o; negated = 1; }
        if (w == 2u) { u = o; negated = 1; }
        for (var n = 0u; n < 6u; n++) {
            let pm = perms[n];
            let f = triangle_parts(d[pm.x]);
            let g = triangle_parts(u[pm.y]);
            let h = triangle_parts(v[pm.z]);
            if (f.y == 0 || g.y == 0 || h.y == 0) { continue; }
            if ((f.x ^ g.x ^ h.x ^ i32(pm.w) ^ negated) == 1) {
                triangle_add_product(&minus, f, g, h);
            } else {
                triangle_add_product(&plus, f, g, h);
            }
        }
    }
    for (var k = 55; k >= 0; k--) {
        if (plus[k] != minus[k]) { return select(-1, 1, plus[k] > minus[k]); }
    }
    return 0;
}

fn triangle_sides(o: vec3<f32>, d: vec3<f32>, a: vec3<f32>, b: vec3<f32>, c: vec3<f32>)
    -> vec3<i32> {
    let ac = triangle_side(o, d, a, c);
    return vec3<i32>(ac, triangle_side(o, d, b, a), triangle_side(o, d, c, b));
}

fn triangle_cross(a: vec3<f32>, b: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x);
}

fn triangle_dot(a: vec3<f32>, b: vec3<f32>) -> f32 {
    return a.x * b.x + a.y * b.y + a.z * b.z;
}

// The weights of corners b and c where the ray from o along d meets the plane of the triangle
// a, b, c (triangles::weights).
fn triangle_weights(a: vec3<f32>, b: vec3<f32>, c: vec3<f32>, o: vec3<f32>, d: vec3<f32>) -> vec2<f32> {
    let e1 = b - a;
    let e2 = c - a;
    let p = triangle_cross(d, e2);
    let det = triangle_dot(e1, p);
    if (det == 0.0) { return vec2<f32>(0.0, 0.0); }
    let s = o - a;
    let r = 1.0 / det;
    return vec2<f32>(triangle_dot(s, p) * r, triangle_dot(d, triangle_cross(s, e1)) * r);
}

fn triangle_perm(a: vec3<f32>, b: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(a.y * b.z + a.z * b.y, a.z * b.x + a.x * b.z, a.x * b.y + a.y * b.x);
}

// The rounding u, v and det - u - v may carry (meet::bounds).
fn triangle_bounds(d: vec3<f32>, e1: vec3<f32>, e2: vec3<f32>, s: vec3<f32>) -> vec3<f32> {
    let p = triangle_perm(abs(d), abs(e2));
    let q = triangle_perm(abs(s), abs(e1));
    let u = triangle_dot(abs(s), p);
    let v = triangle_dot(abs(d), q);
    let det = triangle_dot(abs(e1), p);
    let k = 16.0 * 5.9604645e-8;
    let tiny = bitcast<f32>(7u << 23u);
    return vec3<f32>(u * k + tiny, v * k + tiny, (det + u + v) * k + tiny);
}

// What meeting the triangle (a, b, c) takes of it alone (meet::Prepared).
struct TrianglePrepared { a: vec3<f32>, b: vec3<f32>, c: vec3<f32>, e1: vec3<f32>, e2: vec3<f32> }

fn triangle_prepare(a: vec3<f32>, b: vec3<f32>, c: vec3<f32>) -> TrianglePrepared {
    return TrianglePrepared(a, b, c, b - a, c - a);
}

// Where the ray meets the triangle (a, b, c) within [0, tmax]: (t, 1 facing or -1 not), or t < 0:
// missed (meet::meet): triangle_prepare, then triangle_meet_prepared.
fn triangle_meet(a: vec3<f32>, b: vec3<f32>, c: vec3<f32>, o: vec3<f32>, d: vec3<f32>, tmax: f32)
    -> vec2<f32> {
    return triangle_meet_prepared(triangle_prepare(a, b, c), o, d, tmax);
}

// triangle_meet of the triangle tri was prepared from, per ray (meet::meet_prepared).
fn triangle_meet_prepared(tri: TrianglePrepared, o: vec3<f32>, d: vec3<f32>, tmax: f32)
    -> vec2<f32> {
    let none = vec2<f32>(-1.0, 0.0);
    let e1 = tri.e1;
    let e2 = tri.e2;
    let p = triangle_cross(d, e2);
    let det = triangle_dot(e1, p);
    let s = o - tri.a;
    let u = triangle_dot(s, p);
    let q = triangle_cross(s, e1);
    let v = triangle_dot(d, q);
    let x = vec3<f32>(u, v, det - u - v);
    let bound = triangle_bounds(d, e1, e2, s);
    let pos = x > bound;
    let neg = x < -bound;
    if (any(pos) && any(neg)) { return none; }
    var sign = 0.0;
    if (all(pos)) {
        sign = 1.0;
    } else if (all(neg)) {
        sign = -1.0;
    } else {
        let sides = triangle_sides(o, d, tri.a, tri.b, tri.c);
        if (all(sides >= vec3<i32>(0)) && any(sides > vec3<i32>(0))) {
            sign = 1.0;
        } else if (all(sides <= vec3<i32>(0)) && any(sides < vec3<i32>(0))) {
            sign = -1.0;
        } else {
            return none;
        }
    }
    if (det == 0.0) { return none; }
    let t = triangle_dot(e2, q) * (1.0 / det);
    if (!(t >= 0.0 && t <= tmax)) { return none; }
    return vec2<f32>(t, sign);
}

// Triangle k, met at m (triangle_meet), taken as the nearest so far if it is nearer than best
// (-1: none yet) at bt, of equal t the first listed (tree_mesh::Nearest::offer); whether taken.
fn triangle_offer(k: u32, m: vec2<f32>, best: ptr<function, i32>, bt: ptr<function, f32>,
    facing: ptr<function, bool>) -> bool {
    if (!(m.x >= 0.0 && (*best < 0 || m.x < *bt || (m.x == *bt && i32(k) < *best)))) { return false; }
    *best = i32(k);
    *bt = m.x;
    *facing = m.y > 0.0;
    return true;
}
";

/// The stored form of a triangle's corners and material; the parts' words follow them ([`Value`]).
impl Element for Triangle {
    const CATEGORY: Category =
        Category::new("triangles", "Three corners in world coordinates and a material.");
    const WORDS: usize = 10;
    /// Corners `ax ay az`, `bx by bz`, `cx cy cz`, and the `material`.
    const FIELDS: &'static [Field] = &[
        Field { name: "ax", word: 0, number: Number::F32 },
        Field { name: "ay", word: 1, number: Number::F32 },
        Field { name: "az", word: 2, number: Number::F32 },
        Field { name: "bx", word: 3, number: Number::F32 },
        Field { name: "by", word: 4, number: Number::F32 },
        Field { name: "bz", word: 5, number: Number::F32 },
        Field { name: "cx", word: 6, number: Number::F32 },
        Field { name: "cy", word: 7, number: Number::F32 },
        Field { name: "cz", word: 8, number: Number::F32 },
        Field { name: "material", word: 9, number: Number::U32 },
    ];
    const TYPES: &'static [ApiType] = &[ApiType { api: "wgsl", name: "Triangle", decls: STRUCT }];
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        out.extend(self.corners.iter().flatten().map(|c| c.to_bits()));
        out.push(self.material as u32);
    }
    #[inline]
    fn read(w: &[u32]) -> Self {
        let f = |i: usize| f32::from_bits(w[i]);
        let corners = [[f(0), f(1), f(2)], [f(3), f(4), f(5)], [f(6), f(7), f(8)]];
        Triangle { corners, material: w[9] as u16, parts: none() }
    }
    /// Another material; else each corner coordinate differing, in rounding steps.
    const MEASURE: Option<fn(&Self, &Self) -> Vec<Difference>> = Some(|a, b| {
        if a.material != b.material {
            return vec![Difference { kind: "material", steps: None }];
        }
        a.corners
            .iter()
            .flatten()
            .zip(b.corners.iter().flatten())
            .filter(|(x, y)| x.to_bits() != y.to_bits())
            .map(|(x, y)| Difference { kind: "corner", steps: Some(rounding_steps(*x, *y)) })
            .collect()
    });
}

/// What a triangles edge carries: this frame's mesh, one type whatever parts its triangles
/// hold. It reads as its triangles without them (`Deref`); a part is read by [`Value::part`].
#[derive(Clone, Debug, Default)]
pub struct Value {
    triangles: Arc<Vec<Triangle>>,
    /// The bits of the parts held.
    held: u32,
    /// Per triangle its parts (one not held is never read); empty where none is held.
    parts: Arc<Vec<Full>>,
}

/// The parts of triangles as a set known at run time.
type Held = Chosen<Full>;

impl Value {
    /// The mesh of `triangles`, holding what their type holds (fixtures: known answers, tests).
    pub fn of<S: Set>(triangles: &[Triangle<S>]) -> Value {
        Value {
            triangles: Arc::new(triangles.iter().map(to).collect()),
            held: S::BITS,
            parts: Arc::new(if S::BITS == 0 { vec![] } else { triangles.iter().map(|t| t.parts.keep_in(Full::NONE)).collect() }),
        }
    }
    /// Part `X` of triangle `i`; its value of none where not held.
    pub fn part<X: ElementPart>(&self, i: usize) -> X::Value {
        let held = Held::new(self.held);
        self.parts.get(i).and_then(|p| p.keep_in(held).get::<X>()).unwrap_or(X::NONE)
    }
    /// Whether it is `other`'s very list of triangles, not one made alike.
    pub(crate) fn shares(&self, other: &Value) -> bool {
        Arc::ptr_eq(&self.triangles, &other.triangles)
    }
    /// It holding, of the parts it holds, those set in `held` alone: nothing copied.
    pub fn narrowed(&self, held: u32) -> Value {
        let held = self.held & held;
        Value { triangles: self.triangles.clone(), held, parts: if held == 0 { Arc::default() } else { self.parts.clone() } }
    }
    /// The mesh of `triangles`, made of this one's in order, any number of times over: each holds
    /// the parts of the one it was made of.
    pub fn remade(&self, triangles: Vec<Triangle>) -> Value {
        let parts = self.parts.iter().copied().cycle().take(triangles.len()).collect();
        Value { triangles: Arc::new(triangles), held: self.held, parts: Arc::new(parts) }
    }
}

impl std::ops::Deref for Value {
    type Target = [Triangle];
    #[inline]
    fn deref(&self) -> &[Triangle] {
        &self.triangles
    }
}

/// A mesh holding no part.
impl From<Vec<Triangle>> for Value {
    fn from(triangles: Vec<Triangle>) -> Value {
        Value { triangles: Arc::new(triangles), ..Value::default() }
    }
}

/// Meshes that exercise how a ray meets triangles where they touch: right triangles in axis
/// planes with their corners on the cell grid, in pairs sharing an edge and folded at edges, some
/// listed twice (so rays asked through cells' edges and corners and along their faces, a query's
/// `contacts`, pass through triangles' edges and corners and run in their planes).
pub(crate) const TOUCHING: mr_core::Region = mr_core::Region {
    name: "touching",
    ty: std::any::TypeId::of::<Value>,
    takes: mr_core::Takes::Nothing,
    test: |v, _| {
        let whole = |t: &Triangle| t.corners.iter().flatten().all(|c| *c == c.floor());
        let flat = |t: &Triangle| (0..3).any(|a| t.corners.iter().all(|c| c[a] == t.corners[0][a]));
        v.downcast_ref::<Value>().is_some_and(|m| m.iter().all(|t| whole(t) && flat(t)))
    },
};

/// Touching meshes ([`TOUCHING`]) within 6 cells of the origin on every axis, each triangle's
/// legs 1, 2 or 4 cells long: so few planes and places that any two of them lie on each other in
/// some, and a ray's distance to the same plane rounds alike for both (divided by a power of two).
/// Triangles of two meshes are met at one distance.
pub(crate) const CROWDED: mr_core::Region = mr_core::Region {
    name: "crowded",
    ty: std::any::TypeId::of::<Value>,
    takes: mr_core::Takes::Nothing,
    test: |v, _| {
        let near = |t: &Triangle| t.corners.iter().flatten().all(|c| c.abs() <= 6.0);
        let legs = |t: &Triangle| t.corners[1..].iter().flatten().zip(t.corners[0].iter().cycle()).all(|(p, a)| [0.0, 1.0, 2.0, 4.0].contains(&(p - a).abs()));
        TOUCHING.contains(v) && v.downcast_ref::<Value>().is_some_and(|m| m.iter().all(|t| near(t) && legs(t)))
    },
};

/// The declarations of the triangles holding the parts set in `held` (none: as declared).
#[derive(Clone, Copy)]
struct Words {
    fields: &'static [Field],
    types: &'static [ApiType],
}

fn words(held: u32) -> Words {
    if held == 0 {
        return Words { fields: Triangle::<Plain>::FIELDS, types: Triangle::<Plain>::TYPES };
    }
    static MADE: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<u32, Words>>> = std::sync::OnceLock::new();
    let mut made = MADE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    *made.entry(held).or_insert_with(|| {
        let mut parts = vec![];
        Full::fields_held(held, &mut parts);
        let names: Vec<&str> = PARTS.iter().enumerate().filter(|(k, _)| held >> k & 1 == 1).map(|(_, p)| p.name).collect();
        let name: &'static str = Box::leak(format!("Triangle_{}", names.join("_")).into_boxed_str());
        let plain = Triangle::<Plain>::FIELDS.iter().copied();
        let fields: Vec<Field> = plain.chain(parts.iter().enumerate().map(|(k, &(name, number))| Field { name, word: 10 + k, number })).collect();
        let wgsl = |n: Number| match n {
            Number::F32 => "f32",
            Number::I32 => "i32",
            Number::U32 => "u32",
        };
        let members: Vec<String> = fields.iter().map(|f| format!("{}: {}", f.name, wgsl(f.number))).collect();
        let decls = format!("struct {name} {{\n    {}\n}}\n", members.join(", "));
        let types = vec![ApiType { api: "wgsl", name, decls: Box::leak(decls.into_boxed_str()) }];
        Words { fields: Box::leak(fields.into_boxed_slice()), types: Box::leak(types.into_boxed_slice()) }
    })
}

/// The stored form of a mesh: per triangle its ten words, then those of the parts held, in order.
fn upload(v: &mr_core::Value) -> Vec<u32> {
    let mesh = v.downcast_ref::<Value>().expect("triangles");
    let mut out = Vec::with_capacity(mesh.len() * words(mesh.held).fields.len());
    for (i, t) in mesh.iter().enumerate() {
        t.write(&mut out);
        if let Some(parts) = mesh.parts.get(i) {
            Full::write_held(mesh.held, parts, &mut out);
        }
    }
    out
}

/// The mesh holding the parts set in `held` of its stored form.
fn download(stored: &[u32], _: Option<mr_core::Value>, held: u32) -> mr_core::Value {
    let each = stored.chunks_exact(words(held).fields.len());
    let parts = if held == 0 { vec![] } else { each.clone().map(|w| stored_parts(w, held)).collect() };
    Box::new(Value { triangles: Arc::new(each.map(Triangle::read).collect()), held, parts: Arc::new(parts) })
}

/// The parts set in `held` of a triangle's stored words.
fn stored_parts(w: &[u32], held: u32) -> Full {
    Full::read_held(held, &w[Triangle::<Plain>::WORDS..], Full::NONE)
}

/// How two triangles holding the parts set in `held` differ, by their stored words: as declared
/// ([`Element::MEASURE`]), and where the material is the same each part held in its own measure.
fn measure(a: &[u32], b: &[u32], held: u32) -> Vec<Difference> {
    let plain = mr_core::measure_of::<Triangle>().expect("triangles state one");
    let mut out = plain(a, b, 0);
    if !out.iter().any(|d| d.kind == "material") {
        Full::differ_held(held, &stored_parts(a, held), &stored_parts(b, held), &mut out);
    }
    out
}

/// The port of the triangles holding the parts set in `held` ([`mr_core::Parts::variant`]): its
/// producers give the parts on demand, a value asked for a part of the type holding it.
fn variant(held: u32) -> Port {
    let w = words(held);
    Port::of::<Value>("")
        .code("wgsl", WGSL)
        .code("scalar", concat!(module_path!(), "::{narrow, to, at, len}"))
        .stored(Stored { types: w.types, fields: w.fields, measure: Some(measure), held, ..Stored::new(w.fields.len(), upload, download) })
        // Each triangle holds its own corners, so it stands alone; the pieces join in the list's order.
        .splits_as_stored(Across::Anywhere)
        .category(Category::new(
            "triangles",
            "A mesh of triangles in world coordinates, each with a material.",
        ))
        .parts(Parts { parts: PARTS, variant: mr_core::variant(variant), stated: &[], members: false, input_knobs: &[] })
}

/// The bits of the parts the value on output `output` holds, as its node's knobs say.
pub(crate) fn held_out(k: &mr_core::Knobs, output: usize) -> u32 {
    PARTS.iter().enumerate().filter(|(_, p)| k.output_holds(output, p.name)).fold(0, |m, (b, _)| m | 1 << b)
}

/// A port carrying triangles (as declared: holding no part); stored, one `Triangle` per item.
pub fn port(name: &'static str) -> Port {
    Port { name, ..variant(0) }.generators(&["picked_triangles", "random_triangles"])
}

/// The mesh of `plain` holding the parts set in `held`: with the coordinates, triangle `k`'s from
/// `coordinates(k, triangle)` (none: no picture).
pub(crate) fn holding(held: u32, plain: Vec<Triangle>, coordinates: impl Fn(usize, &Triangle) -> Option<Cornered>) -> Value {
    let of = |(k, t)| Held::new(held).with::<Coordinates>(|| coordinates(k, t).unwrap_or(Coordinates::NONE)).keep_in(Full::NONE);
    let parts = if held == 0 { vec![] } else { plain.iter().enumerate().map(of).collect() };
    Value { triangles: Arc::new(plain), held, parts: Arc::new(parts) }
}

/// Writes the mesh [`holding`] makes to output `output` of `io`.
pub fn give(io: &mut Io, output: usize, held: u32, plain: Vec<Triangle>, coordinates: impl Fn(usize, &Triangle) -> Option<Cornered>) {
    io.put(output, holding(held, plain, coordinates));
}

/// The triangles on input `i` of `io` as declared, holding no part (a reader not reading a part
/// another reader of the same value asks for): the triangles given, not copied.
pub fn input(io: &Io, i: usize) -> Value {
    io.input::<Value>(i).narrowed(0)
}

/// Triangle `e` as one holding the parts of `B`, the parts both hold kept, for built code whose
/// reader takes fewer parts than an element computed in place holds.
pub fn to<A: Set, B: Set>(e: &Triangle<A>) -> Triangle<B> {
    Triangle { corners: e.corners, material: e.material, parts: e.parts.keep_in(B::NONE) }
}

/// The triangles `v` holding the parts set in `held` alone, for built code whose reader takes
/// fewer parts than the value holds ([`input`] for its node's own code).
pub fn narrow(v: &mr_core::Value, held: u32) -> mr_core::Value {
    Box::new(v.downcast_ref::<Value>().expect("triangles").narrowed(held))
}

/// Triangle `i`, for built code: without its parts, which a reader of them takes from the whole
/// mesh ([`Value::part`]).
#[inline]
pub fn at(v: &Value, i: usize) -> &Triangle {
    &v[i]
}

/// Its number of triangles, for built code.
#[inline]
pub fn len(v: &Value) -> usize {
    v.triangles.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A mesh holding any set of the parts is of one type; its stored form is ten words a triangle
    /// and the words of the parts held, comes back as it was and differs where a part held does;
    /// narrowed, it shares its triangles.
    #[test]
    fn every_set_of_parts_is_one_type_and_comes_back_from_its_words() {
        let triangle = |k: u8| Triangle { corners: [[f32::from(k); 3]; 3], material: 1 + u16::from(k), parts: none::<Full>() };
        let whole = Value::of(&[1, 2].map(|k| triangle(k).with::<Coordinates>(|| Cornered { picture: 3, at: [[f32::from(k), 0.5]; 3] })));
        let bare = Value::of(&[1, 2].map(triangle));
        for held in 0..1 << PARTS.len() {
            let port = variant(0).holding(held);
            assert_eq!((port.ty, port.held), (std::any::TypeId::of::<Value>(), held));
            let stored = port.stored.unwrap();
            let mesh = whole.narrowed(held);
            assert!(Arc::ptr_eq(&mesh.triangles, &whole.triangles));
            let words = (stored.upload)(&(Box::new(mesh) as mr_core::Value));
            assert_eq!(words.len(), 2 * stored.words);
            let back = (stored.download)(&words, None, held);
            assert_eq!((stored.upload)(&back), words);
            let has = held & 1 == 1;
            let coordinates = if has { Cornered { picture: 3, at: [[2.0, 0.5]; 3] } } else { Coordinates::NONE };
            assert_eq!(back.downcast_ref::<Value>().unwrap().part::<Coordinates>(1), coordinates);
            let other = (stored.upload)(&(Box::new(bare.narrowed(held)) as mr_core::Value));
            let differ = |a: &[u32]| stored.measure.unwrap()(a, &words[..stored.words], held).iter().map(|d| d.kind).collect::<Vec<_>>();
            assert!(differ(&words[..stored.words]).is_empty());
            assert_eq!(differ(&other[..stored.words]), if has { vec![COORDINATES] } else { vec![] });
        }
    }
}

/// The generators this type supplies: components making its values for the checks of its
/// readers (and for tests stating structures), one directory each under `generators/`, found and
/// listed in the library by the build as the components are.
pub mod generators {
    include!(concat!(env!("OUT_DIR"), "/generators/triangles.rs"));
}

