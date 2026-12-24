//! A world's lights, as the world ideally looks, once a frame: a list of any number of lights,
//! each of a kind ([`Kind`]): a point light (a place and its strength), a direction light (the
//! unit direction toward it, the same from every point, its strength and its angular size: the
//! angle its disc spans, 0 a point at infinity) and an area light (a parallelogram: its centre,
//! the two half-edges from it, and its strength). A strength is a factor per colour component
//! of a face's colour where the light falls square on (1: the colour as it is); a point's and
//! an area's are those at distance 1, falling off with the square of the distance.
//!
//! What every reader needs of a light seen from a shaded point is stated once here, the same
//! in Rust and WGSL ([`toward`], [`reach`], [`strength`], [`extent`], [`shape`]; WGSL
//! [`WGSL`]): a shadow ray towards the light goes along `toward + x u + y v`, (u, v) the light's
//! [`extent`] and (x, y) a place on its [`shape`] (the unit disc, the square from -1 to 1 or
//! the point (0, 0), its centre), and meets the light at `t` = [`reach`] in units of that
//! direction; the light's direct term applies where it meets nothing before. A direction
//! light's extent is 0 at angular size 0, so every such ray is `toward` itself: the hard shadow
//! exactly. [`toward`] is the one reduction of a light to a point: a reader casting rays across
//! its extent does so only with the feature [`EXTENT`] (its lights input [`across`]); every other
//! reader, and that one without the feature, sees each light at its centre, one ray along
//! [`toward`].
pub mod day;

use std::sync::Arc;

use mr_core::{ApiType, Category, Difference, Element, ElementPart, Field, Number, Port, Stored, TypePart, Vec3, measure_of};

pub use crate::featured::EXTENT;

/// [`EXTENT`] as a member of the set of features a node is made with (`crate::featured`).
pub struct Extended;

impl ElementPart for Extended {
    const PART: TypePart = crate::featured::part(EXTENT);
    type Value = ();
    const NONE: () = ();
}

/// How far a shadow ray towards a direction light goes, in units of its direction.
pub(crate) const FAR: f32 = 1000.0;

/// A light's kind, its first word.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum Kind {
    /// At `at`, shining every way.
    #[default]
    Point = 0,
    /// Toward `at` (a unit direction) from everywhere, its disc `size` radians across.
    Direction = 1,
    /// The parallelogram `at + x u + y v`, x and y from -1 to 1.
    Area = 2,
}

/// One light: what [`Kind`] says of `at`, `u` and `v`, its strength and angular size.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Light {
    pub kind: Kind,
    /// A point's place, a direction light's unit direction toward it, an area's centre.
    pub at: Vec3,
    /// Its strength per colour component (r, g, b).
    pub strength: Vec3,
    /// A direction light's angular size in radians (others: 0).
    pub size: f32,
    /// An area's two half-edges (others: 0).
    pub u: Vec3,
    pub v: Vec3,
}

impl Light {
    /// A direction light toward unit `d`.
    pub const fn direction(d: Vec3, strength: Vec3, size: f32) -> Light {
        Light { kind: Kind::Direction, at: d, strength, size, u: [0.0; 3], v: [0.0; 3] }
    }

    /// A point light at `at`.
    pub const fn point(at: Vec3, strength: Vec3) -> Light {
        Light { kind: Kind::Point, at, strength, size: 0.0, u: [0.0; 3], v: [0.0; 3] }
    }
}

/// What a lights edge carries.
pub type Value = Arc<Vec<Light>>;

/// `d` scaled to length 1 (each step an f32 one: the root of the sum of squares, then a
/// quotient per component).
pub fn unit(d: Vec3) -> Vec3 {
    let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    d.map(|c| c / len)
}

/// From `p` to the light's `at` and its length, each step an f32 one.
fn offset(l: &Light, p: [f32; 3]) -> (Vec3, f32) {
    let o = [0, 1, 2].map(|k| l.at[k] - p[k]);
    (o, (o[0] * o[0] + o[1] * o[1] + o[2] * o[2]).sqrt())
}

/// The unit direction from `p` toward the light (an area's centre).
pub(crate) fn toward(l: &Light, p: [f32; 3]) -> Vec3 {
    match l.kind {
        Kind::Direction => l.at,
        _ => {
            let (o, len) = offset(l, p);
            o.map(|c| c / len)
        }
    }
}

