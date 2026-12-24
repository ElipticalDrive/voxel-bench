//! A world's media, as the world ideally looks, once a frame: a list of any number of media,
//! each a participating medium fully described: a box of space (`lo` to `hi`, each axis; a side
//! of either infinite reaching as far as the world), what it takes away of the light per unit
//! of distance per colour channel (`extinction`, thinning with height where `halving` is not 0),
//! which share of that it scatters (`scattering`), with which phase (`anisotropy`), the light it
//! gives of its own (`emission`) and its index of refraction (`ior`). Each field has a value
//! meaning nothing ([`Medium::everywhere`] holds them), so a technique reads only what it uses.
//! The description is data of the world; whether a frame shows it is the feature [`MEDIA`]
//! requested with the view, and a medium node reads it.
//!
//! Its shapes compose: a medium is its box times its extinction at the height `base`, halving
//! over `halving` of height going up (0: even, the constant shape); the media of a list are
//! met in turn. What a ray meets of one, its optical depth over a stretch, is written here once
//! for every reader ([`Medium::depth`], in WGSL [`depth_wgsl!`], in f64 [`Medium::depth_exact`]),
//! so a new shape is one more field and one more factor here, never a component of its own.
use std::sync::Arc;

use mr_core::{ApiType, Category, Difference, Element, Field, Number, Port, Stored, Vec3, measure_of};

use crate::double::{self, Double};
use super::sky::seen_through::share;

pub use crate::featured::MEDIA;

/// A field's value as words: a number, or one per axis or colour channel.
trait Words: Sized {
    fn put(&self, out: &mut Vec<u32>);
    fn get(w: &[u32], at: &mut usize) -> Self;
}

impl Words for f32 {
    fn put(&self, out: &mut Vec<u32>) {
        out.push(self.to_bits());
    }
    fn get(w: &[u32], at: &mut usize) -> Self {
        *at += 1;
        f32::from_bits(w[*at - 1])
    }
}

impl Words for Vec3 {
    fn put(&self, out: &mut Vec<u32>) {
        self.iter().for_each(|f| f.put(out));
    }
    fn get(w: &[u32], at: &mut usize) -> Self {
        [0; 3].map(|_| f32::get(w, at))
    }
}

