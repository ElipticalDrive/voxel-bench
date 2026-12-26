//! The share of a light seen from a point: how much of what the light sends there arrives, from 0
//! (all of it stopped) to 1, by whatever technique finds it. Open functions, asked at any point
//! (already off the face it lies on), so a reader shading, bouncing or marching asks the same.
//!
//! The light is named by its index in the world's list of lights, which provider and reader both
//! read: what a provider keeps per light is found by it. An index past the list names no light: none
//! of it is seen, 0.
//!
//! A share is one number. With the feature [`COLOURED_SHADOWS`] a reader takes one per colour, the
//! part [`COLOUR`] of the value. How the open function gives both is stated here, once:
//!
//! - in Rust the function is generic over how many numbers are asked, `N` ([`Shares::share`]): 1 or
//!   3. A technique writes its cast once over `[f32; N]` and turns what a surface lets through of
//!   each colour into the numbers asked by [`numbers`]; a build makes the form its reader asks and
//!   no other;
//! - in WGSL it answers with `$type.PORT`, which a value holding no part makes an `f32`, the one
//!   number, and one holding [`COLOUR`] a `vec4<f32>`, the one number (`x`) and those of the
//!   colours (`yzw`), so a reader of one number finds it beside a reader of three. A technique
//!   writes its cast once in that type: its operators and `$type.PORT(1.0)` are alike for both.
//!
//! The one number is no sum over the colours of a ray: a surface letting through (r, g, b) lets
//! through their mean, and a ray brings the product of the means.
use std::sync::Arc;

use crate::featured::{COLOURED_SHADOWS, LIGHT_SEEN};
use crate::indirect::Indirect;
use mr_core::{ApiType, Category, Difference, Element, ElementPart, Field, Io, Number, Parts, Port, Stored, TypePart, math::rounding_steps};

/// The part of a share holding one number per colour.
pub const COLOUR: &str = "colour";

const PARTS: &[TypePart] = &[TypePart { name: COLOUR, doc: "the share of each colour of the light: what each surface on the way lets through, followed per colour", needs: &[] }];

/// [`COLOURED_SHADOWS`] as a member of the set of features a node is made with
/// (`crate::featured`).
pub struct Coloured;

impl ElementPart for Coloured {
    const PART: TypePart = crate::featured::part(COLOURED_SHADOWS);
    type Value = ();
    const NONE: () = ();
}

/// What a share edge answers, as a provider writes it.
pub trait Shares {
    /// The share of light `which` of the world's list seen from `p`, for pixel `px` (what a
    /// technique drawing its rays draws them by), in `N` numbers: 1, the share, or 3, that of each
    /// colour ([`numbers`]); of no light (`which` past the list), 0.
    fn share<const N: usize>(&self, p: [f32; 3], which: usize, px: [u32; 2]) -> [f32; N];
}

/// The share `c` a surface lets through of each colour, in `N` numbers: 3, the colours' own; 1,
/// their mean (in f64, rounded once: of three equal ones, that one).
#[inline]
pub fn numbers<const N: usize>(c: [f32; 3]) -> [f32; N] {
    const { assert!(N == 1 || N == 3, "a share is one number, or one per colour") };
    if N == 3 { std::array::from_fn(|k| c[k]) } else { [(c.iter().map(|&x| f64::from(x)).sum::<f64>() / 3.0) as f32; N] }
}

/// [`numbers`] in f64, for the references.
pub fn exactly<const N: usize>(c: [f32; 3]) -> [f64; N] {
    const { assert!(N == 1 || N == 3, "a share is one number, or one per colour") };
    let c = c.map(f64::from);
    if N == 3 { std::array::from_fn(|k| c[k]) } else { [c.iter().sum::<f64>() / 3.0; N] }
}

/// A share as the system holds it, called at run time: a function per form, each made from the
/// provider's one.
pub trait Native: Send + Sync {
    fn one(&self, p: [f32; 3], which: usize, px: [u32; 2]) -> [f32; 1];
    fn colours(&self, p: [f32; 3], which: usize, px: [u32; 2]) -> [f32; 3];
}