/// Where a shadow ray from `p` along `toward` (plus the extent) meets the light, in units of
/// its direction: [`FAR`] for a direction light, else the distance to it.
pub fn reach(l: &Light, p: [f32; 3]) -> f32 {
    match l.kind {
        Kind::Direction => FAR,
        _ => offset(l, p).1,
    }
}

/// The light's strength at `p`: a direction light's own, else its own over the squared distance.
pub fn strength(l: &Light, p: [f32; 3]) -> Vec3 {
    match l.kind {
        Kind::Direction => l.strength,
        _ => {
            let (_, len) = offset(l, p);
            let sq = len * len;
            l.strength.map(|c| c / sq)
        }
    }
}

/// The strength from which on a light counts at a point: 2^-n, n the view's knob
/// `faintest_light` reaching a node made with `k`, rounded, 4 to 24 (WGSL: `$self.counts`,
/// [`counts_wgsl!`]).
pub fn faintest(k: &mr_core::Knobs) -> f32 {
    let stops = k.recompiled("faintest_light").expect("a view reaches every node lit by the lights");
    let stops = stops.round_ties_even().clamp(4.0, 24.0);
    f32::from_bits((127 - stops as u32) << 23)
}

/// The lights of `list` that count at `p`, each with its [`strength`] there: those of which some
/// colour's reaches `faintest` ([`faintest()`]).
#[inline]
pub fn reaching(list: &[Light], p: Vec3, faintest: f32) -> impl Iterator<Item = (&Light, Vec3)> {
    list.iter().map(move |l| (l, strength(l, p))).filter(move |(_, s)| s.iter().any(|&c| c >= faintest))
}

/// `first` plus, per light of `list` counting at `p` ([`reaching`]), `weight` times its strength
/// there times its `share(light)`, per colour, each product an f32 one: the one statement of the
/// sum over the lights, for whatever they shine on. All terms summed exactly and rounded once
/// ([`crate::mean::Exact`]), so in any order; a light whose share is 0 adds nothing.
#[inline]
pub fn summed(first: Vec3, weight: Vec3, list: &[Light], p: Vec3, faintest: f32, mut share: impl FnMut(&Light) -> Vec3) -> Vec3 {
    let mut sums = first.map(|x| {
        let mut sum = crate::mean::Exact::default();
        sum.add(x, 1);
        sum
    });
    for (light, s) in reaching(list, p, faintest) {
        let share = share(light);
        if share != [0.0; 3] {
            (0..3).for_each(|k| sums[k].add(weight[k] * s[k] * share[k], 1));
        }
    }
    sums.map(|sum| sum.sum())
}

/// The light as seen from `p`, in units of the direction toward it: the two vectors (u, v) a
/// shadow ray's direction `toward + x u + y v` spans it by. A direction light: tan(size / 2)
/// times [`basis`] of its direction (a disc for (x, y) on the unit disc); a point: zero; an
/// area: its half-edges over the distance.
pub fn extent(l: &Light, p: [f32; 3]) -> (Vec3, Vec3) {
    match l.kind {
        Kind::Direction => {
            let r = (l.size * 0.5).tan();
            let (u, v) = basis(l.at);
            (u.map(|c| c * r), v.map(|c| c * r))
        }
        Kind::Point => ([0.0; 3], [0.0; 3]),
        Kind::Area => {
            let len = offset(l, p).1;
            (l.u.map(|c| c / len), l.v.map(|c| c / len))
        }
    }
}

/// Where a light's places (x, y) of [`extent`] lie, by its kind: the one statement of a light's
/// shape, which every reader casting rays across a light takes its places and its quadrature
/// from (WGSL `light_shape`, 0, 1, 2 in this order).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// (0, 0) alone: a point light.
    Point,
    /// The unit disc: a direction light's disc of its angular size.
    Disc,
    /// The square of x and y from -1 to 1: an area's parallelogram.
    Square,
}

/// The shape of `l`'s places.
pub fn shape(l: &Light) -> Shape {
    match l.kind {
        Kind::Point => Shape::Point,
        Kind::Direction => Shape::Disc,
        Kind::Area => Shape::Square,
    }
}

/// Rings of the disc's quadrature ([`Shape::cells`]).
const RINGS: u32 = 32;
/// Spokes of the disc's quadrature.
const SPOKES: u32 = 128;
/// Cells along each side of the square's quadrature.
pub const SIDE: u32 = 64;