/// States the fields of [`Medium`] once: each its doc, name, type, value meaning nothing and
/// its words' names; the struct, its WGSL declaration, its word layout and the fields shown are
/// made from it.
macro_rules! medium {
    ($($(#[doc = $doc:literal])* $field:ident: $ty:ty = $none:expr, [$($word:ident),+];)*) => {
        /// One participating medium (the fields: [`medium!`]'s call).
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct Medium {
            $($(#[doc = $doc])* pub $field: $ty,)*
        }

        impl Medium {
            /// A medium filling all of space, taking away `extinction` of the light per unit
            /// of distance in each channel and scattering all of it, evenly; nothing else.
            pub const fn everywhere(extinction: f32) -> Medium {
                Medium { $($field: $none,)* }.with_extinction(extinction)
            }
        }

        /// Per word, its name and the field holding it.
        const NAMES: &[(&str, &str)] = &[$($((stringify!($word), stringify!($field)),)+)*];

        /// What WGSL code sees of a medium.
        const DECL: &str = concat!("struct Medium { ", $($(stringify!($word), ": f32, ",)+)* "}\n");

        fn put(m: &Medium, out: &mut Vec<u32>) {
            $(Words::put(&m.$field, out);)*
        }

        fn get(w: &[u32]) -> Medium {
            let mut at = 0;
            Medium { $($field: Words::get(w, &mut at),)* }
        }
    };
}

const INF: f32 = f32::INFINITY;

medium! {
    /// The box's least corner, each axis (nothing: as far as the world reaches).
    lo: Vec3 = [-INF; 3], [lx, ly, lz];
    /// The box's greatest corner, each axis.
    hi: Vec3 = [INF; 3], [hx, hy, hz];
    /// How much of the light it takes away per unit of distance, per colour channel, at the
    /// height `base` (0: none).
    extinction: Vec3 = [0.0; 3], [extinction_r, extinction_g, extinction_b];
    /// The share of what it takes away it scatters (the rest it absorbs), per colour channel
    /// (1: all of it).
    scattering: Vec3 = [1.0; 3], [scattering_r, scattering_g, scattering_b];
    /// The light it gives of its own per unit of distance, per colour channel (0: none).
    emission: Vec3 = [0.0; 3], [emission_r, emission_g, emission_b];
    /// The phase's anisotropy g, -1 to 1: the mean cosine of the angle light is scattered by
    /// (0: evenly in every direction; above 0: mostly forward).
    anisotropy: f32 = 0.0, [anisotropy];
    /// The height over which the extinction halves going up, below `base` doubling the same
    /// way (0: even at every height).
    halving: f32 = 0.0, [halving];
    /// The height the extinction is stated at.
    base: f32 = 0.0, [base];
    /// The index of refraction of the matter (1: light goes straight through its surface).
    ior: f32 = 1.0, [ior];
}

impl Medium {
    /// This medium taking away `e` of the light in each channel.
    const fn with_extinction(self, e: f32) -> Medium {
        Medium { extinction: [e; 3], ..self }
    }
}

/// ln 2 as a [`Double`]: its f32 and the rest.
const LN_2: Double = Double {
    hi: std::f32::consts::LN_2,
    lo: (std::f64::consts::LN_2 - std::f32::consts::LN_2 as f64) as f32,
};

/// The thickness, relative to the extinction at `base`, of a medium halving over `halving` of
/// height going up (a negative one going down; 0: even, 1 bit for bit), averaged over the
/// stretch of a ray from height `y`, its direction's height `dy` (a unit direction), from t =
/// `t0` over the length `s`: exp(-k (y + dy t0 - base)) (1 - exp(-x)) / x, k = ln 2 /
/// `halving`, x = k dy s (x 0: the first factor alone). The exponents in double-f32 (an f32
/// exponent of size n rounded to half a step of it moves the result by up to n/2 steps: 74
/// seen, the size up to 70), joined into one exp where x is negative (exp(-x) (1 - exp(x)) /
/// -x, the share then of -x): its rounding is the f32 exp's and [`share`]'s alone.
#[inline]
fn thickness(halving: f32, base: f32, y: f32, dy: f32, t0: f32, s: f32) -> f32 {
    if halving == 0.0 {
        return 1.0;
    }
    let k = double::quotient(LN_2, Double::of(halving));
    let above = double::add_f32(double::add_f32(double::product(dy, t0), y), -base);
    let at = double::neg(double::mul(k, above));
    let x = double::mul(k, double::product(dy, s));
    let e = if x.hi < 0.0 { double::add(at, double::neg(x)) } else { at };
    let g = e.hi.exp() * (1.0 + e.lo);
    let ax = x.hi.abs();
    if ax > 0.0 { g * (share(ax) / ax) } else { g }
}

impl Medium {
    /// Its optical depth per colour channel over the stretch of `ray` from t = `t0` of length
    /// `s` (the ray's direction a unit one): the integral of its extinction there, each
    /// channel's extinction (0 where it or `s` is not above 0) times `s` times [`thickness`]; for an
    /// even medium bit for bit the extinction times `s`. Of the medium it reads the
    /// extinction, the halving and the base; whether the stretch lies in its box is the
    /// caller's. Within 5 steps of [`Medium::depth_exact`] wherever that is below 104 (beyond,
    /// exp(-depth) is 0 in f32: any depth there keeps nothing): `tests::depth_within_steps`.
    #[inline]
    pub fn depth(&self, ray: &mr_core::Ray, t0: f32, s: f32) -> Vec3 {
        let g = thickness(self.halving, self.base, ray.origin[1], ray.dir[1], t0, s);
        // Nothing over no length, however thick the medium grows (an infinite thickness times
        // 0 would be no number).
        self.extinction.map(|e| if e > 0.0 && s > 0.0 { e * s * g } else { 0.0 })
    }

    /// [`Medium::depth`] in f64, the integral worked exactly (by `exp_m1`) from the f32 values
    /// given: the references'.
    pub fn depth_exact(&self, ray: &mr_core::Ray, t0: f64, s: f64) -> [f64; 3] {
        let (y, dy) = (f64::from(ray.origin[1]), f64::from(ray.dir[1]));
        let k = if self.halving == 0.0 { 0.0 } else { std::f64::consts::LN_2 / f64::from(self.halving) };
        let x = k * dy * s;
        let g = if x == 0.0 { 1.0 } else { -(-x).exp_m1() / x };
        let g = (-k * (y + dy * t0 - f64::from(self.base))).exp() * g;
        self.extinction.map(|e| if e > 0.0 && s > 0.0 { f64::from(e) * s * g } else { 0.0 })
    }
}

/// [`Medium::depth`] in WGSL, statement for statement: `$self.media_depth(me: Medium, r: Ray,
/// t0: f32, s: f32) -> vec3<f32>` where the node is made with media (else no `Medium` is
/// declared), and `$self.media_thickness` and the double-f32 functions of `crate::double`;
/// reads `lights_share` (`sky::seen_through::WGSL`, declared by a sky port).
macro_rules! depth_wgsl {
    () => {
        concat!(
            crate::double::double_wgsl!(1),
            "
fn $self.media_thickness(halving: f32, base: f32, y: f32, dy: f32, t0: f32, s: f32) -> f32 {
    if (halving == 0.0) { return 1.0; }
    let k = $self.df_quotient(vec2<f32>(bitcast<f32>(0x3f317218u), bitcast<f32>(0xb102e308u)), vec2<f32>(halving, 0.0));
    let above = $self.df_add_f32($self.df_add_f32($self.df_product(dy, t0), y), -base);
    let at = $self.df_neg($self.df_mul(k, above));
    let x = $self.df_mul(k, $self.df_product(dy, s));
    var e = at;
    if (x.x < 0.0) { e = $self.df_add(at, $self.df_neg(x)); }
    let g = exp(e.x) * (1.0 + e.y);
    let ax = abs(x.x);
    if (ax > 0.0) { return g * (lights_share(ax) / ax); }
    return g;
}

$with media
fn $self.media_depth(me: Medium, r: Ray, t0: f32, s: f32) -> vec3<f32> {
    if (!(s > 0.0)) { return vec3<f32>(0.0); }
    let g = $self.media_thickness(me.halving, me.base, r.origin.y, r.dir.y, t0, s);
    let e = vec3<f32>(me.extinction_r, me.extinction_g, me.extinction_b);
    return select(vec3<f32>(0.0), e * s * g, e > vec3<f32>(0.0));
}
$end
"
        )
    };
}
pub(crate) use depth_wgsl;

impl Default for Medium {
    /// Nothing anywhere.
    fn default() -> Self {
        Medium::everywhere(0.0)
    }
}

/// The words of a medium.
const N: usize = NAMES.len();

/// The fields shown, one per word.
const FIELDS: [Field; N] = {
    const BLANK: Field = Field { name: "", word: 0, number: Number::F32 };
    let mut a = [BLANK; N];
    let mut i = 0;
    while i < N {
        a[i] = Field { name: NAMES[i].0, word: i, number: Number::F32 };
        i += 1;
    }
    a
};

impl Element for Medium {
    const CATEGORY: Category = Category::new("media list", "One participating medium: the box it fills, its extinction, scattering, emission and phase per channel, how it thins with height and its index of refraction.");
    const WORDS: usize = N;
    const TYPES: &'static [ApiType] = &[ApiType { api: "wgsl", name: "Medium", decls: DECL }];
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        put(self, out);
    }
    #[inline]
    fn read(w: &[u32]) -> Self {
        get(w)
    }
    const FIELDS: &'static [Field] = &FIELDS;
    /// Per word, its rounding steps (kinds: the field holding it).
    const MEASURE: Option<fn(&Self, &Self) -> Vec<Difference>> = Some(|a, b| {
        let (mut x, mut y) = (vec![], vec![]);
        a.write(&mut x);
        b.write(&mut y);
        (0..Self::WORDS)
            .filter(|&i| x[i] != y[i])
            .map(|i| {
                let steps = mr_core::math::rounding_steps(f32::from_bits(x[i]), f32::from_bits(y[i]));
                Difference { kind: NAMES[i].1, steps: Some(steps) }
            })
            .collect()
    });
}

/// What a media edge carries.
pub type Value = Arc<Vec<Medium>>;

fn upload(v: &mr_core::Value) -> Vec<u32> {
    let mut out = vec![];
    v.downcast_ref::<Value>().expect("media").iter().for_each(|m| m.write(&mut out));
    out
}

fn download(words: &[u32], _: Option<mr_core::Value>, _: u32) -> mr_core::Value {
    let list = words.as_chunks::<{ Medium::WORDS }>().0.iter().map(|w| Medium::read(w)).collect();
    Box::new(Arc::new(list) as Value)
}

/// What a media edge is called and is.
pub const CATEGORY: Category = Category::new("media list", "A world's media: boxes of space filled with matter taking light away, scattering it and giving its own.");

/// A port carrying media; stored, one `Medium` per item.
pub fn port(name: &'static str) -> Port {
    Port::of::<Value>(name)
        .category(CATEGORY)
        .stored(Stored { types: Medium::TYPES, measure: measure_of::<Medium>(), fields: Medium::FIELDS, ..Stored::new(Medium::WORDS, upload, download) })
}

/// A list of media holding one uses media.
pub(crate) fn uses() -> crate::Uses {
    crate::Uses { ty: port("").ty, features: |words| (!words.is_empty()).then_some(MEDIA.name).into_iter().collect() }
}

/// A port reading the world's media (`lighting.media`).
pub fn reading(name: &'static str) -> Port {
    crate::edges::the_world::port(name).reads("lighting.media")
}

/// The media a world stating `W` of its own describes ([`crate::edges::the_world::Own::MEDIA`]),
/// each value.
pub fn feed<W: crate::edges::the_world::Own>(_: &[f64]) -> crate::Feed {
    let mut words = vec![];
    W::MEDIA.iter().for_each(|m| m.write(&mut words));
    Box::new(move || words.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_medium_is_read_back_from_its_stored_form() {
        let m = Medium {
            lo: [1.0, f32::NEG_INFINITY, 3.0],
            hi: [4.0, 5.0, f32::INFINITY],
            scattering: [1.0, 0.5, 0.0],
            emission: [0.0, 0.25, 2.0],
            anisotropy: 0.75,
            halving: 8.0,
            base: -1.0,
            ior: 1.33,
            ..Medium::everywhere(0.25)
        };
        let mut w = vec![];
        m.write(&mut w);
        assert_eq!((w.len(), Medium::read(&w)), (Medium::WORDS, m));
    }

    /// The steps (f32s in between, by their bits) from `got` to the f64 `want` rounded.
    fn steps(got: f32, want: f64) -> u64 {
        (i64::from(got.to_bits() as i32) - i64::from((want as f32).to_bits() as i32)).unsigned_abs()
    }

    /// [`Medium::depth`] against its integral in f64 ([`Medium::depth_exact`]) over 300000 made
    /// media and stretches (halving 0, up or down from 1/4 to 16, base and start's height from
    /// -8 to 8, directions level or not, stretches from up to 8 of length up to 64; exponents up
    /// to about 70 in size): within 5 steps wherever the integral is below 104, both at least
    /// 88 elsewhere (exp(-88) < 2^-126: nothing of a colour kept); an even medium bit for bit
    /// the extinction times the length; nothing for an extinction of 0, nor over no length
    /// where the medium is too thick for an f32.
    #[test]
    fn depth_within_steps() {
        let mut seed = 5u64;
        let mut r = move || (mr_seeded::next(&mut seed) >> 8) as f32 / 16_777_216.0;
        let mut worst = (0, 0.0f32, 0.0f32);
        for i in 0..300_000 {
            let h = 0.25 + r() * 16.0;
            let m = Medium { halving: [0.0, h, -h][i % 3], base: r() * 16.0 - 8.0, ..Medium::everywhere(r() * 0.5) };
            let m = Medium { extinction: [m.extinction[0], 0.0, m.extinction[0] * 0.25], ..m };
            let dy = [0.0, r() * 2.0 - 1.0][(i / 3) % 2];
            let level = (1.0 - dy * dy).sqrt();
            let ray = mr_core::Ray { origin: [0.0, r() * 16.0 - 8.0, 0.0], dir: [level, dy, 0.0] };
            let (t0, s) = (r() * 8.0, r() * 64.0);
            let got = m.depth(&ray, t0, s);
            let want = m.depth_exact(&ray, f64::from(t0), f64::from(s));
            if m.halving == 0.0 {
                assert_eq!(got[0].to_bits(), (m.extinction[0] * s).to_bits());
            }
            assert_eq!(got[1].to_bits(), 0);
            assert_eq!(m.depth(&ray, t0 + 1.0e4, 0.0), [0.0; 3], "nothing over no length");
            for k in [0, 2] {
                if want[k] < 104.0 {
                    let d = steps(got[k], want[k]);
                    if d > worst.0 {
                        worst = (d, m.halving, s);
                    }
                } else {
                    assert!(got[k] >= 88.0, "{got:?} {want:?} {m:?} {ray:?} {t0} {s}");
                }
            }
        }
        assert!(worst.0 <= 5, "{worst:?}");
    }

    #[test]
    fn every_word_is_declared_and_shown_once() {
        let names: Vec<_> = Medium::FIELDS.iter().map(|f| f.name).collect();
        let declared = DECL.matches(": f32").count();
        assert_eq!((names.len(), declared), (Medium::WORDS, Medium::WORDS));
        assert!(names.iter().enumerate().all(|(i, n)| DECL.contains(&format!(" {n}: f32")) && !names[..i].contains(n)));
    }
}