impl<T: Shares + Send + Sync> Native for T {
    fn one(&self, p: [f32; 3], which: usize, px: [u32; 2]) -> [f32; 1] {
        self.share(p, which, px)
    }
    fn colours(&self, p: [f32; 3], which: usize, px: [u32; 2]) -> [f32; 3] {
        self.share(p, which, px)
    }
}

impl Shares for dyn Native {
    #[inline]
    fn share<const N: usize>(&self, p: [f32; 3], which: usize, px: [u32; 2]) -> [f32; N] {
        if N == 3 {
            let c = self.colours(p, which, px);
            std::array::from_fn(|k| c[k])
        } else {
            [self.one(p, which, px)[0]; N]
        }
    }
}

/// What a share edge carries: its provider's shares, natively.
pub type Value = Arc<dyn Native>;

/// A reference to one is asked (code built together holds its providers' values so).
impl<T: Shares + ?Sized> Shares for &T {
    #[inline]
    fn share<const N: usize>(&self, p: [f32; 3], which: usize, px: [u32; 2]) -> [f32; N] {
        (**self).share(p, which, px)
    }
}

/// A shared one is asked (the value an edge carries, taken by a provider asking it itself).
impl<T: Shares + ?Sized> Shares for Arc<T> {
    #[inline]
    fn share<const N: usize>(&self, p: [f32; 3], which: usize, px: [u32; 2]) -> [f32; N] {
        (**self).share(p, which, px)
    }
}

/// The share of light `which` seen from `p`, for pixel `px`, as a colour is multiplied by it:
/// `coloured` (a reader made with [`COLOURED_SHADOWS`]), each colour's own, else the one number for
/// all.
#[inline]
pub fn per_colour<L: Shares + ?Sized>(share: &L, coloured: bool, p: [f32; 3], which: usize, px: [u32; 2]) -> [f32; 3] {
    if coloured {
        return share.share(p, which, px);
    }
    let [one] = share.share(p, which, px);
    [one; 3]
}

/// Its dynamic form: each call counted.
impl<T: Shares> Shares for Indirect<T> {
    fn share<const N: usize>(&self, p: [f32; 3], which: usize, px: [u32; 2]) -> [f32; N] {
        self.tick();
        self.0.share(p, which, px)
    }
}

/// The share carried, as its dynamic form (scalar code calling it at run time).
#[inline]
pub fn open(v: &Value) -> &(dyn Native + 'static) {
    &**v
}

/// Hands `v`, a provider's own value (what its element function makes), over on output `port` as
/// its dynamic form.
#[inline]
pub fn put<T: Shares + Send + Sync + 'static>(io: &mut Io, port: usize, v: T) {
    io.put::<Value>(port, Arc::new(Indirect(v, io.open_calls().clone())));
}

/// The share `v` for built code whose reader takes fewer parts than it holds: itself, asked for
/// what its reader asks.
pub fn narrow(v: &mr_core::Value, _: u32) -> mr_core::Value {
    Box::new(v.downcast_ref::<Value>().expect("a light's share").clone())
}

/// What the function answers with, as WGSL names it: of a value holding no part, and holding
/// [`COLOUR`].
const ONE: &[ApiType] = &[ApiType { api: "wgsl", name: "f32", decls: "" }];
const EACH: &[ApiType] = &[ApiType { api: "wgsl", name: "vec4<f32>", decls: "" }];

fn upload<const W: usize>(v: &mr_core::Value) -> Vec<u32> {
    v.downcast_ref::<Vec<[f32; W]>>().expect("shares").iter().flatten().map(|f| f.to_bits()).collect()
}

fn download<const W: usize>(words: &[u32], _: Option<mr_core::Value>, _: u32) -> mr_core::Value {
    let shares: Vec<[f32; W]> = words.as_chunks::<W>().0.iter().map(|w| w.map(f32::from_bits)).collect();
    Box::new(shares)
}