impl Shape {
    /// Place `i` of pixel `px` on the shape, in units of 1 / `sky::sun::HALF`: the disc's
    /// `sky::sun::place`, the square's `sky::sun::square`, the point's (0, 0).
    pub fn place(self, px: [u32; 2], i: u32) -> [i32; 2] {
        use crate::edges::the_world::lighting::sky::sun;
        match self {
            Shape::Point => [0, 0],
            Shape::Disc => sun::place(px, i),
            Shape::Square => sun::square(px, i),
        }
    }

    /// An equal-area quadrature of the shape in f64: the middles of its cells, each the same
    /// share of it. The disc: [`RINGS`] x [`SPOKES`] cells (ring j between radii sqrt(j / R) and
    /// sqrt((j + 1) / R), spoke k between angles 2 pi k / S and 2 pi (k + 1) / S; the middle at
    /// radius sqrt((j + 1/2) / R), angle 2 pi (k + 1/2) / S), ring by ring. The square: [`SIDE`]
    /// x [`SIDE`] squares of side 2 / N, the middle of square (i, j) at x = -1 + (i + 1/2) 2 / N,
    /// y = -1 + (j + 1/2) 2 / N, row by row. The point: (0, 0).
    pub fn cells(self) -> Vec<[f64; 2]> {
        match self {
            Shape::Point => vec![[0.0, 0.0]],
            Shape::Disc => (0..RINGS)
                .flat_map(|j| {
                    let r = ((f64::from(j) + 0.5) / f64::from(RINGS)).sqrt();
                    (0..SPOKES).map(move |k| {
                        let a = std::f64::consts::TAU * (f64::from(k) + 0.5) / f64::from(SPOKES);
                        [r * a.cos(), r * a.sin()]
                    })
                })
                .collect(),
            Shape::Square => {
                let at = |i: u32| -1.0 + (f64::from(i) + 0.5) * 2.0 / f64::from(SIDE);
                (0..SIDE).flat_map(|j| (0..SIDE).map(move |i| [at(i), at(j)])).collect()
            }
        }
    }

    /// How far the share of [`Shape::cells`] on one side of a straight line may be off the share
    /// of the shape there: the most cells the line crosses over all cells. The disc: a line meets
    /// each ring's circles at most twice and at most half the spokes plus one, at most
    /// 2 R + S / 2 + 2 cells, (2 R + S / 2 + 2) / (R S) = 130 / 4096; the square: at most
    /// 2 N - 1 of N^2 squares, 127 / 4096; the point: 0.
    pub fn bound(self) -> f64 {
        match self {
            Shape::Point => 0.0,
            Shape::Disc => f64::from(2 * RINGS + SPOKES / 2 + 2) / f64::from(RINGS * SPOKES),
            Shape::Square => f64::from(2 * SIDE - 1) / f64::from(SIDE * SIDE),
        }
    }
}

/// Two unit vectors across unit vector `d` and each other (Duff et al., 2017): with s = 1 where
/// d's z is at least 0, else -1, a = -1 / (s + z) and b = x y a, u = (1 + s x^2 a, s b, -s x)
/// and v = (b, s + y^2 a, -y), each step an f32 one in that order.
fn basis(d: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    let [x, y, z] = d;
    let s = if z >= 0.0 { 1.0 } else { -1.0 };
    let a = -1.0 / (s + z);
    let b = x * y * a;
    ([1.0 + s * x * x * a, s * b, -s * x], [b, s + y * y * a, -y])
}

/// What WGSL code sees of a light.
const DECL: &str = "struct Light { kind: u32, x: f32, y: f32, z: f32, r: f32, g: f32, b: f32, size: f32, ux: f32, uy: f32, uz: f32, vx: f32, vy: f32, vz: f32 }\n";

