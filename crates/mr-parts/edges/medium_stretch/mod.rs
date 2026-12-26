//! What a world's media do to the light over a stretch of a ray on its way to the eye: how much of
//! the light coming from the stretch's far end is kept, and what the medium there adds to it, per
//! colour ([`Seen`]), by whatever technique finds it. An open function, asked by whoever walks a
//! camera's ray, so the walk and the medium are found apart.
//!
//! The medium is named by its index in the world's list of media: 0 the one around the cells, m
//! the one inside cells of material m. An index past the list names none, and a stretch of no
//! length holds none: there all light is kept and none added ([`Seen::CLEAR`]). What a medium does over a
//! stretch goes to that with the stretch's length.
//!
//! The ray asked along is the one its pixel looks along, the stretch counted from the eye, so a
//! technique may keep what it finds once a frame by the pixel and the distance.
use std::sync::Arc;

use crate::featured::{LIGHT_SEEN, MEDIA_BETWEEN_SURFACES};
use crate::indirect::Indirect;
use mr_core::{ApiType, Category, Difference, Element, ElementPart, Field, Io, Number, Port, Ray, TypePart, Vec3, math::rounding_steps};

/// [`MEDIA_BETWEEN_SURFACES`] as a member of the set of features a node is made with
/// (`crate::featured`).
pub struct Between;

impl ElementPart for Between {
    const PART: TypePart = crate::featured::part(MEDIA_BETWEEN_SURFACES);
    type Value = ();
    const NONE: () = ();
}

/// What a medium does to the light over a stretch, per colour.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Seen {
    /// The share kept of the light coming from the stretch's far end.
    pub kept: Vec3,
    /// The light added on the way, as it arrives at the stretch's near end.
    pub added: Vec3,
}

impl Seen {
    /// Of no medium: all kept, none added.
    pub const CLEAR: Seen = Seen { kept: [1.0; 3], added: [0.0; 3] };

    /// The light `c` from the stretch's far end as seen from its near end, each step an f32 one.
    #[inline]
    pub fn of(&self, c: Vec3) -> Vec3 {
        [0, 1, 2].map(|k| c[k] * self.kept[k] + self.added[k])
    }
}

/// What an edge of it answers, as a provider writes it.
pub trait Stretches {
    /// What medium `which` of the world's list does over the stretch of `ray` (its direction a unit
    /// one, the ray pixel `px` looks along) from `from` on of `length`.
    fn seen(&self, ray: &Ray, from: f32, length: f32, which: usize, px: [u32; 2]) -> Seen;
}

/// What such an edge carries.
pub type Value = Arc<dyn Stretches + Send + Sync>;

/// A reference to one is asked (code built together holds its providers' values so).
impl<T: Stretches + ?Sized> Stretches for &T {
    #[inline]
    fn seen(&self, ray: &Ray, from: f32, length: f32, which: usize, px: [u32; 2]) -> Seen {
        (**self).seen(ray, from, length, which, px)
    }
}

/// Its dynamic form: each call counted.
impl<T: Stretches> Stretches for Indirect<T> {
    fn seen(&self, ray: &Ray, from: f32, length: f32, which: usize, px: [u32; 2]) -> Seen {
        self.tick();
        self.0.seen(ray, from, length, which, px)
    }
}

/// The media carried, as their dynamic form (scalar code calling it at run time).
#[inline]
pub fn open(v: &Value) -> &(dyn Stretches + Send + Sync + 'static) {
    &**v
}

/// Hands `v`, a provider's own value (what its element function makes), over on output `port` as
/// its dynamic form.
#[inline]
pub fn put<T: Stretches + Send + Sync + 'static>(io: &mut Io, port: usize, v: T) {
    io.put::<Value>(port, crate::indirect::shared(v, io.open_calls()));
}

const WGSL: &str = "struct MediumSeen { kept: vec3<f32>, added: vec3<f32> }
// What media do over a stretch provides: fn $self.PORT.seen(ray: Ray, start: f32, length: f32, which: u32, px: vec2<u32>) -> MediumSeen
";