/// The port of the type holding the parts set in `held`.
fn variant(held: u32) -> Port {
    let answers = match held & 1 {
        0 => Stored { types: ONE, ..Stored::new(1, upload::<1>, download::<1>) },
        _ => Stored { types: EACH, held: 1, ..Stored::new(4, upload::<4>, download::<4>) },
    };
    Port::of::<Value>("")
        .code("scalar", concat!(module_path!(), "::{open, narrow}"))
        .code("wgsl", "// A light's share provides: fn $self.PORT.share(p: vec3<f32>, which: u32, px: vec2<u32>) -> $type.PORT\n")
        .element(answers)
        .category(Category::new("light shares", "Asked at a point, how much of a light is seen from there.").carrying(&[LIGHT_SEEN]))
        .parts(Parts { parts: PARTS, variant: mr_core::variant(variant), stated: &[], members: false, input_knobs: &[] })
}

/// A port carrying the shares of the world's lights (as declared: one number each). It states no
/// empty value: a share nobody finds is neither 0 nor 1, so a share is never carried late.
pub fn port(name: &'static str) -> Port {
    Port { name, ..variant(0) }.generators(&["sampled_shares", "hard_shares"])
}

/// What a reader was answered at one point, stored (for probes comparing shares): the one number,
/// and those of the colours where it asked them, else 0.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sample {
    pub one: f32,
    pub colours: [f32; 3],
}

impl Element for Sample {
    const CATEGORY: Category = Category::new("sampled light shares", "How much of a light one point was said to see.");
    const WORDS: usize = 4;
    const FIELDS: &'static [Field] = &[
        Field { name: "one", word: 0, number: Number::F32 },
        Field { name: "r", word: 1, number: Number::F32 },
        Field { name: "g", word: 2, number: Number::F32 },
        Field { name: "b", word: 3, number: Number::F32 },
    ];
    const TYPES: &'static [ApiType] = &[ApiType { api: "wgsl", name: "ShareSample", decls: "struct ShareSample { one: f32, r: f32, g: f32, b: f32 }\n" }];
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        out.extend([self.one].iter().chain(&self.colours).map(|f| f.to_bits()));
    }
    #[inline]
    fn read(w: &[u32]) -> Self {
        let f = |i: usize| f32::from_bits(w[i]);
        Sample { one: f(0), colours: [f(1), f(2), f(3)] }
    }
    /// The furthest of its numbers, in its rounding steps.
    const MEASURE: Option<fn(&Self, &Self) -> Vec<Difference>> = Some(|a, b| {
        let pairs = [(a.one, b.one), (a.colours[0], b.colours[0]), (a.colours[1], b.colours[1]), (a.colours[2], b.colours[2])];
        let differ = pairs.into_iter().filter(|(x, y)| x.to_bits() != y.to_bits());
        differ.map(|(x, y)| rounding_steps(x, y)).max().map(|s| Difference { kind: "share", steps: Some(s) }).into_iter().collect()
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The one number a surface lets through is the mean of the colours', of three equal ones that
    /// one to the bit; three are the colours' own.
    #[test]
    fn one_number_is_the_mean_of_the_colours() {
        assert_eq!(numbers::<1>([0.5, 0.25, 0.75]), [0.5]);
        assert_eq!(numbers::<3>([0.5, 0.25, 0.75]), [0.5, 0.25, 0.75]);
        for k in 0..1000 {
            let s = crate::random::number(crate::random::hash(k), 0.0, 1.0, &[]);
            assert_eq!(numbers::<1>([s; 3]), [s]);
        }
    }
}

/// The generators this type supplies: components making its values for the checks of its
/// readers (and for tests stating structures), one directory each under `generators/`, found and
/// listed in the library by the build as the components are.
pub mod generators {
    include!(concat!(env!("OUT_DIR"), "/generators/light_share.rs"));
}