/// The same as [`toward`], [`reach`], [`strength`], [`extent`] and [`shape`] in WGSL, each
/// step as there, its roots and quotients correctly rounded as Rust's are (`light_root`,
/// `light_divide`: [`crate::divide`]'s; WGSL's own `sqrt` and `/` are not exact); declared by
/// every port of lights.
pub const WGSL: &str = concat!(
    crate::divide::divide_wgsl!("light_"),
    crate::divide::root_wgsl!("light_"),
    "
fn light_over(v: vec3<f32>, d: f32) -> vec3<f32> { return vec3<f32>(light_divide(v.x, d), light_divide(v.y, d), light_divide(v.z, d)); }
fn light_offset(l: Light, p: vec3<f32>) -> vec3<f32> { return vec3<f32>(l.x - p.x, l.y - p.y, l.z - p.z); }
fn light_length(o: vec3<f32>) -> f32 { return light_root(o.x * o.x + o.y * o.y + o.z * o.z); }
fn light_toward(l: Light, p: vec3<f32>) -> vec3<f32> {
    if (l.kind == 1u) { return vec3<f32>(l.x, l.y, l.z); }
    let o = light_offset(l, p);
    return light_over(o, light_length(o));
}
fn light_reach(l: Light, p: vec3<f32>) -> f32 {
    if (l.kind == 1u) { return 1000.0; }
    return light_length(light_offset(l, p));
}
fn light_strength(l: Light, p: vec3<f32>) -> vec3<f32> {
    let s = vec3<f32>(l.r, l.g, l.b);
    if (l.kind == 1u) { return s; }
    let len = light_length(light_offset(l, p));
    return light_over(s, len * len);
}
fn light_shape(l: Light) -> u32 {
    if (l.kind == 1u) { return 1u; }
    if (l.kind == 2u) { return 2u; }
    return 0u;
}
fn light_basis(d: vec3<f32>) -> array<vec3<f32>, 2> {
    let sg = select(-1.0, 1.0, d.z >= 0.0);
    let a = light_divide(-1.0, sg + d.z);
    let b = d.x * d.y * a;
    return array<vec3<f32>, 2>(vec3<f32>(1.0 + sg * d.x * d.x * a, sg * b, -sg * d.x), vec3<f32>(b, sg + d.y * d.y * a, -d.y));
}
fn light_extent(l: Light, p: vec3<f32>) -> array<vec3<f32>, 2> {
    if (l.kind == 1u) {
        let r = tan(l.size * 0.5);
        let e = light_basis(vec3<f32>(l.x, l.y, l.z));
        return array<vec3<f32>, 2>(e[0] * r, e[1] * r);
    }
    if (l.kind == 0u) { return array<vec3<f32>, 2>(vec3<f32>(0.0), vec3<f32>(0.0)); }
    let len = light_length(light_offset(l, p));
    return array<vec3<f32>, 2>(light_over(vec3<f32>(l.ux, l.uy, l.uz), len), light_over(vec3<f32>(l.vx, l.vy, l.vz), len));
}
"
);

/// Whether a light counts at a point ([`reaching`]), in WGSL:
/// `fn $self.counts(li: Light, p: vec3<f32>) -> bool`.
macro_rules! counts_wgsl {
    () => {
        "
fn $self.counts(li: Light, p: vec3<f32>) -> bool {
    let stops = clamp(i32(round(f32($knob.faintest_light))), 4, 24);
    return any(light_strength(li, p) >= vec3<f32>(bitcast<f32>(u32(127 - stops) << 23u)));
}
"
    };
}
pub(crate) use counts_wgsl;

/// The same as [`summed`] in WGSL, for a node whose port of lights is named `$lights`:
/// `fn $self.light_sum(p: vec3<f32>, first: vec3<f32>, weight: vec3<f32> PARAMS) -> vec3<f32>`,
/// calling the node's own `fn $self.share(li: Light, p: vec3<f32> PARAMS) -> vec3<f32>`, PARAMS
/// (`", NAME: TYPE.."`) what a share is told besides, handed on as `$args` (`", NAME.."`). It
/// holds `crate::mean`'s WGSL and [`counts_wgsl!`].
macro_rules! sum_wgsl {
    ($lights:literal, $params:literal, $args:literal) => {
        concat!(
            crate::mean::exact_wgsl!(),
            crate::edges::the_world::lighting::lights::counts_wgsl!(),
            "
// One channel after another: three exact sums live at once came out 1-2 steps high on some
// pixels on the GPU (NVIDIA, as pointers or by value; the CPU equal). A light's share is asked
// with the first channel and kept (the first 8; any further one asked again per channel), at
// one place in the code: rays cast at two kept the GPU from ending.
fn $self.light_sum(p: vec3<f32>, first: vec3<f32>, weight: vec3<f32>", $params, ") -> vec3<f32> {
    var shares: array<vec3<f32>, 8>;
    var out = vec3<f32>(0.0);
    for (var k = 0; k < 3; k++) {
        var e: array<i32, 21>;
        $self.exact_add(&e, first[k], 1);
        for (var i = 0u; i < $count.", $lights, "; i++) {
            let li = $any.", $lights, "(i);
            var share = shares[min(i, 7u)];
            if (k == 0 || i >= 8u) {
                share = vec3<f32>(0.0);
                if ($self.counts(li, p)) { share = $self.share(li, p", $args, "); }
                if (i < 8u) { shares[i] = share; }
            }
            if (share[k] != 0.0) { $self.exact_add(&e, weight[k] * light_strength(li, p)[k] * share[k], 1); }
        }
        out[k] = $self.exact_sum(&e);
    }
    return out;
}
"
        )
    };
}
pub(crate) use sum_wgsl;