/// A port carrying what a world's media do over a stretch. It states no empty value: what nobody
/// finds is not nothing, so it is never carried late. How much of the lights a medium sees is in
/// it, so what concerns that is asked of its provider.
pub fn port(name: &'static str) -> Port {
    Port::of::<Value>(name)
        .code("scalar", concat!(module_path!(), "::{open}"))
        .code("wgsl", WGSL)
        .category(Category::new("medium stretches", "Asked for a stretch of a ray, what a medium of the world keeps of the light and adds to it there.").carrying(&[LIGHT_SEEN]))
        .generators(&["told_stretch"])
}

/// What a reader was answered of one stretch, stored (for probes comparing them).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sample(pub Seen);

impl Element for Sample {
    const CATEGORY: Category = Category::new("sampled medium stretches", "What a medium was said to do to the light over one stretch.");
    const WORDS: usize = 6;
    const FIELDS: &'static [Field] = &[
        Field { name: "kept_r", word: 0, number: Number::F32 },
        Field { name: "kept_g", word: 1, number: Number::F32 },
        Field { name: "kept_b", word: 2, number: Number::F32 },
        Field { name: "added_r", word: 3, number: Number::F32 },
        Field { name: "added_g", word: 4, number: Number::F32 },
        Field { name: "added_b", word: 5, number: Number::F32 },
    ];
    const TYPES: &'static [ApiType] = &[ApiType {
        api: "wgsl",
        name: "StretchSample",
        decls: "struct StretchSample { kept_r: f32, kept_g: f32, kept_b: f32, added_r: f32, added_g: f32, added_b: f32 }\n",
    }];
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        out.extend(self.0.kept.iter().chain(&self.0.added).map(|f| f.to_bits()));
    }
    #[inline]
    fn read(w: &[u32]) -> Self {
        let v = |i: usize| [w[i], w[i + 1], w[i + 2]].map(f32::from_bits);
        Sample(Seen { kept: v(0), added: v(3) })
    }
    /// Of the light kept and of that added, the furthest of its colours, in its rounding steps.
    const MEASURE: Option<fn(&Self, &Self) -> Vec<Difference>> = Some(|a, b| {
        let most = |kind, a: Vec3, b: Vec3| {
            let differ = a.into_iter().zip(b).filter(|(x, y)| x.to_bits() != y.to_bits());
            differ.map(|(x, y)| rounding_steps(x, y)).max().map(|s| Difference { kind, steps: Some(s) })
        };
        most("kept", a.0.kept, b.0.kept).into_iter().chain(most("added", a.0.added, b.0.added)).collect()
    });
}

/// Light on its way to the eye, from the nearest part of the way on: how much of what comes from
/// farther is still seen, and the light gathered so far; each step an f32 one.
#[derive(Clone, Copy, Debug)]
pub struct Gathered {
    pub left: Vec3,
    pub out: Vec3,
}

impl Gathered {
    /// At the eye: all seen, none gathered.
    pub const EYE: Gathered = Gathered { left: [1.0; 3], out: [0.0; 3] };

    /// Farther by what a medium does over the next stretch.
    #[inline]
    pub fn through(&mut self, seen: &Seen) {
        for k in 0..3 {
            self.out[k] += self.left[k] * seen.added[k];
            self.left[k] *= seen.kept[k];
        }
    }

    /// Farther by a surface of colour `c` letting through the share `s`.
    #[inline]
    pub fn surface(&mut self, c: Vec3, s: Vec3) {
        for k in 0..3 {
            self.out[k] += self.left[k] * (1.0 - s[k]) * c[k];
            self.left[k] *= s[k];
        }
    }
}

/// The light `c` from the far end of the stretch of `ray`, pixel `px`'s, `from` one place `to`
/// another in medium `which`, as seen from its near end, in f64: what `stretch` says of it, its
/// bounds rounded to f32 once.
pub fn exact<M: Stretches + ?Sized>(stretch: &M, ray: &Ray, [from, to]: [f64; 2], which: usize, px: [u32; 2], c: [f64; 3]) -> [f64; 3] {
    let seen = stretch.seen(ray, from as f32, (to - from) as f32, which, px);
    [0, 1, 2].map(|k| c[k] * f64::from(seen.kept[k]) + f64::from(seen.added[k]))
}

/// The generators this type supplies: components making its values for the checks of its
/// readers (and for tests stating structures), one directory each under `generators/`, found and
/// listed in the library by the build as the components are.
pub mod generators {
    include!(concat!(env!("OUT_DIR"), "/generators/medium_stretch.rs"));
}