impl Element for Light {
    const CATEGORY: Category = Category::new("light list", "One light: its kind, place or direction, strength and extent.");
    const WORDS: usize = 14;
    const TYPES: &'static [ApiType] = &[ApiType { api: "wgsl", name: "Light", decls: DECL }];
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        out.push(self.kind as u32);
        let fs = self.at.iter().chain(&self.strength).chain([&self.size]).chain(&self.u).chain(&self.v);
        out.extend(fs.map(|f| f.to_bits()));
    }
    #[inline]
    fn read(w: &[u32]) -> Self {
        let f = |i: usize| f32::from_bits(w[i]);
        let v = |i: usize| [f(i), f(i + 1), f(i + 2)];
        let kind = match w[0] {
            1 => Kind::Direction,
            2 => Kind::Area,
            _ => Kind::Point,
        };
        Light { kind, at: v(1), strength: v(4), size: f(7), u: v(8), v: v(11) }
    }
    const FIELDS: &'static [Field] = &[
        Field { name: "kind", word: 0, number: Number::U32 },
        Field { name: "x", word: 1, number: Number::F32 },
        Field { name: "y", word: 2, number: Number::F32 },
        Field { name: "z", word: 3, number: Number::F32 },
        Field { name: "r", word: 4, number: Number::F32 },
        Field { name: "g", word: 5, number: Number::F32 },
        Field { name: "b", word: 6, number: Number::F32 },
        Field { name: "size", word: 7, number: Number::F32 },
        Field { name: "ux", word: 8, number: Number::F32 },
        Field { name: "uy", word: 9, number: Number::F32 },
        Field { name: "uz", word: 10, number: Number::F32 },
        Field { name: "vx", word: 11, number: Number::F32 },
        Field { name: "vy", word: 12, number: Number::F32 },
        Field { name: "vz", word: 13, number: Number::F32 },
    ];
    /// Per word, its rounding steps (kinds: the kind, the place or direction, the strength,
    /// the extent).
    const MEASURE: Option<fn(&Self, &Self) -> Vec<Difference>> = Some(|a, b| {
        let (mut x, mut y) = (vec![], vec![]);
        a.write(&mut x);
        b.write(&mut y);
        (0..Self::WORDS)
            .filter(|&i| x[i] != y[i])
            .map(|i| match i {
                0 => Difference { kind: "kind", steps: None },
                _ => {
                    let kind = match i {
                        1..=3 => "place",
                        4..=6 => "strength",
                        _ => "extent",
                    };
                    let steps = mr_core::math::rounding_steps(f32::from_bits(x[i]), f32::from_bits(y[i]));
                    Difference { kind, steps: Some(steps) }
                }
            })
            .collect()
    });
}

fn upload(v: &mr_core::Value) -> Vec<u32> {
    let mut out = vec![];
    v.downcast_ref::<Value>().expect("lights").iter().for_each(|l| l.write(&mut out));
    out
}

fn download(words: &[u32], _: Option<mr_core::Value>, _: u32) -> mr_core::Value {
    let list = words.as_chunks::<{ Light::WORDS }>().0.iter().map(|w| Light::read(w)).collect();
    Box::new(Arc::new(list) as Value)
}

/// A world's lights each value: the sun of its day ([`day::feed`]) and then the lights it states
/// beside it ([`super::super::Own::beside`]), the list as long as they make it.
pub fn feed<W: crate::edges::the_world::Own>(values: &[f64]) -> crate::Feed {
    let mut sun = day::feed(values);
    let mut value = 0;
    Box::new(move || {
        let mut words = sun();
        W::beside(value).iter().for_each(|l| l.write(&mut words));
        value += 1;
        words
    })
}

/// Lights use their extent where one has a size: a direction light's disc, an area light.
pub(crate) fn uses() -> crate::Uses {
    let features = |words: &[u32]| -> Vec<&'static str> {
        let mut all = words.as_chunks::<{ Light::WORDS }>().0.iter().map(|w| Light::read(w));
        let sized = all.any(|l| l.size > 0.0 || l.kind == Kind::Area);
        sized.then_some(EXTENT.name).into_iter().collect()
    };
    crate::Uses { ty: port("").ty, features }
}

/// A port carrying lights; stored, one `Light` per item, declaring [`WGSL`].
pub fn port(name: &'static str) -> Port {
    Port::of::<Value>(name)
        .category(Category::new("light list", "A world's lights: points, directions and areas."))
        .stored(Stored { types: Light::TYPES, measure: measure_of::<Light>(), fields: Light::FIELDS, ..Stored::new(Light::WORDS, upload, download) })
        .code("wgsl", WGSL)
}

/// A port of a shader reading the world's lights (`lighting.lights`) and drawing on the
/// functions of a light in WGSL: declaring [`WGSL`].
pub fn reading(name: &'static str) -> Port {
    crate::edges::the_world::port(name).reads("lighting.lights").code("wgsl", WGSL)
}

/// [`reading`], of a shader casting rays across each light's extent only with [`EXTENT`]: the
/// lights read with it, declaring the feature.
pub fn across(name: &'static str) -> Port {
    reading(name).reads_with("lighting.lights", EXTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_light_is_read_back_from_its_stored_form() {
        let l = Light { kind: Kind::Area, at: [1.0, 2.0, 3.0], strength: [0.5, 0.25, 1.0], size: 0.0, u: [1.0, 0.0, 0.0], v: [0.0, 0.0, 2.0] };
        let mut w = vec![];
        l.write(&mut w);
        assert_eq!((w.len(), Light::read(&w)), (Light::WORDS, l));
    }

    /// At a threshold of 2^-n a light just reaching it, in one colour, counts; one a step below,
    /// a point light's falling off below it and one of no strength add nothing and their share
    /// (its rays) is never asked.
    #[test]
    fn a_light_counts_from_the_threshold_on_and_a_fainter_one_is_never_asked() {
        for stops in [4, 16, 24] {
            let least = 0.5f32.powi(stops);
            let toward = |s: Vec3| Light::direction([0.0, 1.0, 0.0], s, 0.0);
            let list = [
                toward([least.next_down(); 3]),
                toward([0.0, least, 0.0]),
                Light::point([0.0, 2.0, 0.0], [4.0 * least; 3]),
                Light::point([0.0, 2.0, 0.0], [(4.0 * least).next_down(); 3]),
                toward([0.0; 3]),
            ];
            let mut asked = vec![];
            let sum = summed([0.0; 3], [1.0; 3], &list, [0.0; 3], least, |l| {
                asked.push(*l);
                [1.0; 3]
            });
            assert_eq!((sum, asked), ([least, 2.0 * least, least], vec![list[1], list[2]]), "{stops} stops");
        }
    }

    #[test]
    fn the_threshold_is_the_views_knob_in_whole_stops_kept_in_its_range() {
        let at = |n| faintest(&mr_core::Knobs { recompiling: vec![("faintest_light", n)], ..Default::default() });
        for (n, stops) in [(16.0, 16), (24.0, 24), (7.4, 7), (0.0, 4), (-3.0, 4)] {
            assert_eq!(at(n), 0.5f32.powi(stops), "{n}");
        }
    }

    #[test]
    fn each_kind_states_its_direction_reach_strength_and_extent_from_a_point() {
        let p = [1.0, 0.0, 0.0];
        let d = Light::direction([0.0, 1.0, 0.0], [0.5; 3], 0.0);
        assert_eq!((toward(&d, p), reach(&d, p), strength(&d, p), extent(&d, p)), ([0.0, 1.0, 0.0], FAR, [0.5; 3], ([0.0; 3], [0.0; 3])));
        let s = Light::point([1.0, 2.0, 0.0], [4.0; 3]);
        assert_eq!((toward(&s, p), reach(&s, p), strength(&s, p), extent(&s, p)), ([0.0, 1.0, 0.0], 2.0, [1.0; 3], ([0.0; 3], [0.0; 3])));
        let a = Light { kind: Kind::Area, u: [0.5, 0.0, 0.0], v: [0.0, 0.0, 1.0], ..s };
        assert_eq!(extent(&a, p), ([0.25, 0.0, 0.0], [0.0, 0.0, 0.5]));
        let wide = Light { size: 0.5, ..d };
        let (u, v) = extent(&wide, p);
        let r = 0.25f32.tan();
        assert_eq!((u, v), (basis(d.at).0.map(|c| c * r), basis(d.at).1.map(|c| c * r)));
    }
}
